//! Memória do PC: o que está parado em segundo plano devolve a memória que não está usando, e a pessoa pode fechar
//! os apps que ficaram abertos sem janela. A limpeza sozinha NUNCA fecha nada: só o clique no nome do app fecha.

use crate::w;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONULL};
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Terminou (a mensagem para mostrar está em `pegar_recado`).
pub const WM_MEMORIA: u32 = WM_APP + 51;
const MB: u64 = 1024 * 1024;

#[derive(Clone, Debug)]
struct Proc {
    pid: u32,
    pai: u32,
    caminho: String, // minúsculas
    mem: u64,       // na memória agora
    reservada: u64, // o que volta se fechar (não some quando a memória é recolhida)
}

/// App aberto sem nenhuma janela à vista.
#[derive(Clone, Debug)]
pub struct Parado {
    pub nome: String,
    pub caminho: String,
    pub mb: u64,
}

static RECADO: Mutex<Option<(String, String)>> = Mutex::new(None);
static OCUPADO: AtomicBool = AtomicBool::new(false);
static AUTO: AtomicBool = AtomicBool::new(false);
static AVISAR: AtomicBool = AtomicBool::new(false);
static LIMITE: AtomicU32 = AtomicU32::new(80);
static MINUTOS: AtomicU32 = AtomicU32::new(10);
static THREAD: AtomicBool = AtomicBool::new(false);

#[link(name = "kernel32")]
extern "system" {
    fn ProcessIdToSessionId(pid: u32, sessao: *mut u32) -> i32;
}

fn sessao(pid: u32) -> Option<u32> {
    let mut s = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut s) } != 0).then_some(s)
}

/// Do Windows, antivírus ou antitrapaça de jogo: nem mexe.
fn intocavel(caminho: &str) -> bool {
    let win = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase() + "\\";
    caminho.starts_with(&win) || ["\\windows defender", "riot vanguard", "easyanticheat", "battleye", "faceit"].iter().any(|n| caminho.contains(n))
}

/// Quem abre os programas para a pessoa: os filhos dele não são "parte" dele.
fn lancador(caminho: &str) -> bool {
    ["explorer.exe", "svchost.exe", "services.exe", "sihost.exe", "userinit.exe", "orion_barra.exe", "pythonw.exe"]
        .contains(&caminho.rsplit('\\').next().unwrap_or(""))
}

fn processos() -> Vec<Proc> {
    let mut v = vec![];
    unsafe {
        let minha = sessao(GetCurrentProcessId());
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if s == INVALID_HANDLE_VALUE {
            return v;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(s, &mut e);
        while ok != 0 {
            let pid = e.th32ProcessID;
            // serviços rodam em outra sessão: ficam de fora
            if pid > 4 && sessao(pid) == minha {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if h != 0 {
                    let mut b = [0u16; 1024];
                    let mut n = b.len() as u32;
                    let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
                    m.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                    if QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n) != 0 {
                        K32GetProcessMemoryInfo(h, &mut m, m.cb);
                        v.push(Proc { pid, pai: e.th32ParentProcessID, caminho: String::from_utf16_lossy(&b[..n as usize]).to_lowercase(), mem: m.WorkingSetSize as u64, reservada: m.PagefileUsage as u64 });
                    }
                    CloseHandle(h);
                }
            }
            ok = Process32NextW(s, &mut e);
        }
        CloseHandle(s);
    }
    v
}

/// Processos com janela à vista. `todas`: conta também as minimizadas e as de outra área de trabalho.
fn com_janela(todas: bool) -> HashSet<u32> {
    struct Busca(HashSet<u32>, bool);
    unsafe extern "system" fn guardar(h: HWND, lp: LPARAM) -> BOOL {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        (*(lp as *mut Busca)).0.insert(pid);
        1
    }
    unsafe extern "system" fn cada(h: HWND, lp: LPARAM) -> BOOL {
        let todas = (*(lp as *mut Busca)).1;
        if IsWindowVisible(h) == 0 {
            return 1;
        }
        // sem título ou de ferramenta: só conta se dá para ver (barras, sobreposições e papel de parede animado, que mora no WorkerW)
        if GetWindowTextLengthW(h) == 0 || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            let mut oculta = 0u32;
            DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut oculta as *mut _ as _, 4);
            let na_tela = MonitorFromWindow(h, MONITOR_DEFAULTTONULL) != 0;
            if oculta != 0 || !na_tela || r.right - r.left < 40 || r.bottom - r.top < 16 {
                return 1;
            }
        }
        let mut oculta = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut oculta as *mut _ as _, 4);
        if !todas && (oculta != 0 || IsIconic(h) != 0) {
            return 1;
        }
        guardar(h, lp);
        EnumChildWindows(h, Some(guardar), lp); // app da Store: a janela é do Windows e o app fica dentro
        1
    }
    let mut b = Busca(HashSet::new(), todas);
    unsafe { EnumWindows(Some(cada), &mut b as *mut _ as LPARAM) };
    b.0
}

/// Processos tocando som agora.
fn com_som() -> HashSet<u32> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::*;
    let mut v = HashSet::new();
    let _: windows::core::Result<()> = (|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let saidas = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..saidas.GetCount()? {
            let m: IAudioSessionManager2 = saidas.Item(i)?.Activate(CLSCTX_ALL, None)?;
            let lista = m.GetSessionEnumerator()?;
            for k in 0..lista.GetCount()? {
                let c = lista.GetSession(k)?;
                if c.GetState()? == AudioSessionStateActive {
                    if let Ok(c) = c.cast::<IAudioSessionControl2>() {
                        v.insert(c.GetProcessId().unwrap_or(0));
                    }
                }
            }
        }
        Ok(())
    })();
    v
}

/// Aumenta a lista com tudo que é parte dos mesmos apps: outros processos do mesmo programa, filhos e pais.
fn familia(ps: &[Proc], usados: &HashSet<u32>) -> HashSet<u32> {
    let por: HashMap<u32, &Proc> = ps.iter().map(|p| (p.pid, p)).collect();
    let comum = |pid: &u32| por.get(pid).map(|p| !lancador(&p.caminho)).unwrap_or(false);
    let mut v: HashSet<u32> = usados.iter().copied().filter(comum).collect();
    loop {
        let caminhos: HashSet<&str> = v.iter().filter_map(|p| por.get(p)).map(|p| p.caminho.as_str()).collect();
        let antes = v.len();
        let mut mais = vec![];
        for p in ps.iter().filter(|p| !lancador(&p.caminho)) {
            if v.contains(&p.pid) {
                if comum(&p.pai) {
                    mais.push(p.pai);
                }
            } else if v.contains(&p.pai) || caminhos.contains(p.caminho.as_str()) {
                mais.push(p.pid);
            }
        }
        v.extend(mais);
        if v.len() == antes {
            return v;
        }
    }
}

/// Os processos do Mintaka: as barras, o lançador e quem abriu esta barra (na barra de cima o pai é o dock, e o pai dele é o Mintaka).
fn meus(ps: &[Proc]) -> HashSet<u32> {
    let mut v: HashSet<u32> = ps.iter().filter(|p| ["orion_barra.exe", "orion_barra_novo.exe", "orion.exe"].contains(&p.caminho.rsplit('\\').next().unwrap_or(""))).map(|p| p.pid).collect();
    v.insert(crate::PAI.load(Ordering::SeqCst) as u32);
    for p in ps.iter().filter(|p| p.caminho.ends_with("\\orion_barra.exe")) {
        v.insert(p.pai);
    }
    v
}

static NOMES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// "Riot Client" em vez de "riotclientservices.exe". Ler isso do disco pode demorar, então o menu só usa os nomes
/// já conhecidos; os que faltam são buscados em segundo plano para a próxima vez.
fn nomes(caminhos: Vec<String>) -> Vec<String> {
    let mut guarda = NOMES.lock().unwrap_or_else(|e| e.into_inner());
    let sabidos = guarda.get_or_insert_with(HashMap::new);
    let v = caminhos.iter().map(|c| sabidos.get(c).cloned().unwrap_or_else(|| crate::nome_do_exe(c))).collect();
    let faltam: Vec<String> = caminhos.into_iter().filter(|c| !sabidos.contains_key(c)).collect();
    drop(guarda);
    if !faltam.is_empty() {
        std::thread::spawn(move || {
            for c in faltam {
                let n = crate::descricao_do_exe(&c).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| crate::nome_do_exe(&c));
                NOMES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(c, n);
            }
        });
    }
    v
}

/// Ao abrir a barra: deixa os nomes prontos para o primeiro clique direito.
pub fn preparar() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(15));
        let _ = std::panic::catch_unwind(parados);
    });
}

/// (bytes livres, uso em %)
fn livre() -> (u64, u32) {
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    unsafe { GlobalMemoryStatusEx(&mut m) };
    (m.ullAvailPhys, m.dwMemoryLoad)
}

/// Apps sem janela que gastam pelo menos 60 MB, do maior para o menor.
pub fn parados() -> Vec<Parado> {
    let ps = processos();
    let (usados, meus) = (familia(&ps, &com_janela(true)), meus(&ps));
    let mut mem: HashMap<&str, u64> = HashMap::new();
    for p in ps.iter().filter(|p| !usados.contains(&p.pid) && !intocavel(&p.caminho) && !meus.contains(&p.pid)) {
        *mem.entry(&p.caminho).or_default() += p.reservada;
    }
    let mut v: Vec<(&str, u64)> = mem.into_iter().filter(|(_, m)| *m >= 60 * MB).collect();
    v.sort_by_key(|(_, m)| std::cmp::Reverse(*m));
    v.truncate(8);
    let nomes = nomes(v.iter().map(|(c, _)| c.to_string()).collect());
    v.into_iter().zip(nomes).map(|((c, m), nome)| Parado { nome, caminho: c.into(), mb: m / MB }).collect()
}

/// Pede ao Windows para recolher a memória parada do que não está em uso. Nada é fechado; devolve quanto ficou livre a mais.
fn recolher() -> u64 {
    let antes = livre().0;
    let ps = processos();
    let mut usados = com_janela(false);
    usados.extend(com_som());
    let (usados, meus) = (familia(&ps, &usados), meus(&ps));
    for p in ps.iter().filter(|p| p.mem > 20 * MB && !usados.contains(&p.pid) && !intocavel(&p.caminho) && !meus.contains(&p.pid)) {
        unsafe {
            let h = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, 0, p.pid);
            if h != 0 {
                K32EmptyWorkingSet(h);
                CloseHandle(h);
            }
        }
    }
    std::thread::sleep(Duration::from_millis(600));
    livre().0.saturating_sub(antes)
}

fn tamanho(b: u64) -> String {
    let mb = b / MB;
    if mb >= 1024 { format!("{:.1} GB", mb as f64 / 1024.0).replace('.', ",") } else { format!("{mb} MB") }
}

fn recado(barra: HWND, titulo: String, texto: String) {
    *RECADO.lock().unwrap_or_else(|e| e.into_inner()) = Some((titulo, texto));
    unsafe { PostMessageW(barra, WM_MEMORIA, 0, 0) };
}

pub fn pegar_recado() -> Option<(String, String)> {
    RECADO.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Roda numa thread de fundo, uma de cada vez.
fn em_fundo(f: impl FnOnce() + Send + 'static) {
    if OCUPADO.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        OCUPADO.store(false, Ordering::SeqCst);
    });
}

/// "Limpar agora" do menu.
pub fn limpar(barra: HWND) {
    em_fundo(move || {
        let ganho = recolher();
        let uso = livre().1;
        if ganho >= 10 * MB {
            recado(barra, format!("{} de memória liberados", tamanho(ganho)), format!("A memória está em {uso}%. Nenhum app foi fechado."));
        } else {
            recado(barra, "A memória já estava limpa".into(), format!("Ela está em {uso}%. Para liberar mais, feche apps que não está usando."));
        }
    });
}

/// Fecha um app da lista de parados: pede para ele sair e, se continuar aberto, encerra.
pub fn fechar(barra: HWND, app: Parado) {
    em_fundo(move || {
        // confere de novo: se ganhou janela enquanto o menu estava aberto, não fecha
        let ps = processos();
        let (usados, meus) = (familia(&ps, &com_janela(true)), meus(&ps));
        let pids: HashSet<u32> = ps.iter().filter(|p| p.caminho == app.caminho && !usados.contains(&p.pid) && !intocavel(&p.caminho) && !meus.contains(&p.pid)).map(|p| p.pid).collect();
        if pids.is_empty() {
            return recado(barra, format!("{} não foi fechado", app.nome), "Ele já fechou ou está em uso agora.".into());
        }
        unsafe extern "system" fn pedir(h: HWND, lp: LPARAM) -> BOOL {
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            if (*(lp as *const HashSet<u32>)).contains(&pid) {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            1
        }
        let mut falhou = false;
        unsafe {
            let hs: Vec<HANDLE> = pids.iter().map(|p| OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, *p)).collect();
            EnumWindows(Some(pedir), &pids as *const _ as LPARAM);
            let ate = Instant::now() + Duration::from_millis(2500);
            for h in hs {
                if h == 0 {
                    falhou = true;
                    continue;
                }
                let falta = ate.saturating_duration_since(Instant::now()).as_millis() as u32;
                if WaitForSingleObject(h, falta) != WAIT_OBJECT_0 {
                    TerminateProcess(h, 1);
                    falhou |= WaitForSingleObject(h, 1000) != WAIT_OBJECT_0;
                }
                CloseHandle(h);
            }
        }
        if falhou {
            recado(barra, format!("{} não deixou fechar", app.nome), "Tente pelo Gerenciador de Tarefas.".into());
        } else {
            recado(barra, format!("{} foi fechado", app.nome), format!("Ele usava {}.", tamanho(app.mb * MB)));
        }
    });
}

/// O limite em %, sem deixar passar valor absurdo escrito à mão no barra.json.
pub fn limite(c: &crate::config::Config) -> u32 {
    c.memoria_limite.clamp(50, 95) as u32
}

fn hora_de_limpar(uso: u32, limite: u32, passou: Option<Duration>, minutos: u32) -> bool {
    uso >= limite && passou.map(|t| t.as_secs() >= minutos as u64 * 60).unwrap_or(true)
}

/// Limpeza automática (só a barra principal): confere a cada 30 s e nunca age em tela cheia.
/// Chamada de novo sempre que as opções mudam.
pub fn automatica(barra: HWND, c: &crate::config::Config) {
    let sim = c.memoria_auto && !crate::topo() && !crate::extra();
    LIMITE.store(limite(c), Ordering::SeqCst);
    MINUTOS.store(c.memoria_intervalo.clamp(1, 240) as u32, Ordering::SeqCst);
    AVISAR.store(c.memoria_avisar, Ordering::SeqCst);
    AUTO.store(sim, Ordering::SeqCst);
    if sim && !THREAD.swap(true, Ordering::SeqCst) {
        std::thread::spawn(move || {
            let _ = std::panic::catch_unwind(|| {
                let mut ultima: Option<Instant> = None;
                while AUTO.load(Ordering::SeqCst) {
                    if hora_de_limpar(livre().1, LIMITE.load(Ordering::SeqCst), ultima.map(|t| t.elapsed()), MINUTOS.load(Ordering::SeqCst))
                        && !crate::tela_cheia::tela_cheia_na_frente(barra) && !OCUPADO.swap(true, Ordering::SeqCst) {
                        let ganho = recolher();
                        OCUPADO.store(false, Ordering::SeqCst);
                        ultima = Some(Instant::now());
                        if AVISAR.load(Ordering::SeqCst) && ganho >= 10 * MB {
                            recado(barra, format!("{} de memória liberados", tamanho(ganho)), format!("Limpeza automática. A memória está em {}%.", livre().1));
                        }
                    }
                    std::thread::sleep(Duration::from_secs(30));
                }
            });
            THREAD.store(false, Ordering::SeqCst);
        });
    }
}

/// O som de notificação do Windows (o que a pessoa escolheu no Painel de Controle).
pub fn som_de_aviso() {
    use windows::Win32::Media::Audio::*;
    let nome = w("Notification.Default");
    unsafe {
        let _ = PlaySoundW(windows::core::PCWSTR(nome.as_ptr()), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(pid: u32, pai: u32, c: &str) -> Proc {
        Proc { pid, pai, caminho: c.into(), mem: 100 * MB, reservada: 100 * MB }
    }

    #[test]
    fn familia_do_app_em_uso() {
        let ps = [p(1, 0, "c:\\windows\\explorer.exe"), p(2, 1, "c:\\chrome.exe"), p(3, 2, "c:\\chrome.exe"), p(4, 3, "c:\\ajudante.exe"),
                  p(5, 1, "c:\\parado.exe"), p(6, 5, "c:\\filho_parado.exe"), p(7, 1, "c:\\riot.exe"), p(8, 7, "c:\\jogo.exe"), p(9, 0, "c:\\chrome.exe")];
        let mut v: Vec<u32> = familia(&ps, &HashSet::from([1, 3, 8])).into_iter().collect();
        v.sort();
        assert_eq!(v, [2, 3, 4, 7, 8, 9]); // o explorer não puxa os outros; o parado e o filho dele sobram
    }

    #[test]
    fn quando_limpar_sozinho() {
        let m = |n: u64| Some(Duration::from_secs(n * 60));
        assert!(hora_de_limpar(80, 80, None, 10) && !hora_de_limpar(79, 80, None, 10));
        assert!(!hora_de_limpar(99, 80, m(9), 10) && hora_de_limpar(80, 80, m(10), 10));
        let c = |v| crate::config::Config { memoria_limite: v, ..Default::default() };
        assert_eq!([limite(&c(0)), limite(&c(70)), limite(&c(500))], [50, 70, 95]);
    }

    #[test]
    fn nao_toca_no_windows() {
        assert!(intocavel("c:\\windows\\system32\\notepad.exe"));
        assert!(intocavel("c:\\program files\\riot vanguard\\vgtray.exe"));
        assert!(!intocavel("c:\\program files\\app\\app.exe"));
    }

    /// Só lê: mostra o que a lista traria neste PC e quanto demora.
    #[test]
    #[ignore]
    fn lista_deste_pc() {
        let t = Instant::now();
        let ps = processos();
        println!("processos {} ms ({})", t.elapsed().as_millis(), ps.len());
        com_janela(true);
        println!("janelas {} ms", t.elapsed().as_millis());
        let t = Instant::now();
        parados();
        println!("lista em {} ms", t.elapsed().as_millis());
        std::thread::sleep(Duration::from_secs(2));
        let t = Instant::now();
        let v = parados();
        println!("de novo em {} ms", t.elapsed().as_millis());
        for a in v {
            println!("{} MB  {}  {}", a.mb, a.nome, a.caminho.rsplit('\\').next().unwrap());
        }
        println!("com som {}; uso {}%", com_som().len(), livre().1);
    }

    /// A automática inteira, com limite baixo: limpa uma vez, avisa e respeita o intervalo.
    #[test]
    #[ignore]
    fn automatica_neste_pc() {
        let c = crate::config::Config { memoria_auto: true, memoria_limite: 50, memoria_avisar: true, ..Default::default() };
        println!("uso {}%", livre().1);
        automatica(0, &c);
        std::thread::sleep(Duration::from_secs(5));
        println!("primeira: {:?}", pegar_recado());
        std::thread::sleep(Duration::from_secs(32));
        println!("dentro do intervalo: {:?}", pegar_recado());
    }

    /// Recolhe de verdade (não fecha nada).
    #[test]
    #[ignore]
    fn recolhe_neste_pc() {
        let t = Instant::now();
        let antes = livre().1;
        println!("liberou {} em {} ms; {antes}% -> {}%", tamanho(recolher()), t.elapsed().as_millis(), livre().1);
    }

    /// Fecha só a cópia do ping que o próprio teste abriu (sem janela).
    #[test]
    #[ignore]
    fn fecha_um_parado() {
        use std::os::windows::process::CommandExt;
        let exe = std::env::temp_dir().join("mintaka_teste_parado.exe");
        std::fs::copy("C:\\Windows\\System32\\PING.EXE", &exe).unwrap();
        // pelo "start" o programa fica solto (quem abriu já saiu), como um app deixado aberto
        std::process::Command::new("cmd").creation_flags(0x0800_0000).args(["/c", "start", "/b", ""]).arg(&exe).args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null()).status().unwrap();
        let meu = || processos().into_iter().find(|p| p.caminho.ends_with("mintaka_teste_parado.exe"));
        let caminho = meu().unwrap().caminho;
        fechar(0, Parado { nome: "Teste".into(), caminho, mb: 1 });
        std::thread::sleep(Duration::from_secs(5));
        let saiu = meu().is_none();
        println!("{:?}", pegar_recado());
        let _ = std::fs::remove_file(&exe);
        assert!(saiu);
    }
}
