//! Apps em segundo plano (os ícones perto do relógio): a barra recebe os ícones que os programas
//! registram (Shell_NotifyIcon), repassando tudo para o Explorer também, e mostra numa janelinha
//! que abre pela setinha — no estilo do Windows 10 ou do Windows 11.

use crate::tela::{self, Tela};
use crate::w;
use std::cell::RefCell;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct Icone {
    pub chave: String, // identifica o ícone entre reinícios (programa + número do ícone)
    pub hwnd: isize,
    pub id: u32,
    pub guid: Option<[u8; 16]>,
    pub callback: u32,
    pub hicon: HICON,
    pub dica: String,
    pub versao: u32,
    pub oculto: bool,
}

/// Layout que os programas mandam (sempre com "ponteiros" de 32 bits, mesmo no Windows 64 bits).
#[repr(C)]
struct DadosBandeja {
    assinatura: u32,
    mensagem: u32,
    cb: u32,
    hwnd: u32,
    id: u32,
    flags: u32,
    callback: u32,
    hicon: u32,
    dica: [u16; 128],
    estado: u32,
    mascara_estado: u32,
    info: [u16; 256],
    versao: u32,
    titulo_info: [u16; 64],
    flags_info: u32,
    guid: [u8; 16],
}

const NIF_MESSAGE: u32 = 1;
const NIF_ICON: u32 = 2;
const NIF_TIP: u32 = 4;
const NIF_STATE: u32 = 8;
const NIF_GUID: u32 = 0x20;
const NIS_HIDDEN: u32 = 1;

pub struct Estilo {
    pub fundo: u32,
    pub destaque: u32,
    pub texto: u32,
    pub win11: bool,
    pub fixos: Vec<String>, // os que ficam direto na barra não aparecem aqui
}

struct Popup {
    hwnd: HWND,
    esc: f32,
    estilo: Estilo,
    hover: Option<usize>,
    areas: Vec<RECT>,
    fonte: HFONT,
    abriu: Instant,
}

/// Estado usado pelas duas threads (a da bandeja, que conversa com os apps, e a da tela).
/// Mesmo jeito de usar do RefCell (`.with(|x| x.borrow())`), mas com trava de thread.
struct Global<T>(std::sync::Mutex<T>);

impl<T> Global<T> {
    const fn new(v: T) -> Self {
        Global(std::sync::Mutex::new(v))
    }
    fn with<R>(&'static self, f: impl FnOnce(&Self) -> R) -> R {
        f(self)
    }
    fn borrow(&self) -> std::sync::MutexGuard<'_, T> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn borrow_mut(&self) -> std::sync::MutexGuard<'_, T> {
        self.borrow()
    }
}

static ICONES: Global<Vec<Icone>> = Global::new(Vec::new());
static BANDEJA: Global<HWND> = Global::new(0);
static AO_MUDAR: Global<Option<fn()>> = Global::new(None);
static AO_SOLTAR: Global<Option<fn(String, i32, i32) -> bool>> = Global::new(None);
static POPUP_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static THREAD_BANDEJA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

thread_local! {
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
    static FECHOU: RefCell<Option<Instant>> = const { RefCell::new(None) };
    static ARRASTO: RefCell<Option<(usize, i32, i32, bool, HWND)>> = const { RefCell::new(None) };
}

/// Quem cuida de quando um ícone é arrastado e solto (a barra: se soltou em cima dela, fixa).
pub fn ao_soltar(f: fn(String, i32, i32) -> bool) {
    AO_SOLTAR.with(|a| *a.borrow_mut() = Some(f));
}

/// Ícone (e dica) de um ícone pela chave — para a barra desenhar os fixados.
pub fn icone_de(chave: &str) -> Option<(HICON, String)> {
    ICONES.with(|l| l.borrow().iter().find(|x| x.chave == chave && !x.oculto && x.hicon != 0).map(|x| (x.hicon, x.dica.clone())))
}

pub fn clicar_chave(chave: &str, direito: bool) {
    if let Some(i) = ICONES.with(|l| l.borrow().iter().position(|x| x.chave == chave)) {
        clicar_icone(i, direito, false);
    }
}

/// A bandeja "de verdade" do Explorer (não a nossa).
fn bandeja_explorer() -> HWND {
    let nossa = BANDEJA.with(|b| *b.borrow());
    unsafe {
        let mut h = FindWindowExW(0, 0, w("Shell_TrayWnd").as_ptr(), std::ptr::null());
        while h != 0 && h == nossa {
            h = FindWindowExW(0, h, w("Shell_TrayWnd").as_ptr(), std::ptr::null());
        }
        h
    }
}

#[allow(dead_code)]
pub fn quantos() -> usize {
    da_setinha(&[]).len()
}

/// Índices (na lista completa) dos ícones que aparecem na janelinha da setinha.
fn da_setinha(fixos: &[String]) -> Vec<usize> {
    ICONES.with(|l| {
        let l = l.borrow();
        let mut vistos: Vec<(isize, u32)> = vec![];
        l.iter().enumerate().filter(|(_, x)| {
            if x.oculto || x.hicon == 0 || fixos.contains(&x.chave) || unsafe { IsWindow(x.hwnd) } == 0 {
                return false;
            }
            if vistos.contains(&(x.hwnd, x.id)) {
                return false; // repetido
            }
            vistos.push((x.hwnd, x.id));
            true
        }).map(|(i, _)| i).collect()
    })
}

pub fn ativa() -> bool {
    BANDEJA.with(|b| *b.borrow() != 0)
}

/// Começa a receber os ícones. `ao_mudar` é chamado quando a lista muda (para redesenhar a setinha).
pub fn iniciar(ao_mudar: fn()) {
    if ativa() || THREAD_BANDEJA.load(std::sync::atomic::Ordering::SeqCst) != 0 {
        return;
    }
    AO_MUDAR.with(|a| *a.borrow_mut() = Some(ao_mudar));
    // thread própria: falar com o Explorer e com os apps (às vezes demora) nunca trava a barra
    std::thread::spawn(|| {
        THREAD_BANDEJA.store(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }, std::sync::atomic::Ordering::SeqCst);
        crate::sistema::iniciar_com();
        criar_bandeja();
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        crate::traynotify::parar();
        THREAD_BANDEJA.store(0, std::sync::atomic::Ordering::SeqCst);
    });
}

fn criar_bandeja() {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let classe = w("Shell_TrayWnd");
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc_bandeja),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: 0,
            hCursor: 0,
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: classe.as_ptr(),
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, classe.as_ptr(), std::ptr::null(), WS_POPUP,
                                0, 0, 0, 0, 0, 0, inst, std::ptr::null());
        if h == 0 {
            return;
        }
        BANDEJA.with(|b| *b.borrow_mut() = h);
        manter_na_frente();
        carregar_cache();
        pedir_icones_agora();
        // a lista completa vem do próprio Windows (inclusive de quem não se registrou de novo)
        crate::traynotify::iniciar(do_windows);
    }
}

/// Pede para todos os programas registrarem os ícones de novo (agora chegam aqui primeiro).
pub fn pedir_icones() {
    let h = BANDEJA.with(|b| *b.borrow());
    if h != 0 {
        unsafe { PostMessageW(h, WM_APP + 30, 0, 0) }; // quem faz é a thread da bandeja
    }
}

fn pedir_icones_agora() {
    if !ativa() {
        return;
    }
    manter_na_frente();
    unsafe {
        let msg = RegisterWindowMessageW(w("TaskbarCreated").as_ptr());
        let mut todas: Vec<HWND> = vec![];
        unsafe extern "system" fn junta(h: HWND, lp: LPARAM) -> BOOL {
            (*(lp as *mut Vec<HWND>)).push(h);
            1
        }
        EnumWindows(Some(junta), &mut todas as *mut _ as LPARAM);
        // apps como Raycast e WhatsApp guardam o ícone numa janela "só de mensagens",
        // que o EnumWindows não lista: sem isso, o ícone deles não volta para a setinha
        let mut m: HWND = 0;
        loop {
            m = FindWindowExW(HWND_MESSAGE, m, std::ptr::null(), std::ptr::null());
            if m == 0 || todas.len() > 4000 {
                break;
            }
            todas.push(m);
        }
        let nossa = BANDEJA.with(|b| *b.borrow());
        // o Explorer fica de fora: este aviso é ele quem manda, e os ícones dele já vêm pelo traynotify
        let mut explorer = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut explorer);
        let mut vistos: Vec<String> = vec![];
        for h in todas {
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            if h == nossa || pid == explorer {
                continue;
            }
            let exe = crate::exe_da_janela(h).to_lowercase();
            let nome = exe.rsplit(['\\', '/']).next().unwrap_or("").to_string();
            if nome.contains("wallpaper") || nome.contains("yasb") || nome.contains("lively") || nome.contains("rainmeter") {
                if !vistos.contains(&nome) {
                    vistos.push(nome);
                }
                continue;
            }
            SendNotifyMessageW(h, msg, 0, 0);
        }
    }
}

fn bandejas_explorer() -> Vec<HWND> {
    let nossa = BANDEJA.with(|b| *b.borrow());
    let mut v = vec![];
    unsafe {
        let mut h = FindWindowExW(0, 0, w("Shell_TrayWnd").as_ptr(), std::ptr::null());
        while h != 0 {
            if h != nossa {
                v.push(h);
            }
            h = FindWindowExW(0, h, w("Shell_TrayWnd").as_ptr(), std::ptr::null());
        }
    }
    v
}

/// Os programas procuram a primeira janela "Shell_TrayWnd": a nossa precisa ficar na frente da do Explorer.
pub fn manter_na_frente() {
    let h = BANDEJA.with(|b| *b.borrow());
    if h != 0 {
        unsafe {
            // os programas mandam os ícones para a primeira "Shell_TrayWnd": se já é a nossa, não mexe em nada
            if FindWindowW(w("Shell_TrayWnd").as_ptr(), std::ptr::null()) == h {
                return;
            }
            for e in bandejas_explorer() {
                SetWindowPos(e, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// Roda `f` com a bandeja do Explorer na frente da nossa. O `SHAppBarMessage` fala com a primeira
/// "Shell_TrayWnd": pela nossa, o Explorer responde "ok" mas não muda a área útil (janelas maximizadas
/// ficavam no tamanho antigo quando a barra mudava de altura/modo).
pub fn com_explorer_na_frente(f: impl FnOnce()) {
    // a nossa bandeja falsa e a da barra de cima do estilo Dock (outro processo) saem da frente por um instante
    let nossa = BANDEJA.with(|b| *b.borrow());
    let falsas = bandejas_falsas();
    unsafe {
        for &h in &falsas {
            SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        f();
        for &h in &falsas {
            if h != nossa {
                SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
    manter_na_frente();
}

/// "Shell_TrayWnd" que não são do Explorer (as bandejas falsas do Orion).
fn bandejas_falsas() -> Vec<HWND> {
    let mut v = vec![];
    unsafe {
        let mut explorer = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut explorer);
        let mut h = FindWindowExW(0, 0, w("Shell_TrayWnd").as_ptr(), std::ptr::null());
        while h != 0 {
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            if pid != explorer {
                v.push(h);
            }
            h = FindWindowExW(0, h, w("Shell_TrayWnd").as_ptr(), std::ptr::null());
        }
    }
    v
}

pub fn parar() {
    fechar_popup();
    let explorer = bandejas_explorer();
    let h = BANDEJA.with(|b| std::mem::replace(&mut *b.borrow_mut(), 0));
    if h != 0 {
        unsafe {
            // a janela é da outra thread: pede para ela fechar e encerrar
            PostMessageW(h, WM_CLOSE, 0, 0);
            let t = THREAD_BANDEJA.load(std::sync::atomic::Ordering::SeqCst);
            for _ in 0..50 {
                if THREAD_BANDEJA.load(std::sync::atomic::Ordering::SeqCst) == 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let _ = t;
            for e in explorer {
                SetWindowPos(e, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
    ICONES.with(|i| {
        for x in i.borrow_mut().drain(..) {
            if x.hicon != 0 {
                tela::esquecer_icone(x.hicon);
                unsafe { DestroyIcon(x.hicon) };
            }
        }
    });
}

fn texto16(v: &[u16]) -> String {
    let n = v.iter().position(|&c| c == 0).unwrap_or(v.len());
    String::from_utf16_lossy(&v[..n])
}

fn avisar() {
    if let Some(f) = AO_MUDAR.with(|a| *a.borrow()) {
        f();
    }
    let p = POPUP_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if p != 0 {
        unsafe { InvalidateRect(p, std::ptr::null(), 0) };
    }
}

// ------------------------------------------------------------------ lembrar os ícones
// Alguns apps não registram o ícone de novo quando a barra reinicia. Guardamos o básico (janela, número,
// mensagem de clique) num arquivo; ao abrir, quem ainda estiver aberto volta para a lista na hora.
fn arquivo_cache() -> std::path::PathBuf {
    std::env::temp_dir().join("orion_bandeja.txt")
}

fn salvar_cache() {
    let linhas: Vec<String> = ICONES.with(|l| l.borrow().iter().filter(|x| x.guid.is_none() && x.hwnd != 0).map(|x| {
        format!("{}\t{}\t{}\t{}\t{}\t{}", x.hwnd, x.id, x.callback, x.versao, x.oculto as u8, x.dica.replace(['\t', '\n', '\r'], " "))
    }).collect());
    let _ = std::fs::write(arquivo_cache(), linhas.join("\n"));
}

fn carregar_cache() {
    let Ok(txt) = std::fs::read_to_string(arquivo_cache()) else { return };
    let mut novos = 0;
    for l in txt.lines() {
        let c: Vec<&str> = l.splitn(6, '\t').collect();
        if c.len() < 6 {
            continue;
        }
        let (Ok(hwnd), Ok(id), Ok(cb), Ok(ver)) = (c[0].parse::<isize>(), c[1].parse::<u32>(), c[2].parse::<u32>(), c[3].parse::<u32>()) else { continue };
        if unsafe { IsWindow(hwnd) } == 0 {
            continue; // o app fechou
        }
        let exe = crate::exe_da_janela(hwnd);
        let chave = format!("{}:{}", exe.to_lowercase(), id);
        if ICONES.with(|x| x.borrow().iter().any(|i| i.chave == chave)) {
            continue;
        }
        // o ícone de verdade chega quando o app mudar; até lá, o ícone do programa
        let hicon = if exe.is_empty() { 0 } else { crate::shell::icone(&exe, 32) };
        if hicon == 0 {
            continue;
        }
        ICONES.with(|x| x.borrow_mut().push(Icone { chave, hwnd, id, guid: None, callback: cb, hicon, dica: c[5].to_string(),
                                                   versao: ver, oculto: c[4] == "1" }));
        novos += 1;
    }
    if novos > 0 {
        avisar();
    }
}

/// Um ícone que o Windows contou que existe (pela lista dele). Se ainda não temos, entra na setinha;
/// e o app é chamado para se registrar aqui também (aí os cliques ficam 100% iguais ao Windows).
fn do_windows(it: crate::traynotify::Item) {
    let chave = match it.guid {
        Some(g) => format!("g:{:02x?}", g),
        None => format!("{}:{}", it.exe.to_lowercase(), it.id),
    };
    // o Windows guarda também o HISTÓRICO de ícones (apps que nem estão abertos) e os dele mesmo
    // (som, rede...): só entra quem está rodando agora e não é do Explorer
    if !it.removido {
        let vivo = it.hwnd != 0 && unsafe { IsWindow(it.hwnd) } != 0;
        let e_explorer = it.exe.to_lowercase().ends_with("\\explorer.exe") || crate::exe_da_janela(it.hwnd).to_lowercase().ends_with("\\explorer.exe");
        if !vivo || e_explorer {
            return;
        }
    }
    let mut novo_sem_clique = false;
    let mudou = ICONES.with(|l| {
        let mut l = l.borrow_mut();
        // o mesmo ícone = mesma janela + mesmo número (ou o mesmo GUID)
        let pos = l.iter().position(|x| (it.guid.is_some() && x.guid == it.guid) || (it.hwnd != 0 && x.hwnd == it.hwnd && x.id == it.id));
        if it.removido {
            if let Some(i) = pos {
                let x = l.remove(i);
                if x.hicon != 0 {
                    tela::esquecer_icone(x.hicon);
                    unsafe { DestroyIcon(x.hicon) };
                }
                return true;
            }
            return false;
        }
        match pos {
            Some(i) => {
                let x = &mut l[i];
                if !it.dica.is_empty() {
                    x.dica = it.dica.clone();
                }
                // (ou o app se registrou aqui sem imagem, como o WhatsApp: usa a do Windows, senão some)
                if it.icone != 0 && (x.callback == 0 || x.hicon == 0) {
                    // ícone só nosso (do Windows): acompanha as mudanças
                    if x.hicon != 0 {
                        tela::esquecer_icone(x.hicon);
                        unsafe { DestroyIcon(x.hicon) };
                    }
                    x.hicon = unsafe { CopyIcon(it.icone) };
                }
                true
            }
            None => {
                let mut hicon = if it.icone != 0 { unsafe { CopyIcon(it.icone) } } else { 0 };
                if hicon == 0 && !it.exe.is_empty() {
                    hicon = crate::shell::icone(&it.exe, 32);
                }
                if hicon == 0 {
                    return false;
                }
                l.push(Icone { chave: chave.clone(), hwnd: it.hwnd, id: it.id, guid: it.guid, callback: 0, hicon, dica: it.dica.clone(),
                               versao: 0, oculto: false });
                novo_sem_clique = true;
                true
            }
        }
    });
    // só uma vez por minuto para cada app: alguns (Raycast, WhatsApp) tiram e põem o ícone de novo ao
    // receber o pedido, o Windows avisa como "novo" e o pedido se repetia sem parar (os ícones piscavam)
    static PEDIDOS: std::sync::Mutex<Vec<(isize, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());
    let pode = novo_sem_clique && it.hwnd != 0 && PEDIDOS.lock().map(|mut p| {
        p.retain(|(_, t)| t.elapsed().as_secs() < 60);
        let ja = p.iter().any(|(h, _)| *h == it.hwnd);
        if !ja {
            p.push((it.hwnd, std::time::Instant::now()));
        }
        !ja
    }).unwrap_or(false);
    if pode {
        // pede só para esse app se registrar aqui (vai direto para a janela dele, até as "invisíveis")
        unsafe {
            let msg = RegisterWindowMessageW(w("TaskbarCreated").as_ptr());
            PostMessageW(it.hwnd, msg, 0, 0);
        }
    }
    if mudou {
        avisar();
    }
}

/// Mensagem de clique e versão que o app registrou no Explorer, lidas da barra de ícones dele.
/// O Windows 11 novo não tem mais essa barra: aí devolve None.
fn registro_do_explorer(hwnd: isize, id: u32) -> Option<(u32, u32)> {
    unsafe {
        let achar = |pai: HWND, classe: &str| FindWindowExW(pai, 0, w(classe).as_ptr(), std::ptr::null());
        let mut barras = vec![];
        for b in bandejas_explorer() {
            let area = achar(b, "TrayNotifyWnd");
            if area != 0 {
                let pager = achar(area, "SysPager");
                if pager != 0 {
                    barras.push(achar(pager, "ToolbarWindow32"));
                }
            }
        }
        let escondidos = achar(0, "NotifyIconOverflowWindow");
        if escondidos != 0 {
            barras.push(achar(escondidos, "ToolbarWindow32"));
        }
        barras.into_iter().filter(|&b| b != 0).find_map(|b| registro_na_barra(b, hwnd, id))
    }
}

unsafe fn registro_na_barra(barra: HWND, hwnd: isize, id: u32) -> Option<(u32, u32)> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Memory::*;
    use windows_sys::Win32::System::Threading::*;
    const TB_GETBUTTON: u32 = WM_USER + 23;
    const TB_BUTTONCOUNT: u32 = WM_USER + 24;
    /// TBBUTTON de 64 bits (`dados` aponta para o registro do ícone).
    #[repr(C)]
    struct Botao { imagem: i32, comando: i32, estado: [u8; 8], dados: usize, texto: isize }
    #[repr(C)]
    struct Registro { hwnd: isize, id: u32, callback: u32, estado: u32, versao: u32 }

    let pedir = |msg: u32, wp: usize, lp: isize| -> Option<usize> {
        let mut r = 0usize;
        (SendMessageTimeoutW(barra, msg, wp, lp, SMTO_ABORTIFHUNG, 300, &mut r) != 0).then_some(r)
    };
    let mut pid = 0u32;
    GetWindowThreadProcessId(barra, &mut pid);
    let proc = OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_READ, 0, pid);
    if proc == 0 {
        return None;
    }
    let longe = VirtualAllocEx(proc, std::ptr::null(), std::mem::size_of::<Botao>(), MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    let mut achou = None;
    if !longe.is_null() {
        for i in 0..pedir(TB_BUTTONCOUNT, 0, 0).unwrap_or(0).min(500) {
            match pedir(TB_GETBUTTON, i, longe as isize) {
                None => break, // Explorer travado: não insiste
                Some(0) => continue,
                _ => {}
            }
            let mut b: Botao = std::mem::zeroed();
            let mut r: Registro = std::mem::zeroed();
            if ReadProcessMemory(proc, longe, &mut b as *mut _ as *mut _, std::mem::size_of::<Botao>(), std::ptr::null_mut()) != 0
                && ReadProcessMemory(proc, b.dados as *const _, &mut r as *mut _ as *mut _, std::mem::size_of::<Registro>(), std::ptr::null_mut()) != 0
                && r.hwnd == hwnd && r.id == id && r.callback != 0
            {
                achou = Some((r.callback, if r.versao <= 4 { r.versao } else { 0 }));
                break;
            }
        }
        VirtualFreeEx(proc, longe, 0, MEM_RELEASE);
    }
    CloseHandle(proc);
    achou
}

/// Ícone que veio só da lista do Windows (sem o jeito de clicar do app): esquerdo abre o app, direito mostra opções.
fn clique_sem_registro(hwnd: isize, direito: bool) {
    let exe = crate::exe_da_janela(hwnd);
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    let janela_do_app = || -> HWND {
        struct Busca { pid: u32, achou: HWND }
        unsafe extern "system" fn cada(h: HWND, lp: LPARAM) -> BOOL {
            let b = &mut *(lp as *mut Busca);
            let mut p = 0u32;
            GetWindowThreadProcessId(h, &mut p);
            if p == b.pid && IsWindowVisible(h) != 0 && GetWindowTextLengthW(h) > 0 && GetWindow(h, GW_OWNER) == 0 {
                b.achou = h;
                return 0;
            }
            1
        }
        let mut b = Busca { pid, achou: 0 };
        unsafe { EnumWindows(Some(cada), &mut b as *mut _ as LPARAM) };
        b.achou
    };
    let abrir_app = || {
        let j = janela_do_app();
        if j != 0 {
            crate::ativar(j);
        } else if !exe.is_empty() {
            crate::abrir(&exe); // apps que ficam só na bandeja mostram a janela quando abertos de novo
        }
    };
    if !direito {
        abrir_app();
        return;
    }
    use crate::contexto::Item as I;
    let nome = exe.rsplit(['\\', '/']).next().unwrap_or("o app").trim_end_matches(".exe").to_string();
    let itens = vec![I::novo(1, &format!("Abrir {nome}"), "\u{E8A7}"), I::novo(2, "Abrir o local do arquivo", "\u{E838}"),
                     I::separador(), I::novo(3, &format!("Fechar {nome}"), "\u{E711}").perigoso()];
    let dono = POPUP.with(|p| p.borrow().as_ref().map(|x| x.hwnd)).unwrap_or(0);
    match crate::mostrar_menu(dono, itens) {
        1 => abrir_app(),
        2 => crate::abrir_local(&exe),
        3 => crate::finalizar_processo(pid),
        _ => {}
    }
}

fn tratar(d: &DadosBandeja) -> bool {
    let usa_guid = d.flags & NIF_GUID != 0;
    let mesmo = |x: &Icone| (usa_guid && x.guid == Some(d.guid)) || (x.hwnd == d.hwnd as isize && x.id == d.id);
    let r = ICONES.with(|lista| {
        let mut lista = lista.borrow_mut();
        let pos = lista.iter().position(|x| mesmo(x));
        match d.mensagem {
            0 | 1 => {
                // NIM_ADD / NIM_MODIFY
                // NIM_ADD de um ícone que já temos (veio do arquivo): só atualiza
                if d.mensagem == 1 && pos.is_none() && (d.flags & NIF_ICON == 0 || d.hicon == 0) {
                    return false;
                }
                let i = match pos {
                    Some(i) => i,
                    None => {
                        let chave = if usa_guid { format!("g:{:02x?}", d.guid) }
                                    else { format!("{}:{}", crate::exe_da_janela(d.hwnd as isize).to_lowercase(), d.id) };
                        lista.push(Icone { chave, hwnd: d.hwnd as isize, id: d.id, guid: if usa_guid { Some(d.guid) } else { None },
                                           callback: 0, hicon: 0, dica: String::new(), versao: 0, oculto: false });
                        lista.len() - 1
                    }
                };
                let x = &mut lista[i];
                x.hwnd = d.hwnd as isize;
                x.id = d.id;
                if d.flags & NIF_MESSAGE != 0 {
                    x.callback = d.callback;
                }
                // ícone novo (sem ícone = o app está "piscando": mantém o último, igual ao Windows, sem sumir)
                if d.flags & NIF_ICON != 0 && d.hicon != 0 {
                    let novo = unsafe { CopyIcon(d.hicon as isize) };
                    if novo != 0 {
                        if x.hicon != 0 {
                            tela::esquecer_icone(x.hicon);
                            unsafe { DestroyIcon(x.hicon) };
                        }
                        x.hicon = novo;
                    }
                }
                if x.hicon == 0 {
                    // chegou sem imagem (ou ela não deu para copiar): o ícone do programa, para não sumir da setinha
                    let exe = crate::exe_da_janela(x.hwnd);
                    if !exe.is_empty() {
                        x.hicon = crate::shell::icone(&exe, 32);
                    }
                }
                if d.flags & NIF_TIP != 0 {
                    x.dica = texto16(&d.dica);
                }
                // "escondido" só vale numa mudança (NIM_MODIFY): o WhatsApp se registra já escondido e
                // nunca mostra depois, mas na barra do Windows ele aparece
                if d.mensagem == 1 && d.flags & NIF_STATE != 0 && d.mascara_estado & NIS_HIDDEN != 0 {
                    x.oculto = d.estado & NIS_HIDDEN != 0;
                }
                true
            }
            2 => {
                // NIM_DELETE
                if let Some(i) = pos {
                    let x = lista.remove(i);
                    if x.hicon != 0 {
                        tela::esquecer_icone(x.hicon);
                        unsafe { DestroyIcon(x.hicon) };
                    }
                    true
                } else {
                    false
                }
            }
            4 => {
                // NIM_SETVERSION
                if let Some(i) = pos {
                    lista[i].versao = d.versao;
                    true
                } else {
                    false
                }
            }
            _ => pos.is_some(),
        }
    });
    if r {
        avisar();
        salvar_cache();
    }
    r
}

/// Se algo der errado aqui dentro, o erro é anotado e a barra continua viva (não fecha sozinha).
unsafe extern "system" fn proc_bandeja(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| proc_bandeja_dentro(hwnd, msg, wp, lp))) {
        Ok(r) => r,
        Err(_) => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn proc_bandeja_dentro(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_CLOSE {
        DestroyWindow(hwnd);
        return 0;
    }
    if msg == WM_DESTROY {
        crate::traynotify::parar();
        PostQuitMessage(0);
        return 0;
    }
    if msg == WM_APP + 30 {
        pedir_icones_agora();
        return 0;
    }
    let explorer = bandeja_explorer();
    match msg {
        WM_COPYDATA => {
            let cds = &*(lp as *const COPYDATASTRUCT);
            // repassa tudo para o Explorer (assim nada quebra; e se a barra fechar, ele já tem tudo)
            let mut resp: usize = 0;
            if explorer != 0 {
                SendMessageTimeoutW(explorer, WM_COPYDATA, wp, lp, SMTO_ABORTIFHUNG, 1500, &mut resp);
            }
            let resp = resp as isize;
            if cds.dwData == 1 && cds.cbData as usize >= std::mem::size_of::<DadosBandeja>() - 20 && !cds.lpData.is_null() {
                let mut d: DadosBandeja = std::mem::zeroed();
                let n = (cds.cbData as usize).min(std::mem::size_of::<DadosBandeja>());
                std::ptr::copy_nonoverlapping(cds.lpData as *const u8, &mut d as *mut _ as *mut u8, n);
                if d.assinatura == 0x34753423 {
                    let ok = tratar(&d);
                    return if ok || resp != 0 { 1 } else { 0 };
                }
            }
            resp
        }
        // outras mensagens para a barra do Windows (comandos, etc.): quem responde é o Explorer
        m if explorer != 0 && (m == WM_COMMAND || m >= WM_USER) => {
            let mut r: usize = 0;
            SendMessageTimeoutW(explorer, m, wp, lp, SMTO_ABORTIFHUNG, 1500, &mut r);
            r as isize
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ------------------------------------------------------------------ cliques nos ícones
fn makelong(a: i32, b: i32) -> isize {
    ((a as u32 & 0xffff) | ((b as u32 & 0xffff) << 16)) as i32 as isize
}

/// Manda o clique para o programa do ícone, do jeito que ele espera (versão antiga ou nova).
fn clicar_icone(i: usize, direito: bool, duplo: bool) {
    let dados = ICONES.with(|l| l.borrow().get(i).map(|x| (x.hwnd, x.id, x.callback, x.versao)));
    let Some((hwnd, id, mut cb, mut versao)) = dados else { return };
    if cb == 0 {
        // o app não se registrou aqui (Wallpaper Engine, Spotify...): o Explorer sabe como avisá-lo do clique
        let Some(r) = registro_do_explorer(hwnd, id) else {
            clique_sem_registro(hwnd, direito);
            return;
        };
        (cb, versao) = r;
        ICONES.with(|l| {
            if let Some(x) = l.borrow_mut().iter_mut().find(|x| x.hwnd == hwnd && x.id == id) {
                x.callback = cb;
                x.versao = versao;
            }
        });
    }
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        AllowSetForegroundWindow(pid);
        let mut p: POINT = std::mem::zeroed();
        GetCursorPos(&mut p);
        let enviar = |m: u32| {
            if versao >= 4 {
                PostMessageW(hwnd, cb, makelong(p.x, p.y) as usize, makelong(m as i32, id as i32));
            } else {
                PostMessageW(hwnd, cb, id as usize, m as isize);
            }
        };
        if direito {
            enviar(WM_RBUTTONDOWN);
            enviar(WM_RBUTTONUP);
            if versao >= 4 {
                enviar(WM_CONTEXTMENU);
            }
        } else if duplo {
            enviar(WM_LBUTTONDBLCLK);
            enviar(WM_LBUTTONUP);
        } else {
            enviar(WM_LBUTTONDOWN);
            enviar(WM_LBUTTONUP);
            if versao >= 4 {
                enviar(0x400); // NIN_SELECT
            }
        }
    }
}

// ------------------------------------------------------------------ janelinha da setinha
pub fn aberto() -> bool {
    POPUP.with(|p| p.borrow().is_some())
}

pub fn fechar_popup() {
    if let Some(h) = POPUP.with(|p| p.borrow().as_ref().map(|x| x.hwnd)) {
        unsafe { DestroyWindow(h) };
    }
}

fn medidas(esc: f32, win11: bool, n: usize) -> (i32, i32, i32, i32, i32) {
    let px = |v: f32| (v * esc).round() as i32;
    let cel = px(if win11 { 40.0 } else { 40.0 });
    let colunas = if n <= 4 { n.max(1) } else if n <= 9 { 3usize.max((n as f32).sqrt().ceil() as usize) } else { 5 } as i32;
    let linhas = ((n as i32 + colunas - 1) / colunas).max(1);
    let pad = px(if win11 { 8.0 } else { 4.0 });
    let rodape = px(if win11 { 30.0 } else { 26.0 });
    (cel, colunas, linhas, pad, rodape)
}

/// Abre (ou fecha) a lista de apps em segundo plano em cima da setinha.
pub fn alternar(barra: &RECT, centro_x: i32, esc: f32, estilo: Estilo) {
    if aberto() {
        fechar_popup();
        return;
    }
    if FECHOU.with(|f| f.borrow().map(|t| t.elapsed().as_millis() < 250).unwrap_or(false)) {
        return;
    }
    let n = da_setinha(&estilo.fixos).len();
    let (cel, colunas, linhas, pad, rodape) = medidas(esc, estilo.win11, n);
    let larg = (colunas * cel + pad * 2).max((180.0 * esc) as i32);
    let alt = linhas * cel + pad * 2 + rodape;
    let margem = if estilo.win11 { (12.0 * esc) as i32 } else { 0 };
    unsafe {
        let mon = MonitorFromPoint(POINT { x: centro_x, y: barra.top }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let x = (centro_x - larg / 2).clamp(mi.rcMonitor.left + 4, mi.rcMonitor.right - larg - 4);
        let em_cima = barra.top <= mi.rcMonitor.top + 2;
        let y = if em_cima { barra.bottom + margem } else { barra.top - alt - margem };
        let inst = GetModuleHandleW(std::ptr::null());
        let classe = w("OrionBandeja");
        let wc = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(proc_popup),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: 0,
            hCursor: LoadCursorW(0, IDC_ARROW),
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: classe.as_ptr(),
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED, classe.as_ptr(), w("Apps em segundo plano").as_ptr(),
                                   WS_POPUP, x, y, larg, alt, 0, 0, inst, std::ptr::null());
        if hwnd == 0 {
            return;
        }
        let canto: i32 = if estilo.win11 { 2 } else { 1 };
        DwmSetWindowAttribute(hwnd, 33, &canto as *const i32 as *const _, 4);
        SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
        let ui = w("Segoe UI");
        let fonte = CreateFontW(-((12.0 * esc) as i32), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, ui.as_ptr());
        POPUP.with(|p| *p.borrow_mut() = Some(Popup { hwnd, esc, estilo, hover: None, areas: vec![], fonte, abriu: Instant::now() }));
        POPUP_HWND.store(hwnd, std::sync::atomic::Ordering::Relaxed);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetTimer(hwnd, 1, 15, None); // animação de abrir
    }
}

fn desenhar_popup(hwnd: HWND, hdc: HDC) {
    let mut rc: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut rc) };
    let Some((esc, fundo, destaque, texto, win11, hover, fonte, fixos)) = POPUP.with(|p| {
        p.borrow().as_ref().map(|x| (x.esc, x.estilo.fundo, x.estilo.destaque, x.estilo.texto, x.estilo.win11, x.hover, x.fonte, x.estilo.fixos.clone()))
    }) else { return };
    let mut t = Tela::nova(rc.right, rc.bottom);
    let fundo_p = crate::misturar(fundo, 0xffffff, if win11 { 0.06 } else { 0.08 });
    t.caixa(0.0, 0.0, rc.right as f32, rc.bottom as f32, 0.0, fundo_p, 1.0);
    if !win11 {
        t.contorno(0.0, 0.0, rc.right as f32, rc.bottom as f32, 0.0, crate::misturar(fundo_p, 0xffffff, 0.12), 1.0);
    }
    let idx = da_setinha(&fixos);
    let icones: Vec<(HICON, String)> = ICONES.with(|l| { let l = l.borrow(); idx.iter().map(|&i| (l[i].hicon, l[i].dica.clone())).collect() });
    let (cel, colunas, _linhas, pad, rodape) = medidas(esc, win11, icones.len());
    let x0 = (rc.right - colunas * cel) / 2;
    let tam = (16.0 * esc).round() as i32;
    let mut areas = vec![];
    for (i, (h, _)) in icones.iter().enumerate() {
        let (c, l) = (i as i32 % colunas, i as i32 / colunas);
        let r = RECT { left: x0 + c * cel, top: pad + l * cel, right: x0 + (c + 1) * cel, bottom: pad + (l + 1) * cel };
        if hover == Some(i) {
            let m = if win11 { 3.0 * esc } else { 0.0 };
            t.caixa(r.left as f32 + m, r.top as f32 + m, r.right as f32 - m, r.bottom as f32 - m, if win11 { 4.0 * esc } else { 0.0 },
                    crate::misturar(fundo_p, 0xffffff, 0.1), 1.0);
        }
        if let Some(img) = tela::icone(*h, tam) {
            t.imagem(&img, tam, tam, (r.left + r.right - tam) / 2, (r.top + r.bottom - tam) / 2, 1.0);
        }
        areas.push(r);
    }
    // rodapé: nome do app embaixo do mouse (ou o título)
    let dica = match hover.and_then(|i| icones.get(i)) {
        Some((_, d)) if !d.is_empty() => d.lines().next().unwrap_or("").to_string(),
        _ if icones.is_empty() => "Nenhum app em segundo plano".into(),
        _ => "Arraste um ícone para a barra para deixá-lo lá".into(),
    };
    let rr = RECT { left: pad + (4.0 * esc) as i32, top: rc.bottom - rodape, right: rc.right - pad, bottom: rc.bottom - (2.0 * esc) as i32 };
    t.caixa(pad as f32, (rc.bottom - rodape) as f32, (rc.right - pad) as f32, (rc.bottom - rodape) as f32 + 1.0, 0.0, crate::misturar(fundo_p, 0xffffff, 0.1), 1.0);
    t.texto(&dica, fonte, rr, 0, crate::misturar(texto, fundo_p, if hover.is_some() { 0.0 } else { 0.35 }), 1.0);
    let _ = destaque;
    unsafe { BitBlt(hdc, 0, 0, rc.right, rc.bottom, t.dc, 0, 0, SRCCOPY) };
    POPUP.with(|p| {
        if let Some(x) = p.borrow_mut().as_mut() {
            x.areas = areas;
        }
    });
}

fn indice_em(x: i32, y: i32) -> Option<usize> {
    POPUP.with(|p| p.borrow().as_ref().and_then(|pp| pp.areas.iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)))
}

/// Posição do ícone na lista completa (a janelinha só mostra os que não estão fixos na barra).
fn indice_real(visivel: usize) -> Option<usize> {
    let fixos = POPUP.with(|p| p.borrow().as_ref().map(|x| x.estilo.fixos.clone())).unwrap_or_default();
    da_setinha(&fixos).get(visivel).copied()
}

/// Janelinha com o ícone que segue o mouse enquanto você arrasta.
fn fantasma(h: HICON, esc: f32) -> HWND {
    let tam = (24.0 * esc) as i32;
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let classe = w("OrionFantasma");
        let wc = WNDCLASSW { style: 0, lpfnWndProc: Some(DefWindowProcW), cbClsExtra: 0, cbWndExtra: 0, hInstance: inst, hIcon: 0,
                             hCursor: 0, hbrBackground: 0, lpszMenuName: std::ptr::null(), lpszClassName: classe.as_ptr() };
        RegisterClassW(&wc);
        let f = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                                classe.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, tam, tam, 0, 0, inst, std::ptr::null());
        let mut t = Tela::nova(tam, tam);
        if let Some(img) = tela::icone(h, (16.0 * esc) as i32) {
            let s = (16.0 * esc) as i32;
            t.caixa(0.0, 0.0, tam as f32, tam as f32, 5.0 * esc, 0x2b2b2b, 0.85);
            t.imagem(&img, s, s, (tam - s) / 2, (tam - s) / 2, 1.0);
        }
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        t.mostrar(f, p.x - tam / 2, p.y - tam / 2, 230);
        ShowWindow(f, SW_SHOWNOACTIVATE);
        f
    }
}

/// Se algo der errado aqui dentro, o erro é anotado e a barra continua viva (não fecha sozinha).
unsafe extern "system" fn proc_popup(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| proc_popup_dentro(hwnd, msg, wp, lp))) {
        Ok(r) => r,
        Err(_) => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn proc_popup_dentro(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let xy = || ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            desenhar_popup(hwnd, hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER => {
            // abre com um "fade" rápido (150 ms)
            let t = POPUP.with(|p| p.borrow().as_ref().map(|x| x.abriu.elapsed().as_secs_f32())).unwrap_or(1.0);
            let k = (t / 0.15).min(1.0);
            let suave = 1.0 - (1.0 - k).powi(3);
            SetLayeredWindowAttributes(hwnd, 0, (suave * 255.0) as u8, LWA_ALPHA);
            if k >= 1.0 {
                KillTimer(hwnd, 1);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = xy();
            if let Some(i) = indice_em(x, y) {
                ARRASTO.with(|a| *a.borrow_mut() = Some((i, x, y, false, 0)));
                SetCapture(hwnd);
            }
            0
        }
        WM_MOUSEMOVE if ARRASTO.with(|a| a.borrow().is_some()) => {
            let (x, y) = xy();
            let esc = POPUP.with(|p| p.borrow().as_ref().map(|x| x.esc)).unwrap_or(1.0);
            let (i, x0, y0, ativo, f) = ARRASTO.with(|a| a.borrow().unwrap());
            if !ativo && ((x - x0).abs() > 6 || (y - y0).abs() > 6) {
                // começou a arrastar: cria o "fantasma" do ícone
                let h = indice_real(i).and_then(|r| ICONES.with(|l| l.borrow().get(r).map(|x| x.hicon))).unwrap_or(0);
                let fh = fantasma(h, esc);
                ARRASTO.with(|a| *a.borrow_mut() = Some((i, x0, y0, true, fh)));
            } else if ativo && f != 0 {
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(f, &mut r);
                let tam = r.right - r.left;
                SetWindowPos(f, HWND_TOPMOST, p.x - tam / 2, p.y - tam / 2, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy();
            let novo = indice_em(x, y);
            let mudou = POPUP.with(|p| p.borrow_mut().as_mut().map(|pp| {
                let m = pp.hover != novo;
                pp.hover = novo;
                m
            })).unwrap_or(false);
            if mudou {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        0x02A3 => {
            POPUP.with(|p| p.borrow_mut().as_mut().map(|pp| pp.hover = None));
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_LBUTTONUP if ARRASTO.with(|a| a.borrow().map(|x| x.3).unwrap_or(false)) => {
            let (i, _, _, _, f) = ARRASTO.with(|a| a.borrow_mut().take()).unwrap();
            ReleaseCapture();
            if f != 0 {
                DestroyWindow(f);
            }
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            let chave = indice_real(i).and_then(|r| ICONES.with(|l| l.borrow().get(r).map(|x| x.chave.clone())));
            if let (Some(c), Some(soltar)) = (chave, AO_SOLTAR.with(|a| *a.borrow())) {
                if soltar(c, p.x, p.y) {
                    DestroyWindow(hwnd);
                }
            }
            0
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_LBUTTONDBLCLK => {
            if msg == WM_LBUTTONUP {
                ARRASTO.with(|a| *a.borrow_mut() = None);
                ReleaseCapture();
            }
            let (x, y) = xy();
            if let Some(i) = indice_em(x, y).and_then(indice_real) {
                let direito = msg == WM_RBUTTONUP;
                let duplo = msg == WM_LBUTTONDBLCLK;
                // fecha a lista antes: se ela fechar depois, rouba o foco e o menu do app some na hora
                ShowWindow(hwnd, SW_HIDE);
                DestroyWindow(hwnd);
                if direito {
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
                clicar_icone(i, direito, duplo);
            }
            0
        }
        WM_KEYDOWN => {
            if wp as u16 == VK_ESCAPE {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xffff) == 0 && ARRASTO.with(|a| a.borrow().is_none()) {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            POPUP.with(|p| {
                let Ok(mut g) = p.try_borrow_mut() else { return };
                if let Some(x) = g.take() {
                    DeleteObject(x.fonte);
                }
            });
            FECHOU.with(|f| *f.borrow_mut() = Some(Instant::now()));
            POPUP_HWND.store(0, std::sync::atomic::Ordering::Relaxed);
            avisar();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[allow(dead_code)]
fn proprio_processo() -> u32 {
    unsafe { GetCurrentProcessId() }
}

#[cfg(test)]
mod testes {
    /// Com a barra aberta: todo app que ficou sem o código de clique precisa ser achado no Explorer.
    /// Rodar à mão: cargo test explorer_sabe -- --ignored --nocapture
    #[test]
    #[ignore]
    fn explorer_sabe_o_clique() {
        let txt = std::fs::read_to_string(super::arquivo_cache()).unwrap();
        let mut faltou = 0;
        for l in txt.lines() {
            let c: Vec<&str> = l.split('\t').collect();
            let (h, id, cb, v) = (c[0].parse::<isize>().unwrap(), c[1].parse::<u32>().unwrap(), c[2].parse::<u32>().unwrap(), c[3].parse::<u32>().unwrap());
            let r = super::registro_do_explorer(h, id);
            println!("{} cache={cb:#x}/{v} explorer={r:x?}", crate::exe_da_janela(h));
            if cb == 0 && r.is_none() {
                faltou += 1;
            }
            if let (true, Some(r)) = (cb != 0, r) {
                assert_eq!(r, (cb, v));
            }
        }
        assert_eq!(faltou, 0);
    }
}
