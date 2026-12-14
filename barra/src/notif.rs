//! Notificações do Windows para a barra: lê a lista oficial (UserNotificationListener), espera o Windows avisar que
//! chegou algo (registro de eventos, sem ficar consultando) e, só se a pessoa ligar, cala o aviso do próprio Windows.
//! O conteúdo é pessoal: fica só na memória. Nunca escrever título, texto ou nome de app em arquivo ou log.

use crate::w;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use windows::core::PCWSTR;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{NotificationKinds, UserNotification};
use windows::Win32::System::EventLog::*;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// A lista mudou (wParam = quantas chegaram agora).
pub const WM_NOTIF: u32 = WM_APP + 50;

#[derive(Clone, Debug, PartialEq)]
pub struct Nota {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub titulo: String,
    pub texto: String,
    pub quando: i64, // segundos desde 1601 (hora do Windows)
    pub icone: isize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Acesso {
    Esperando,
    Negado,
    Ok,
}

struct Dados {
    notas: Vec<Nota>, // a mais nova primeiro
    novas: Vec<Nota>, // chegaram e ainda não viraram aviso
    vistas: bool,
    acesso: Acesso,
    tirar: Vec<u32>,    // dispensadas aqui, esperando a thread pedir ao Windows
    tiradas: Vec<u32>,  // já pedidas: não voltam para a lista enquanto o Windows ainda as tiver
}

static DADOS: Mutex<Dados> = Mutex::new(Dados { notas: vec![], novas: vec![], vistas: true, acesso: Acesso::Esperando, tirar: vec![], tiradas: vec![] });
static LER: AtomicBool = AtomicBool::new(false);
static TROCAR: AtomicBool = AtomicBool::new(false);
static EVENTO: AtomicIsize = AtomicIsize::new(0);
static JANELA: AtomicIsize = AtomicIsize::new(0);

fn dados() -> std::sync::MutexGuard<'static, Dados> {
    DADOS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Notificações inventadas no lugar das de verdade (para testar e fotografar sem mostrar nada da pessoa).
pub fn exemplo() -> bool {
    static E: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *E.get_or_init(|| std::env::var_os("ORION_NOTIF_EXEMPLO").is_some())
}

/// `ler`: esta barra mostra o ícone. `trocar`: esta barra cuida de calar os avisos do Windows (só a principal).
pub fn ligar(janela: HWND, ler: bool, trocar: bool) {
    JANELA.store(janela, Ordering::SeqCst);
    let mudou = LER.swap(ler, Ordering::SeqCst) != ler;
    let mudou = TROCAR.swap(trocar, Ordering::SeqCst) != trocar || mudou;
    if EVENTO.load(Ordering::SeqCst) == 0 {
        if !ler && !trocar {
            return;
        }
        EVENTO.store(unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) }, Ordering::SeqCst);
        std::thread::spawn(trabalho);
    } else if mudou {
        acordar();
    }
}

fn acordar() {
    let e = EVENTO.load(Ordering::SeqCst);
    if e != 0 {
        unsafe { SetEvent(e) };
    }
}

pub fn lista() -> (Vec<Nota>, Acesso) {
    let d = dados();
    (d.notas.clone(), d.acesso)
}

/// (quantas, tem alguma que chegou depois da última vez que o menu foi aberto)
pub fn contador() -> (usize, bool) {
    let d = dados();
    (d.notas.len(), !d.vistas)
}

pub fn marcar_vistas() {
    let mut d = dados();
    d.vistas = true;
    d.novas.clear();
    drop(d);
    acordar(); // abriu o menu: confere a lista de novo (e a permissão, que pode ter mudado)
}

pub fn pegar_novas() -> Vec<Nota> {
    std::mem::take(&mut dados().novas)
}

pub fn tirar(ids: &[u32]) {
    let mut d = dados();
    d.notas.retain(|n| !ids.contains(&n.id));
    d.novas.retain(|n| !ids.contains(&n.id));
    d.tirar.extend(ids);
    drop(d);
    acordar();
}

/// Uma por uma: o ClearNotifications do Windows não limpa para programa comum (sem pacote da Store).
pub fn limpar() {
    let ids: Vec<u32> = {
        let mut d = dados();
        d.vistas = true;
        d.notas.iter().map(|n| n.id).collect()
    };
    tirar(&ids);
}

/// O que a pessoa tirou some da lista na hora, mesmo que o Windows demore ou não consiga tirar.
fn sem_tiradas(d: &mut Dados, notas: Vec<Nota>) -> Vec<Nota> {
    d.tiradas.retain(|i| notas.iter().any(|n| n.id == *i));
    notas.into_iter().filter(|n| !d.tiradas.contains(&n.id) && !d.tirar.contains(&n.id)).collect()
}

/// "agora", "5 min", "2 h", "3 d"
pub fn ha_quanto(quando: i64, agora: i64) -> String {
    match (agora - quando).max(0) {
        s if s < 60 => "agora".into(),
        s if s < 3600 => format!("{} min", s / 60),
        s if s < 86_400 => format!("{} h", s / 3600),
        s => format!("{} d", s / 86_400),
    }
}

pub fn agora() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) + 11_644_473_600
}

/// Junta por app, na ordem da notificação mais nova de cada um.
pub fn agrupar(notas: &[Nota]) -> Vec<(String, Vec<Nota>)> {
    let mut v: Vec<(String, Vec<Nota>)> = vec![];
    for n in notas {
        let chave = if n.aumid.is_empty() { &n.app } else { &n.aumid };
        match v.iter_mut().find(|(k, _)| k == chave) {
            Some((_, g)) => g.push(n.clone()),
            None => v.push((chave.clone(), vec![n.clone()])),
        }
    }
    v
}

/// Não perturbe (assistente de foco), apresentação ou jogo em tela cheia: a notificação entra na lista sem aviso.
pub fn nao_perturbe() -> bool {
    #[repr(C)]
    struct Nada([u8; 0]);
    #[link(name = "shell32")]
    extern "system" {
        fn SHQueryUserNotificationState(estado: *mut i32) -> i32;
    }
    type Consulta = unsafe extern "system" fn(*const u64, *const Nada, *const Nada, *mut u32, *mut u32, *mut u32) -> i32;
    unsafe {
        let mut e = 5;
        // 3 = jogo em tela cheia, 4 = apresentação, 6 = horário silencioso
        if SHQueryUserNotificationState(&mut e) == 0 && matches!(e, 3 | 4 | 6) {
            return true;
        }
        // o assistente de foco do Windows 10 não tem função pública: só leitura do estado (1 = prioridade, 2 = alarmes)
        let dll = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(w("ntdll.dll").as_ptr());
        let Some(f) = windows_sys::Win32::System::LibraryLoader::GetProcAddress(dll, c"NtQueryWnfStateData".as_ptr() as _) else { return false };
        let f: Consulta = std::mem::transmute(f);
        let nome: u64 = 0x0D83_063E_A3BF_1C75;
        let (mut versao, mut valor, mut tam) = (0u32, 0u32, 4u32);
        f(&nome, std::ptr::null(), std::ptr::null(), &mut versao, &mut valor, &mut tam) == 0 && tam == 4 && matches!(valor, 1 | 2)
    }
}

// ---------------------------------------------------------------- thread de fundo

unsafe extern "system" fn chegou(acao: EVT_SUBSCRIBE_NOTIFY_ACTION, _: *const std::ffi::c_void, _: EVT_HANDLE) -> u32 {
    // só acorda a leitura: o evento em si (que diz o app) nem é aberto
    if acao == EvtSubscribeActionDeliver {
        acordar();
    }
    0
}

fn trabalho() {
    if exemplo() {
        return trabalho_exemplo();
    }
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        // entregue, cancelada ou apagada
        let consulta = w("*[System[(EventID=3052 or EventID=3054 or EventID=3055 or EventID=3056)]]");
        let canal = w("Microsoft-Windows-PushNotification-Platform/Operational");
        let assinou = EvtSubscribe(EVT_HANDLE::default(), None, PCWSTR(canal.as_ptr()), PCWSTR(consulta.as_ptr()), EVT_HANDLE::default(),
                                   None, Some(chegou), EvtSubscribeToFutureEvents.0).is_ok();
        let evento = EVENTO.load(Ordering::SeqCst);
        let mut icones: HashMap<String, isize> = HashMap::new();
        let mut primeira = true;
        loop {
            let (ler, trocar) = (LER.load(Ordering::SeqCst), TROCAR.load(Ordering::SeqCst));
            if ler || trocar {
                let acesso = atualizar(&mut icones, ler, &mut primeira);
                // sem poder ler, calar o Windows esconderia tudo: nesse caso os avisos dele voltam
                avisos::ajustar(trocar && acesso == Acesso::Ok);
            } else {
                let mut d = dados();
                d.notas.clear();
                d.novas.clear();
                primeira = true;
                drop(d);
                avisos::ajustar(false);
            }
            // sem o registro de eventos (desligado por alguém), confere devagar
            let espera = if assinou || !(ler || trocar) { INFINITE } else { 10_000 };
            WaitForSingleObject(evento, espera);
            std::thread::sleep(std::time::Duration::from_millis(80)); // vários eventos juntos viram uma leitura só
        }
    }
}

fn atualizar(icones: &mut HashMap<String, isize>, ler: bool, primeira: &mut bool) -> Acesso {
    let Ok(ouvinte) = UserNotificationListener::Current() else { return definir_acesso(Acesso::Negado) };
    if ouvinte.GetAccessStatus().ok() != Some(UserNotificationListenerAccessStatus::Allowed) {
        return definir_acesso(Acesso::Negado); // quem libera é a pessoa, nas Configurações do Windows
    }
    if !ler {
        return Acesso::Ok;
    }
    let tirar = {
        let mut d = dados();
        let t = std::mem::take(&mut d.tirar);
        d.tiradas.extend(&t);
        t
    };
    for id in tirar {
        let _ = ouvinte.RemoveNotification(id);
    }
    let Ok(v) = ouvinte.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.get()) else { return definir_acesso(Acesso::Ok) };
    let antes = dados().notas.clone();
    let mut notas: Vec<Nota> = vec![];
    let mut novas = vec![];
    for n in &v {
        let Ok(id) = n.Id() else { continue };
        if let Some(a) = antes.iter().find(|a| a.id == id) {
            notas.push(a.clone());
        } else if dados().tiradas.contains(&id) {
            notas.push(Nota { id, app: String::new(), aumid: String::new(), titulo: String::new(), texto: String::new(), quando: 0, icone: 0 });
        } else if let Some(nota) = abrir_nota(&n, id, icones) {
            if !*primeira {
                novas.push(nota.clone());
            }
            notas.push(nota);
        }
    }
    notas.sort_by_key(|n| std::cmp::Reverse((n.quando, n.id)));
    *primeira = false;
    entregar(notas, novas, &antes);
    Acesso::Ok
}

fn definir_acesso(a: Acesso) -> Acesso {
    let mudou = std::mem::replace(&mut dados().acesso, a) != a;
    if mudou {
        avisar(0);
    }
    a
}

fn entregar(notas: Vec<Nota>, mut novas: Vec<Nota>, antes: &[Nota]) {
    let mut d = dados();
    let notas = sem_tiradas(&mut d, notas);
    let mudou = notas != antes || notas.len() != d.notas.len() || d.acesso != Acesso::Ok;
    d.acesso = Acesso::Ok;
    d.notas = notas;
    if !novas.is_empty() {
        d.vistas = false;
        d.novas.append(&mut novas);
        let sobra = d.novas.len().saturating_sub(5);
        d.novas.drain(..sobra);
    }
    let n = d.novas.len();
    drop(d);
    if mudou {
        avisar(n);
    }
}

fn avisar(n: usize) {
    unsafe { PostMessageW(JANELA.load(Ordering::SeqCst), WM_NOTIF, n, 0) };
}

fn abrir_nota(n: &UserNotification, id: u32, icones: &mut HashMap<String, isize>) -> Option<Nota> {
    let info = n.AppInfo().ok();
    let aumid = info.as_ref().and_then(|a| a.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default();
    let app = info.as_ref().and_then(|a| a.DisplayInfo().ok()).and_then(|d| d.DisplayName().ok()).map(|s| s.to_string())
        .filter(|s| !s.is_empty()).unwrap_or_else(|| "Windows".into());
    let mut linhas: Vec<String> = vec![];
    if let Ok(v) = n.Notification().and_then(|x| x.Visual()).and_then(|x| x.GetBinding(&windows::core::HSTRING::from("ToastGeneric")))
        .and_then(|b| b.GetTextElements()) {
        for t in &v {
            if let Ok(s) = t.Text() {
                let s = s.to_string().split_whitespace().collect::<Vec<_>>().join(" ");
                if !s.is_empty() {
                    linhas.push(s.chars().take(300).collect());
                }
            }
        }
    }
    let quando = n.CreationTime().map(|d| d.UniversalTime / 10_000_000).unwrap_or_else(|_| agora());
    let icone = if aumid.is_empty() { 0 } else {
        *icones.entry(aumid.clone()).or_insert_with(|| crate::shell::icone(&format!("shell:AppsFolder\\{aumid}"), 32))
    };
    let titulo = if linhas.is_empty() { "Nova notificação".into() } else { linhas.remove(0) };
    Some(Nota { id, app, aumid, titulo, texto: linhas.join("\n"), quando, icone })
}

/// Lista inventada; de tempos em tempos "chega" mais uma.
fn trabalho_exemplo() {
    unsafe { windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), 0) };
    let g = agora();
    let icone = |p: &str| crate::shell::icone(p, 32);
    let (bloco, calc, pasta) = (icone("C:\\Windows\\notepad.exe"), icone("C:\\Windows\\System32\\calc.exe"), icone("C:\\Windows\\explorer.exe"));
    let nova = |id, app: &str, titulo: &str, texto: &str, ha: i64, icone| Nota {
        id, app: app.into(), aumid: format!("Exemplo.{app}"), titulo: titulo.into(), texto: texto.into(), quando: g - ha, icone };
    let mut notas = vec![
        nova(1, "Mensagens", "Pessoa de exemplo", "Oi! Esta é uma mensagem inventada para testar o menu, com um texto comprido o bastante para ocupar mais de uma linha.", 20, bloco),
        nova(2, "Mensagens", "Grupo de exemplo", "Reunião às 15h", 400, bloco),
        nova(3, "Agenda", "Lembrete de teste", "Beber água", 4000, calc),
        nova(4, "Arquivos", "Cópia terminada", "12 itens copiados", 90_000, pasta),
    ];
    entregar(notas.clone(), vec![], &[]);
    let evento = EVENTO.load(Ordering::SeqCst);
    let mut id = 10;
    let mut proxima = std::time::Instant::now() + std::time::Duration::from_secs(4);
    loop {
        let falta = proxima.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
        unsafe { WaitForSingleObject(evento, falta) };
        let antes = dados().notas.clone();
        let tirar = std::mem::take(&mut dados().tirar);
        notas.retain(|n| !tirar.contains(&n.id));
        let mut novas = vec![];
        if std::time::Instant::now() >= proxima {
            proxima += std::time::Duration::from_secs(4);
            if id < 13 {
                let mut n = nova(id, "Mensagens", "Pessoa de exemplo", &format!("Aviso de teste número {}, chegando agora.", id - 9), 0, bloco);
                n.quando = agora();
                notas.insert(0, n.clone());
                novas.push(n);
                id += 1;
            } else {
                proxima += std::time::Duration::from_secs(86_400);
            }
        }
        entregar(notas.clone(), novas, &antes);
    }
}

// ---------------------------------------------------------------- avisos do Windows

/// Cala o aviso que o Windows mostra, app por app: é a mesma chave "Mostrar faixas de notificação" das Configurações.
/// O valor de antes fica guardado no registro ANTES de mudar; volta ao normal por quatro caminhos: opção desligada,
/// barra fechada, vigia (outro processo, que espera a barra morrer) e RunOnce (faltou luz).
pub mod avisos {
    use super::*;
    use windows_sys::Win32::System::Registry::*;

    const APPS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings";
    const GUARDADO: &str = "Software\\Orion Barra\\AvisosAntes";
    const UMA_VEZ: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce";
    const NOME: &str = "OrionBarraAvisos";
    const CHAVE: &str = "ShowBanner";
    const NAO_TINHA: u32 = u32::MAX;

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static TRAVA: Mutex<()> = Mutex::new(());

    /// Onde ficam as chaves (os testes usam outra pasta do registro).
    #[derive(Clone)]
    pub struct Lugar {
        pub apps: String,
        pub guardado: String,
    }

    impl Lugar {
        pub fn padrao() -> Lugar {
            Lugar { apps: no_teste(APPS), guardado: no_teste(GUARDADO) }
        }
    }

    /// Com ORION_TESTE (a mesma variável do Viewer e do instalador), tudo acontece numa cópia da chave.
    fn no_teste(chave: &str) -> String {
        if testando() { chave.replacen("Software", "Software\\OrionTeste", 1) } else { chave.into() }
    }

    pub fn testando() -> bool {
        std::env::var_os("ORION_TESTE").is_some()
    }

    pub(super) fn ler_num(chave: &str, nome: &str) -> Option<u32> {
        let (mut v, mut t) = (0u32, 4u32);
        unsafe { RegGetValueW(HKEY_CURRENT_USER, w(chave).as_ptr(), w(nome).as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut v as *mut _ as _, &mut t) == 0 }.then_some(v)
    }

    pub(super) fn gravar_num(chave: &str, nome: &str, v: u32) -> bool {
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, w(chave).as_ptr(), w(nome).as_ptr(), REG_DWORD, &v as *const _ as _, 4) == 0 }
    }

    fn apagar(chave: &str, nome: &str) {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, w(chave).as_ptr(), w(nome).as_ptr()) };
    }

    fn abrir_chave(chave: &str) -> Option<HKEY> {
        let mut h = 0;
        (unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, w(chave).as_ptr(), 0, KEY_READ, &mut h) } == 0).then_some(h)
    }

    fn texto(b: &[u16], n: u32) -> String {
        String::from_utf16_lossy(&b[..n as usize])
    }

    /// Apps conhecidos: as pontas da árvore (nome com "\" vira subchave).
    fn apps(raiz: &str, dentro: &str, v: &mut Vec<String>) {
        let chave = if dentro.is_empty() { raiz.to_string() } else { format!("{raiz}\\{dentro}") };
        let Some(h) = abrir_chave(&chave) else { return };
        let mut i = 0;
        loop {
            let mut b = [0u16; 260];
            let mut n = 260u32;
            if unsafe { RegEnumKeyExW(h, i, b.as_mut_ptr(), &mut n, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) } != 0 {
                break;
            }
            let nome = texto(&b, n);
            apps(raiz, &if dentro.is_empty() { nome } else { format!("{dentro}\\{nome}") }, v);
            i += 1;
        }
        unsafe { RegCloseKey(h) };
        if i == 0 && !dentro.is_empty() {
            v.push(dentro.to_string());
        }
    }

    pub(super) fn guardados(l: &Lugar) -> Vec<(String, u32)> {
        let Some(h) = abrir_chave(&l.guardado) else { return vec![] };
        let mut v = vec![];
        loop {
            let mut b = vec![0u16; 1024];
            let (mut n, mut valor, mut t) = (1024u32, 0u32, 4u32);
            if unsafe { RegEnumValueW(h, v.len() as u32, b.as_mut_ptr(), &mut n, std::ptr::null(), std::ptr::null_mut(), &mut valor as *mut _ as _, &mut t) } != 0 {
                break;
            }
            v.push((texto(&b, n), valor));
        }
        unsafe { RegCloseKey(h) };
        v
    }

    /// Cala todos os apps que ainda mostram aviso. Quem a pessoa já tinha calado fica de fora (e continua calado depois).
    pub fn calar(l: &Lugar) {
        let mut v = vec![];
        apps(&l.apps, "", &mut v);
        for a in v {
            let chave = format!("{}\\{a}", l.apps);
            let atual = ler_num(&chave, CHAVE);
            if atual == Some(0) {
                continue;
            }
            // guarda primeiro; se não deu para guardar, não mexe
            if ler_num(&l.guardado, &a).is_some() || gravar_num(&l.guardado, &a, atual.unwrap_or(NAO_TINHA)) {
                gravar_num(&chave, CHAVE, 0);
            }
        }
    }

    pub fn devolver(l: &Lugar) {
        for (a, antes) in guardados(l) {
            let chave = format!("{}\\{a}", l.apps);
            // se não está mais em 0, a pessoa mudou depois: vale o que ela escolheu
            if ler_num(&chave, CHAVE) == Some(0) {
                if antes == NAO_TINHA { apagar(&chave, CHAVE) } else { gravar_num(&chave, CHAVE, antes); }
            }
        }
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, w(&l.guardado).as_ptr()) };
    }

    /// A pessoa calou este app nas Configurações do Windows? (o nosso aviso respeita)
    pub fn silenciado(aumid: &str) -> bool {
        let l = Lugar::padrao();
        let chave = format!("{}\\{aumid}", l.apps);
        ler_num(&chave, "Enabled") == Some(0) || (ler_num(&chave, CHAVE) == Some(0) && ler_num(&l.guardado, aumid).is_none())
    }

    /// Liga/desliga na thread de fundo. Chamado a cada leitura: app novo também é calado.
    pub(super) fn ajustar(ligar: bool) {
        let _t = TRAVA.lock();
        if ligar {
            if !LIGADO.swap(true, Ordering::SeqCst) && !proteger() {
                LIGADO.store(false, Ordering::SeqCst); // sem o vigia não dá para garantir a volta: não mexe
                return;
            }
            calar(&Lugar::padrao());
        } else if DONO.load(Ordering::SeqCst) {
            LIGADO.store(false, Ordering::SeqCst);
            desfazer();
        }
    }

    /// Só a barra principal mexe nisso (a de cima e as dos outros monitores só leem).
    pub static DONO: AtomicBool = AtomicBool::new(false);

    /// Volta tudo ao normal (barra fechando, vigia, RunOnce). Sem nada guardado, não faz nada.
    pub fn desfazer() {
        if abrir_chave(&no_teste(GUARDADO)).map(|h| unsafe { RegCloseKey(h) }).is_some() {
            devolver(&Lugar::padrao());
        }
        apagar(&no_teste(UMA_VEZ), NOME);
    }

    pub fn ao_fechar() {
        if DONO.load(Ordering::SeqCst) {
            let _t = TRAVA.lock();
            TROCAR.store(false, Ordering::SeqCst);
            desfazer();
        }
    }

    fn proteger() -> bool {
        use std::os::windows::process::CommandExt;
        let Ok(exe) = std::env::current_exe() else { return false };
        let cmd: Vec<u16> = w(&format!("\"{}\" --devolver-avisos", exe.display()));
        let ok = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, w(&no_teste(UMA_VEZ)).as_ptr(), w(NOME).as_ptr(), REG_SZ, cmd.as_ptr() as _, (cmd.len() * 2) as u32) } == 0;
        ok && std::process::Command::new(exe).arg("--vigia-avisos").arg(std::process::id().to_string()).creation_flags(0x0800_0000).spawn().is_ok()
    }

    /// Processo do vigia: dorme até a barra acabar (de qualquer jeito) e devolve os avisos.
    pub fn vigiar(pid: u32) {
        unsafe {
            let h: HANDLE = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if h != 0 {
                WaitForSingleObject(h, INFINITE);
                CloseHandle(h);
            }
        }
        desfazer();
    }

    #[cfg(test)]
    mod testes {
        use super::*;

        #[test]
        fn cala_e_devolve_igual() {
            let base = format!("Software\\OrionTeste\\avisos_{}", std::process::id());
            let l = Lugar { apps: format!("{base}\\apps"), guardado: format!("{base}\\antes") };
            let k = |a: &str| format!("{}\\{a}", l.apps);
            gravar_num(&k("App.Um"), "Enabled", 1); // sem ShowBanner
            gravar_num(&k("{guid}\\dois.exe"), CHAVE, 1);
            gravar_num(&k("App.Calado"), CHAVE, 0); // calado pela pessoa
            calar(&l);
            calar(&l); // de novo não pode estragar o que foi guardado
            for a in ["App.Um", "{guid}\\dois.exe", "App.Calado"] {
                assert_eq!(ler_num(&k(a), CHAVE), Some(0), "{a}");
            }
            assert_eq!(guardados(&l).len(), 2);
            devolver(&l);
            assert_eq!(ler_num(&k("App.Um"), CHAVE), None);
            assert_eq!(ler_num(&k("{guid}\\dois.exe"), CHAVE), Some(1));
            assert_eq!(ler_num(&k("App.Calado"), CHAVE), Some(0));
            assert!(guardados(&l).is_empty());
            unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, w(&base).as_ptr()) };
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn n(id: u32, app: &str) -> Nota {
        Nota { id, app: app.into(), aumid: app.into(), titulo: String::new(), texto: String::new(), quando: 0, icone: 0 }
    }

    #[test]
    fn limpas_nao_voltam() {
        let mut d = Dados { notas: vec![], novas: vec![], vistas: true, acesso: Acesso::Ok, tirar: vec![2], tiradas: vec![1, 9] };
        // o Windows ainda devolve a 1 (já pedida) e a 2 (dispensada agora); só a 3 aparece
        let v = sem_tiradas(&mut d, vec![n(1, "a"), n(2, "a"), n(3, "a")]);
        assert_eq!(v.iter().map(|n| n.id).collect::<Vec<_>>(), [3]);
        assert_eq!(d.tiradas, [1]); // a 9 o Windows já tirou: esquece
    }

    /// Só mexe nas notificações do app de teste (Orion.TesteAvisos): quanto o Windows demora para tirar uma.
    #[test]
    #[ignore]
    fn medir_tirar() {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        let o = UserNotificationListener::Current().unwrap();
        let minhas = || -> Vec<u32> {
            let v = o.GetNotificationsAsync(NotificationKinds::Toast).unwrap().get().unwrap();
            (&v).into_iter().filter(|n| n.AppInfo().and_then(|a| a.AppUserModelId()).map(|i| i == "Orion.TesteAvisos").unwrap_or(false))
                .map(|n| n.Id().unwrap()).collect()
        };
        let ids = minhas();
        println!("tenho {}", ids.len());
        let t = std::time::Instant::now();
        for i in &ids {
            println!("tirar: {:?}", o.RemoveNotification(*i).map_err(|e| e.code()));
        }
        for _ in 0..30 {
            println!("{} ms: sobram {}", t.elapsed().as_millis(), minhas().len());
            if minhas().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn agrupa_por_app() {
        let g = agrupar(&[n(3, "a"), n(2, "b"), n(1, "a")]);
        assert_eq!(g.iter().map(|(k, v)| (k.as_str(), v.len())).collect::<Vec<_>>(), [("a", 2), ("b", 1)]);
    }

    #[test]
    fn tempo_passado() {
        assert_eq!([10, 300, 7300, 200_000].map(|s| ha_quanto(0, s)), ["agora", "5 min", "2 h", "2 d"]);
        assert_eq!(ha_quanto(50, 0), "agora"); // relógio adiantado
    }
}
