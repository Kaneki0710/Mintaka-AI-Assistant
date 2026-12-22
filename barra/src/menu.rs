//! Menu Iniciar do Orion: abre na hora (com animação), pesquisa enquanto você digita, fixados,
//! todos os apps do Windows (inclusive os da Microsoft Store) com os ícones de verdade, energia,
//! e dá para arrastar um app para a barra de tarefas para fixar.
use crate::busca::{self, normalizar, pontuar, Consulta};
use crate::shell::Bruto;
use crate::tela::{self, Tela};
use crate::{abrir, misturar, w};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Instant, SystemTime};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone)]
pub struct AppItem {
    pub nome: String,
    pub caminho: String,
    chave: String, // nome normalizado (busca.rs)
    extra: String, // outros nomes que a pesquisa também aceita
    dica: String,  // "" = app; senão de onde vem (ex.: Configurações do Windows)
}

static APPS: Mutex<Vec<AppItem>> = Mutex::new(Vec::new());
// ícones já prontos (carregados em segundo plano quando a barra abre): o Iniciar abre na hora
static ICONES_PRONTOS: Mutex<Option<HashMap<String, isize>>> = Mutex::new(None);

fn icone_pronto(caminho: &str) -> Option<isize> {
    ICONES_PRONTOS.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(caminho).copied()))
}

fn guardar_icone(caminho: &str, h: isize) {
    if let Ok(mut g) = ICONES_PRONTOS.lock() {
        g.get_or_insert_with(HashMap::new).insert(caminho.to_string(), h);
    }
}

fn item(nome: &str, caminho: &str) -> AppItem {
    AppItem { nome: nome.to_string(), caminho: caminho.to_string(), chave: normalizar(nome), extra: String::new(), dica: String::new() }
}

/// O programa de um alvo "programa|argumentos".
fn programa(alvo: &str) -> &str {
    alvo.split('|').next().unwrap_or("")
}

/// Desinstaladores, ajuda, manuais e sites não são apps.
fn ruim(chave: &str, alvo: &str) -> bool {
    let prog = programa(alvo);
    if prog.starts_with("http") || prog.starts_with("file:") {
        return true;
    }
    let arq = prog.rsplit(['\\', '/']).next().unwrap_or("");
    let ext = arq.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if prog.contains(":\\") && ext.is_empty() {
        return true; // pasta
    }
    if ["chm", "htm", "html", "pdf", "txt", "rtf", "url", "ini", "cfg", "md", "hlp"].contains(&ext) || arq.starts_with("unins") {
        return true;
    }
    let primeira = chave.split(' ').next().unwrap_or("");
    ["uninstall", "uninstaller", "desinstalar", "desinstalador", "卸载"].contains(&primeira)
        || chave.split(' ').any(|p| ["help", "ajuda", "readme", "website", "documentation", "documentacao", "license", "licenca", "faq", "faqs", "manual", "manuals"].contains(&p))
        || ["leia me", "release notes", "web site", "module docs"].iter().any(|t| chave.contains(t))
}

/// Junta as listas sem repetir o mesmo programa (mesmo nome, ou mesmo .exe com os mesmos argumentos).
/// Os nomes dos repetidos continuam valendo na pesquisa ("Notepad" acha o Bloco de Notas).
fn juntar(listas: impl IntoIterator<Item = Bruto>) -> Vec<AppItem> {
    let mut v: Vec<AppItem> = vec![];
    let mut por_nome: HashMap<String, usize> = HashMap::new();
    let mut por_alvo: HashMap<String, usize> = HashMap::new();
    for b in listas {
        let chave = normalizar(&b.nome);
        if chave.is_empty() || ruim(&chave, &b.alvo) {
            continue;
        }
        let junto = chave.replace(' ', "");
        let i = por_nome.get(&junto).or_else(|| por_alvo.get(&b.alvo)).copied().unwrap_or_else(|| {
            let mut a = item(&b.nome, &b.caminho);
            // o nome do programa também serve: "taskmgr", "mspaint"
            if let Some(exe) = programa(&b.alvo).rsplit('\\').next().and_then(|e| e.strip_suffix(".exe")) {
                a.extra = normalizar(exe);
            }
            v.push(a);
            v.len() - 1
        });
        // o arquivo do atalho pode ter outro nome (em inglês)
        let arq = if b.caminho.contains(":\\") { Path::new(&b.caminho).file_stem().and_then(|s| s.to_str()).map(normalizar).unwrap_or_default() } else { String::new() };
        for n in [&chave, &arq] {
            if !n.is_empty() && *n != v[i].chave && !v[i].extra.contains(n.as_str()) {
                v[i].extra = format!("{} {n}", v[i].extra).trim().to_string();
            }
        }
        por_nome.entry(junto).or_insert(i);
        if !b.alvo.is_empty() {
            por_alvo.entry(b.alvo).or_insert(i);
        }
    }
    v.sort_by(|a, b| a.chave.cmp(&b.chave));
    v
}

/// Atalho que vale como app: programa que ainda existe ou endereço de jogo (steam://...). Atalho de documento ou pasta, não.
fn atalho_de_programa(b: &Bruto) -> bool {
    let prog = programa(&b.alvo);
    prog.as_bytes().get(1) != Some(&b':')
        || ([".exe", ".bat", ".cmd", ".msc", ".com", ".appref-ms", ".cpl"].iter().any(|e| prog.ends_with(e)) && Path::new(prog).exists())
}

/// Lê os atalhos, guardando o resultado: nas próximas vezes só lê de novo os que mudaram.
fn ler_atalhos(lista: &[PathBuf]) -> Vec<Bruto> {
    type Lidos = HashMap<PathBuf, (Option<SystemTime>, Option<Bruto>)>;
    static LIDOS: Mutex<Option<Lidos>> = Mutex::new(None);
    let mut antes = LIDOS.lock().ok().and_then(|mut g| g.take()).unwrap_or_default();
    let mut agora = Lidos::new();
    let mut v = vec![];
    for p in lista {
        let quando = std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let b = match antes.remove(p) {
            Some((q, b)) if q == quando => b,
            _ => crate::shell::atalho(p),
        };
        v.extend(b.clone());
        agora.insert(p.clone(), (quando, b));
    }
    if let Ok(mut g) = LIDOS.lock() {
        *g = Some(agora);
    }
    v
}

/// Os apps do Windows + atalhos das pastas do Iniciar, da área de trabalho (com as subpastas: jogos, por exemplo) e `mais`.
fn ler_apps(mais: &[PathBuf]) -> Vec<AppItem> {
    let pastas: Vec<PathBuf> = ["shell:Programs", "shell:Common Programs", "shell:Desktop", "shell:Common Desktop"].iter()
        .filter_map(|p| crate::shell::caminho_real(p)).collect();
    let mut atalhos = busca::Indice::novo(&pastas, 3).atalhos;
    atalhos.extend_from_slice(mais);
    juntar(crate::shell::todos_os_apps().into_iter()
        .chain(ler_atalhos(&atalhos).into_iter().filter(atalho_de_programa)))
}

/// Lê os apps e as pastas de novo em segundo plano (quando a barra abre e, no máximo a cada 20 s, quando o menu abre):
/// app instalado e arquivo baixado agora aparecem sem reiniciar. O menu aberto é avisado quando termina.
pub fn atualizar_lista(op: busca::Opcoes) {
    // ícone que falhou da outra vez (programa sendo atualizado): tenta de novo
    if let Ok(mut g) = ICONES_PRONTOS.lock() {
        if let Some(m) = g.as_mut() {
            m.retain(|_, h| *h != 0);
        }
    }
    static OCUPADO: AtomicBool = AtomicBool::new(false);
    static FEITO: Mutex<Option<(Instant, busca::Opcoes)>> = Mutex::new(None);
    let recente = FEITO.lock().map(|g| g.as_ref().is_some_and(|(t, o)| *o == op && t.elapsed().as_secs() < 20)).unwrap_or(true);
    if recente || OCUPADO.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
        crate::sistema::iniciar_com();
        let guardar = |v: Vec<AppItem>| {
            if let Ok(mut g) = APPS.lock() {
                *g = v;
            }
            let h = busca::JANELA.load(Ordering::SeqCst);
            if h != 0 {
                unsafe { PostMessageW(h, WM_LISTA, 0, 0) };
            }
        };
        if APPS.lock().map(|g| g.is_empty()).unwrap_or(false) {
            guardar(ler_apps(&[])); // primeira vez: os apps já aparecem enquanto as pastas são lidas
        }
        let mais = busca::indexar(&op);
        let apps = ler_apps(&mais);
        guardar(apps.clone());
        if let Ok(mut g) = FEITO.lock() {
            *g = Some((Instant::now(), op));
        }
        OCUPADO.store(false, Ordering::SeqCst);
        // já deixa os ícones prontos (os mais usados primeiro)
        let comuns = ["microsoft edge", "google chrome", "explorador", "configuracoes", "visual studio code", "discord", "whatsapp",
                      "spotify", "steam", "obs studio", "calculadora", "bloco de notas", "microsoft store"];
        let (antes, depois): (Vec<&AppItem>, Vec<&AppItem>) = apps.iter().partition(|a| comuns.iter().any(|c| a.chave.starts_with(c)));
        for a in antes.into_iter().chain(depois) {
            let (chave, de) = chave_icone(&a.caminho);
            if icone_pronto(&chave).is_none() {
                carregar_icone(&chave, &de);
            }
        }
    });
}

fn carregar_icone(chave: &str, caminho: &str) {
    guardar_icone(chave, icone_de(caminho, 48));
}

/// (nome do ícone guardado, de onde ler). Arquivos do mesmo tipo dividem um ícone; programa e atalho têm o próprio.
fn chave_icone(caminho: &str) -> (String, String) {
    if !caminho.contains(":\\") {
        return (caminho.into(), caminho.into());
    }
    if caminho.ends_with('\\') {
        return ("tipo:pasta".into(), std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()));
    }
    let ext = Path::new(caminho).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let proprio = ["exe", "lnk", "url", "ico", "appref-ms", "msc"].contains(&ext.as_str());
    (if proprio { caminho.into() } else { format!("tipo:.{ext}") }, caminho.into())
}

/// Configurações do Windows e do Orion que a pesquisa do Iniciar encontra (nome, endereço, palavras extras).
const CONFIGS_WINDOWS: &[(&str, &str, &str)] = &[
    ("Configurações do Windows", "ms-settings:", "ajustes opcoes"),
    ("Wi-Fi", "ms-settings:network-wifi", "internet rede wireless"),
    ("Rede e Internet", "ms-settings:network-status", "conexao ethernet cabo"),
    ("VPN", "ms-settings:network-vpn", "rede"),
    ("Bluetooth e dispositivos", "ms-settings:bluetooth", "fone controle parear"),
    ("Tela", "ms-settings:display", "monitor resolucao escala brilho video"),
    ("Luz noturna", "ms-settings:nightlight", "tela amarela noite"),
    ("Som", "ms-settings:sound", "audio volume microfone alto-falante"),
    ("Notificações", "ms-settings:notifications", "avisos nao perturbe"),
    ("Energia e bateria", "ms-settings:powersleep", "suspender economia desligar tela"),
    ("Armazenamento", "ms-settings:storagesense", "disco espaco limpeza"),
    ("Papel de parede", "ms-settings:personalization-background", "fundo personalizacao"),
    ("Cores e modo escuro", "ms-settings:colors", "tema escuro claro destaque"),
    ("Temas do Windows", "ms-settings:themes", "personalizacao"),
    ("Barra de tarefas do Windows", "ms-settings:taskbar", "taskbar"),
    ("Aplicativos instalados", "ms-settings:appsfeatures", "desinstalar programas apps"),
    ("Aplicativos padrão", "ms-settings:defaultapps", "navegador padrao abrir com"),
    ("Aplicativos de inicialização", "ms-settings:startupapps", "iniciar com o windows"),
    ("Sua conta", "ms-settings:yourinfo", "usuario conta perfil"),
    ("Data e hora", "ms-settings:dateandtime", "relogio fuso horario"),
    ("Idioma e região", "ms-settings:regionlanguage", "lingua teclado"),
    ("Mouse", "ms-settings:mousetouchpad", "cursor ponteiro touchpad"),
    ("Digitação e teclado", "ms-settings:typing", "teclado corretor"),
    ("Privacidade", "ms-settings:privacy", "permissoes camera microfone localizacao"),
    ("Windows Update", "ms-settings:windowsupdate", "atualizacao atualizar"),
    ("Segurança do Windows", "windowsdefender:", "antivirus defender firewall"),
    ("Impressoras", "ms-settings:printers", "scanner impressora"),
    ("Modo de jogo", "ms-settings:gaming-gamemode", "jogos game"),
    ("Área de transferência", "ms-settings:clipboard", "copiar colar historico"),
    ("Sobre o PC", "ms-settings:about", "sistema especificacoes nome do computador"),
    ("Painel de controle", "control", "classico"),
    ("Gerenciador de tarefas", "taskmgr", "processos travou fechar"),
];

const CONFIGS_ORION: &[(&str, &str, &str)] = &[
    ("Mintaka: configurações", "orion:config:geral", "orion assistente jarvis"),
    ("Mintaka: voz", "orion:config:voz", "orion falar voz assistente"),
    ("Mintaka: escuta e microfone", "orion:config:escuta", "orion ouvir microfone"),
    ("Mintaka: aparência", "orion:config:aparencia", "orion bolinha legenda tema"),
    ("Mintaka: integrações", "orion:config:integracoes", "orion spotify apps"),
    ("Mintaka: pastas", "orion:config:pastas", "orion arquivos"),
    ("Mintaka: barra de tarefas e menu Iniciar", "orion:config:barra", "orion taskbar dock iniciar menu estilo"),
    ("Mintaka: plugins e temas", "orion:config:plugins", "orion loja temas"),
    ("Mintaka: chaves de API", "orion:config:chaves", "orion groq gemini"),
];

const ENERGIA: &[(&str, &str, &str)] = &[
    ("Bloquear", "orion:energia:1", "\u{E72E}"),
    ("Suspender", "orion:energia:2", "\u{E708}"),
    ("Reiniciar", "orion:energia:3", "\u{E777}"),
    ("Desligar", "orion:energia:4", "\u{E7E8}"),
];

fn itens_config(lista: &[(&str, &str, &str)], dica: &str) -> Vec<AppItem> {
    lista.iter().map(|(n, c, p)| AppItem { nome: n.to_string(), caminho: c.to_string(),
                                           chave: normalizar(n), extra: normalizar(p), dica: dica.into() }).collect()
}

/// Símbolo (fonte de ícones) para o que não é um app de verdade.
fn glifo_de(caminho: &str) -> Option<&'static str> {
    if let Some(e) = ENERGIA.iter().find(|e| e.1 == caminho) {
        return Some(e.2);
    }
    if caminho.starts_with("orion:config") || caminho.starts_with("ms-settings") {
        Some("\u{E713}")
    } else if caminho.starts_with("windowsdefender") {
        Some("\u{E83D}")
    } else if caminho.starts_with("shell:Personal") {
        Some("\u{E8A5}")
    } else if caminho.starts_with("shell:My Pictures") {
        Some("\u{EB9F}")
    } else if caminho.starts_with("shell:Downloads") {
        Some("\u{E896}")
    } else {
        None
    }
}

/// Buscadores da opção "Pesquisar na web" (nome, endereço antes do texto).
fn buscador(id: &str) -> (&'static str, &'static str) {
    match id {
        "bing" => ("Bing", "https://www.bing.com/search?q="),
        "duckduckgo" => ("DuckDuckGo", "https://duckduckgo.com/?q="),
        "brave" => ("Brave", "https://search.brave.com/search?q="),
        "ecosia" => ("Ecosia", "https://www.ecosia.org/search?q="),
        "youtube" => ("YouTube", "https://www.youtube.com/results?search_query="),
        _ => ("Google", "https://www.google.com/search?q="),
    }
}

#[derive(Clone)]
pub struct Opcoes {
    pub fundo: u32,
    pub destaque: u32,
    pub texto: u32,
    pub largura: i32,
    pub altura: i32,
    pub colunas: i32,
    pub centro: bool,
    pub fixados: Vec<String>,
    pub mostrar_todos: bool,
    pub cantos_menu: i32,
    pub opacidade: u8,
    pub pesquisa_web: bool,
    /// "win11", "win10", "pesquisa" (só a barra, estilo Spotlight), "gnome" (grade em tela cheia) ou "kde" (categorias)
    pub formato: String,
    pub buscador: String,
    pub pesquisa_config: bool,
    pub mostrar_recentes: bool,
    pub recentes: Vec<String>,
    pub busca: busca::Opcoes,
}

#[derive(Clone, Copy, PartialEq)]
enum Alvo {
    Fixado(usize),
    Recente(usize),
    Lista(usize),
    Categoria(usize),
    Trilho(usize),
    Web,
    Energia,
    Usuario,
}

/// Categorias do formato KDE (nome, símbolo).
const CATEGORIAS: &[(&str, &str)] = &[("Favoritos", "\u{E734}"), ("Todos os apps", "\u{E71D}"), ("Recentes", "\u{E81C}"),
                                      ("Configurações", "\u{E713}"), ("Energia", "\u{E7E8}")];

/// Botões da coluna da esquerda do formato Windows 10 (nome, endereço, símbolo). O último é a energia.
const TRILHO: &[(&str, &str, &str)] = &[("Documentos", "shell:Personal", "\u{E8A5}"), ("Imagens", "shell:My Pictures", "\u{EB9F}"),
                                        ("Configurações", "ms-settings:", "\u{E713}"), ("Energia", "", "\u{E7E8}")];

struct Menu {
    hwnd: HWND,
    esc: f32,
    op: Opcoes,
    apps: Vec<AppItem>,
    configs: Vec<AppItem>,
    fixados: Vec<AppItem>,
    recentes: Vec<AppItem>,
    /// o que a lista mostra agora (todos os apps, resultados da pesquisa ou a categoria escolhida)
    vis: Vec<AppItem>,
    /// arquivos e pastas da última procura, com a pontuação (chegam da thread de fundo) e o que foi procurado
    arqs: Vec<(i32, AppItem)>,
    arqs_de: String,
    busca: String,
    cursor: usize,           // posição do cursor na pesquisa (em letras)
    ancora: Option<usize>,   // começo da seleção (Shift + setas, Ctrl+A)
    categoria: usize,
    sel: usize,
    rolagem: f32,
    rolagem_alvo: f32,
    max_rol: f32,
    lista_lh: i32,
    lista_alt: i32,
    reserva_baixo: i32,      // GNOME: espaço da barra/dock embaixo (ela fica por cima do menu)
    reserva_cima: i32,       // GNOME: espaço da barra de cima
    hover: Option<Alvo>,
    anim: Vec<(Alvo, f32)>,
    areas: Vec<(Alvo, RECT)>,
    icones: HashMap<String, isize>,
    fonte: HFONT,
    fonte_peq: HFONT,
    fonte_tit: HFONT,
    fonte_busca: HFONT,
    glifos: HFONT,
    usuario: String,
    abriu: Instant,
    fechando: Option<Instant>,
    pos: (i32, i32),
    tam: (i32, i32),
    em_cima: bool,
    cursor_t: Instant,
    arrasto: Option<(Alvo, i32, i32, HWND)>,
    base: Vec<u32>,
    base_alt: i32,
    tela: Option<Tela>,
    vidro: crate::desenho::Vidro,
    lista_tela: Option<Tela>,
    ultimo_quadro: Instant,
    animando: bool,
}

thread_local! {
    static MENU: RefCell<Option<Menu>> = const { RefCell::new(None) };
    static FECHOU: RefCell<Option<Instant>> = const { RefCell::new(None) };
}

const SOMBRA: i32 = 18;
const T_ANIM: usize = 1;
const WM_LISTA: u32 = WM_APP + 40; // a lista de apps ou o índice de arquivos mudou
const WM_ACHOU: u32 = WM_APP + 41; // os arquivos da pesquisa chegaram
const WM_ICONE: u32 = WM_APP + 42; // um ícone ficou pronto

fn com<R>(f: impl FnOnce(&mut Menu) -> R) -> Option<R> {
    MENU.with(|m| m.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

pub fn aberto() -> bool {
    MENU.with(|m| m.borrow().is_some())
}

/// Escreve na pesquisa do Iniciar já aberto (vem da visão de tarefas).
pub(crate) fn pesquisar(q: &str) {
    com(|m| {
        m.busca = q.to_string();
        m.cursor = q.chars().count();
        m.mudou_busca();
        m.desenhar();
    });
}

pub fn fechar() {
    let h = com(|m| m.hwnd);
    if let Some(h) = h {
        fechar_animado(h);
    }
}

fn fechar_animado(hwnd: HWND) {
    let ja = com(|m| {
        let j = m.fechando.is_some();
        if !j {
            m.fechando = Some(Instant::now());
        }
        j
    }).unwrap_or(true);
    if !ja {
        animar(hwnd);
    }
}

fn icone_de(caminho: &str, tam: i32) -> isize {
    // o Explorer dá o ícone de verdade (inclusive dos apps da Store) no tamanho certo
    if caminho.starts_with("orion:") {
        return 0;
    }
    let h = crate::shell::icone(caminho, tam);
    if h != 0 {
        return h;
    }
    if caminho.contains(':') && !caminho.contains(":\\") {
        return 0;
    }
    unsafe {
        let mut info: SHFILEINFOW = std::mem::zeroed();
        let p = w(caminho);
        SHGetFileInfoW(p.as_ptr(), 0, &mut info, std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
        info.hIcon
    }
}

fn nome_usuario() -> String {
    std::env::var("USERNAME").unwrap_or_else(|_| "Você".into())
}

fn suave(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

/// A barra/dock e a barra de cima ficam na frente do menu (sem pegar o foco): o menu nunca cobre as barras.
/// Chamar depois de dar o foco ao menu (senão ele volta para cima delas).
pub(crate) fn barras_na_frente() {
    unsafe {
        if let Some(b) = crate::com_app(|a| a.hwnd) {
            SetWindowPos(b, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        let classe = w("OrionBarraTopo");
        let mut h = FindWindowExW(0, 0, classe.as_ptr(), std::ptr::null());
        while h != 0 {
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            h = FindWindowExW(0, h, classe.as_ptr(), std::ptr::null());
        }
    }
}

/// Área útil do monitor onde a barra está: (sem a própria barra, só sem o que reservou espaço na tela).
fn area_do_monitor(barra: &RECT) -> (RECT, RECT, RECT) {
    unsafe {
        let mon = MonitorFromRect(barra, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            let r = RECT { left: barra.left, top: 0, right: barra.right, bottom: barra.top.max(600) };
            return (r, r, r);
        }
        let mut r = mi.rcWork;
        // a barra do Orion pode não ter reservado espaço: tira ela de qualquer jeito
        if barra.bottom >= mi.rcMonitor.bottom - 2 {
            r.bottom = r.bottom.min(barra.top);
        } else if barra.top <= mi.rcMonitor.top + 2 {
            r.top = r.top.max(barra.bottom);
        }
        (r, mi.rcWork, mi.rcMonitor)
    }
}

fn resolver(lista: &[String], apps: &[AppItem]) -> Vec<AppItem> {
    let mut v = vec![];
    for c in lista {
        if let Some(a) = apps.iter().find(|a| a.caminho.eq_ignore_ascii_case(c)) {
            v.push(a.clone());
        } else if !c.is_empty() {
            let nome = Path::new(c).file_stem().and_then(|s| s.to_str()).unwrap_or(c).to_string();
            v.push(item(&nome, c));
        }
    }
    v
}

/// Fixados: os guardados ou, na primeira vez, uns apps comuns que existirem.
fn fixados_de(op: &Opcoes, apps: &[AppItem]) -> Vec<AppItem> {
    if !op.fixados.is_empty() {
        return resolver(&op.fixados, apps);
    }
    ["microsoft edge", "google chrome", "explorador de arquivos", "explorador", "configuracoes", "visual studio code", "discord",
     "whatsapp", "spotify", "steam", "obs studio", "calculadora", "bloco de notas", "microsoft store"].iter()
        .filter_map(|nome| apps.iter().find(|a| a.chave == *nome)).cloned().collect()
}

/// Abre o menu (ou fecha, se já estiver aberto). `ancora_x` = onde está o botão Iniciar.
pub fn alternar(barra: &RECT, ancora_x: i32, esc: f32, op: Opcoes, glifos_face: &str) {
    if aberto() {
        fechar();
        return;
    }
    if FECHOU.with(|f| f.borrow().map(|t| t.elapsed().as_millis() < 250).unwrap_or(false)) {
        return;
    }
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let classe = w("OrionMenu");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(proc_menu),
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
        let margem = (10.0 * esc) as i32;
        let (area, _util, tela) = area_do_monitor(barra);
        let reserva_baixo = (tela.bottom - area.bottom).max(0);
        let reserva_cima = (area.top - tela.top).max(0);
        let em_cima = barra.top <= area.top + 2 && barra.bottom < area.top + 200 && barra.top < 200;
        let (x, y, larg, alt) = match op.formato.as_str() {
            "gnome" => (tela.left - SOMBRA, tela.top - SOMBRA, tela.right - tela.left + 2 * SOMBRA, tela.bottom - tela.top + 2 * SOMBRA),
            "pesquisa" => {
                let larg = (op.largura.clamp(480, 900) as f32 * esc) as i32 + 2 * SOMBRA;
                let alt = (((58 + 8 * 44 + 26) as f32) * esc) as i32 + 2 * SOMBRA;
                (area.left + (area.right - area.left - larg) / 2, area.top + (area.bottom - area.top) / 5 - SOMBRA, larg, alt)
            }
            // Windows 10: colado na barra e no canto dela (sem vão), igual ao Iniciar do Win 10
            "win10" if !op.centro => {
                let larg = (op.largura.clamp(420, 900) as f32 * esc) as i32 + 2 * SOMBRA;
                let alt = (op.altura.clamp(420, 900) as f32 * esc) as i32 + 2 * SOMBRA;
                let y = if em_cima { barra.bottom - SOMBRA } else { barra.top - alt + SOMBRA };
                (barra.left - SOMBRA, y, larg, alt)
            }
            _ => {
                let larg = (op.largura.clamp(420, 900) as f32 * esc) as i32 + 2 * SOMBRA;
                let alt = (op.altura.clamp(420, 900) as f32 * esc) as i32 + 2 * SOMBRA;
                let x = if op.centro { barra.left + (barra.right - barra.left - larg) / 2 }
                        else { (ancora_x - SOMBRA).clamp(barra.left + margem - SOMBRA, (barra.right - larg - margem + SOMBRA).max(margem)) };
                let y = if em_cima { barra.bottom + margem - SOMBRA } else { barra.top - alt - margem + SOMBRA };
                (x, y, larg, alt)
            }
        };
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED, classe.as_ptr(), w("Iniciar").as_ptr(), WS_POPUP,
                                   x, y, larg, alt, 0, 0, inst, std::ptr::null());
        if hwnd == 0 {
            return;
        }
        let ui = w(&crate::desenho::fonte_ui());
        let face = w(glifos_face);
        let q = ANTIALIASED_QUALITY as u32;
        let px = |v: f32| (v * esc) as i32;
        let apps = APPS.lock().unwrap().clone();
        let fixados = fixados_de(&op, &apps);
        let recentes = if op.mostrar_recentes { resolver(&op.recentes, &apps) } else { vec![] };
        let mut configs = vec![];
        if op.pesquisa_config {
            configs = itens_config(CONFIGS_WINDOWS, "Configurações do Windows");
            configs.extend(itens_config(CONFIGS_ORION, "Configurações do Mintaka"));
        }
        let gnome = op.formato == "gnome";
        let mut m = Menu {
            hwnd,
            esc,
            op,
            apps,
            configs,
            fixados,
            recentes,
            vis: vec![],
            arqs: vec![],
            arqs_de: String::new(),
            busca: String::new(),
            cursor: 0,
            ancora: None,
            categoria: 1,
            sel: 0,
            rolagem: 0.0,
            rolagem_alvo: 0.0,
            max_rol: 0.0,
            lista_lh: px(40.0),
            lista_alt: px(360.0),
            reserva_baixo,
            reserva_cima,
            hover: None,
            anim: vec![],
            areas: vec![],
            icones: HashMap::new(),
            fonte: CreateFontW(-px(12.5), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, ui.as_ptr()),
            fonte_peq: CreateFontW(-px(11.5), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, ui.as_ptr()),
            fonte_tit: CreateFontW(-px(13.5), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, q, 0, ui.as_ptr()),
            fonte_busca: CreateFontW(-px(if gnome { 16.0 } else { 14.0 }), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, ui.as_ptr()),
            glifos: CreateFontW(-px(16.0), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, face.as_ptr()),
            usuario: nome_usuario(),
            abriu: Instant::now(),
            fechando: None,
            pos: (x, y),
            tam: (larg, alt),
            em_cima,
            cursor_t: Instant::now(),
            arrasto: None,
            base: vec![],
            base_alt: 0,
            tela: None,
            vidro: Default::default(),
            lista_tela: None,
            ultimo_quadro: Instant::now(),
            animando: false,
        };
        if m.op.formato == "kde" && m.fixados.is_empty() {
            m.categoria = 1;
        } else if m.op.formato == "kde" {
            m.categoria = 0;
        }
        m.filtrar();
        busca::JANELA.store(hwnd, Ordering::SeqCst);
        atualizar_lista(m.op.busca.clone());
        MENU.with(|c| *c.borrow_mut() = Some(m));
        com(|m| m.desenhar());
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        barras_na_frente();
        animar(hwnd);
        SetTimer(hwnd, 2, 530, None); // cursor da pesquisa piscando
    }
}

// ---------------------------------------------------------------- caixa de pesquisa (texto)
fn byte_de(s: &str, letra: usize) -> usize {
    s.char_indices().nth(letra).map(|(b, _)| b).unwrap_or(s.len())
}

/// Onde fica a palavra anterior/seguinte (Ctrl + setas, Ctrl + Backspace).
fn pular_palavra(s: &str, de: usize, frente: bool) -> usize {
    let c: Vec<char> = s.chars().collect();
    let mut i = de.min(c.len());
    if frente {
        while i < c.len() && c[i].is_whitespace() { i += 1; }
        while i < c.len() && !c[i].is_whitespace() { i += 1; }
    } else {
        while i > 0 && c[i - 1].is_whitespace() { i -= 1; }
        while i > 0 && !c[i - 1].is_whitespace() { i -= 1; }
    }
    i
}

fn copiar_texto(s: &str) {
    use windows_sys::Win32::System::DataExchange::*;
    use windows_sys::Win32::System::Memory::*;
    let v: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if OpenClipboard(0) == 0 {
            return;
        }
        EmptyClipboard();
        let h = GlobalAlloc(GMEM_MOVEABLE, v.len() * 2);
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len());
                GlobalUnlock(h);
                if SetClipboardData(13, h as isize) == 0 {
                    GlobalFree(h);
                }
            }
        }
        CloseClipboard();
    }
}

pub(crate) fn colar_texto() -> String {
    use windows_sys::Win32::System::DataExchange::*;
    use windows_sys::Win32::System::Memory::*;
    let mut s = String::new();
    unsafe {
        if OpenClipboard(0) == 0 {
            return s;
        }
        let h = GetClipboardData(13);
        if h != 0 {
            let p = GlobalLock(h as *mut core::ffi::c_void) as *const u16;
            if !p.is_null() {
                let mut n = 0;
                while *p.add(n) != 0 && n < 4096 {
                    n += 1;
                }
                s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                GlobalUnlock(h as *mut core::ffi::c_void);
            }
        }
        CloseClipboard();
    }
    s.split(['\r', '\n']).filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join(" ")
}

impl Menu {
    fn px(&self, v: f32) -> i32 {
        (v * self.esc).round() as i32
    }

    fn h(&self, a: Alvo) -> f32 {
        self.anim.iter().find(|(x, _)| *x == a).map(|(_, v)| *v).unwrap_or(0.0)
    }

    fn formato(&self) -> &str {
        match self.op.formato.as_str() {
            f @ ("win10" | "pesquisa" | "gnome" | "kde") => f,
            _ => "win11",
        }
    }

    /// As setas e o Enter escolhem um item da lista (pesquisando, ou no formato só pesquisa).
    fn teclado_na_lista(&self) -> bool {
        !self.busca.is_empty() || self.formato() == "pesquisa"
    }

    fn tem_web(&self) -> bool {
        !self.busca.trim().is_empty() && self.op.pesquisa_web
    }

    fn total_lista(&self) -> usize {
        self.vis.len() + self.tem_web() as usize
    }

    // ---- edição da pesquisa
    fn selecao(&self) -> Option<(usize, usize)> {
        self.ancora.filter(|a| *a != self.cursor).map(|a| (a.min(self.cursor), a.max(self.cursor)))
    }

    fn texto_selecionado(&self) -> String {
        self.selecao().map(|(a, b)| self.busca[byte_de(&self.busca, a)..byte_de(&self.busca, b)].to_string()).unwrap_or_default()
    }

    fn apagar_selecao(&mut self) -> bool {
        let Some((a, b)) = self.selecao() else {
            self.ancora = None;
            return false;
        };
        let (ba, bb) = (byte_de(&self.busca, a), byte_de(&self.busca, b));
        self.busca.replace_range(ba..bb, "");
        self.cursor = a;
        self.ancora = None;
        true
    }

    fn inserir(&mut self, s: &str) {
        self.apagar_selecao();
        let b = byte_de(&self.busca, self.cursor);
        self.busca.insert_str(b, s);
        self.cursor += s.chars().count();
        self.mudou_busca();
    }

    fn mudou_busca(&mut self) {
        self.cursor = self.cursor.min(self.busca.chars().count());
        self.cursor_t = Instant::now();
        self.filtrar();
        self.pedir_arquivos();
    }

    /// Manda procurar os arquivos na thread de fundo (os apps já aparecem na hora).
    fn pedir_arquivos(&mut self) {
        if self.busca.trim().is_empty() {
            self.arqs.clear();
            self.arqs_de.clear();
        } else if self.op.busca.arquivos {
            let certo = self.achar_apps(&Consulta::nova(&self.busca)).1;
            busca::pedir(&self.busca, !certo, self.hwnd, WM_ACHOU);
        }
    }

    /// Move o cursor (com Shift estende a seleção).
    fn mover_cursor(&mut self, para: usize, shift: bool) {
        if shift {
            self.ancora.get_or_insert(self.cursor);
        } else {
            self.ancora = None;
        }
        self.cursor = para.min(self.busca.chars().count());
        self.cursor_t = Instant::now();
    }

    fn atualizar_vis(&mut self) {
        self.vis = if !self.busca.trim().is_empty() {
            let q = Consulta::nova(&self.busca);
            let (mut v, _) = self.achar_apps(&q);
            if self.arqs_de == self.busca {
                v.extend(self.arqs.iter().map(|(p, a)| (*p, a)));
            } else {
                // os arquivos da letra anterior que ainda combinam ficam até os novos chegarem (WM_ACHOU)
                v.extend(self.arqs.iter().filter_map(|(_, a)| pontuar(&q, &a.chave, "", false).map(|p| (p + busca::ARQUIVO, a))));
            }
            v.sort_by_key(|(p, _)| *p);
            v.into_iter().map(|(_, a)| a.clone()).collect()
        } else {
            match self.formato() {
                "kde" => match self.categoria {
                    0 => self.fixados.clone(),
                    2 => self.recentes.clone(),
                    3 => {
                        let mut v = itens_config(CONFIGS_ORION, "Configurações do Mintaka");
                        v.extend(itens_config(CONFIGS_WINDOWS, "Configurações do Windows"));
                        v
                    }
                    4 => ENERGIA.iter().map(|(n, c, _)| item(n, c)).collect(),
                    _ => self.apps.clone(),
                },
                "pesquisa" => self.recentes.clone(),
                "win10" => self.recentes.iter().take(4).chain(self.apps.iter()).cloned().collect(),
                _ => self.apps.clone(),
            }
        };
    }

    /// Apps e configurações que combinam, com a pontuação. O segundo valor diz se combinou sem erro de digitação.
    fn achar_apps(&self, q: &Consulta) -> (Vec<(i32, &AppItem)>, bool) {
        let passar = |erro: bool| -> Vec<(i32, &AppItem)> {
            self.apps.iter().chain(self.configs.iter())
                // configurações depois dos apps com o mesmo acerto
                .filter_map(|a| pontuar(q, &a.chave, &a.extra, erro).map(|p| (p + if a.dica.is_empty() { 0 } else { 3 }, a))).collect()
        };
        let mut v = passar(false);
        let certo = !v.is_empty();
        if !certo {
            v = passar(true);
        }
        busca::descontar_usos(&mut v, |a| a.caminho.clone());
        (v, certo)
    }

    /// A lista mudou por baixo (arquivos chegaram, app novo): refaz sem mexer no que está escolhido.
    fn refazer_vis(&mut self) {
        let escolhido = if self.sel > 0 { self.vis.get(self.sel).map(|a| a.caminho.clone()) } else { None };
        let na_web = self.sel > 0 && self.sel >= self.vis.len();
        self.atualizar_vis();
        self.sel = if na_web { self.vis.len() } else { escolhido.and_then(|c| self.vis.iter().position(|a| a.caminho == c)).unwrap_or(0) };
    }

    fn filtrar(&mut self) {
        self.atualizar_vis();
        self.sel = 0;
        self.rolagem = 0.0;
        self.rolagem_alvo = 0.0;
    }

    fn icone(&mut self, caminho: &str, _tam: i32) -> isize {
        let (chave, de) = chave_icone(caminho);
        icone_pronto(&chave).unwrap_or_else(|| {
            // lido em segundo plano: aparece assim que ficar pronto (WM_ICONE)
            busca::pedir_icone(&chave, &de, WM_ICONE, carregar_icone);
            0
        })
    }

    fn desenhar_icone_app(&mut self, t: &mut Tela, caminho: &str, nome: &str, x: i32, y: i32, tam: i32, alfa: f32) {
        let ic = if glifo_de(caminho).is_some() { 0 } else { self.icone(caminho, tam.max(32)) };
        if ic != 0 {
            if let Some(img) = tela::icone(ic, tam) {
                t.imagem(&img, tam, tam, x, y, alfa);
                return;
            }
        }
        // sem ícone: um quadrado com a inicial ou o símbolo
        t.caixa(x as f32, y as f32, (x + tam) as f32, (y + tam) as f32, self.px(6.0) as f32, misturar(self.op.destaque, 0x000000, 0.35), alfa);
        let (simbolo, f) = match glifo_de(caminho) {
            Some(g) => (g.to_string(), self.glifos),
            None => (nome.chars().next().unwrap_or('?').to_uppercase().collect(), self.fonte_tit),
        };
        t.texto(&simbolo, f, RECT { left: x, top: y, right: x + tam, bottom: y + tam }, 1, 0xffffff, alfa);
    }

    /// Abrir: sobe deslizando + aparece; fechar: desce um pouco + some. (deslocamento, transparência)
    fn janela_animada(&self) -> (i32, u8) {
        let k = match self.fechando {
            Some(f) => 1.0 - suave(f.elapsed().as_secs_f32() / 0.12),
            None => suave(self.abriu.elapsed().as_secs_f32() / 0.22),
        };
        // tela cheia (GNOME) só aparece; o resto desliza um pouquinho
        let dist = match self.formato() { "gnome" => 0.0, "pesquisa" => self.px(12.0) as f32, _ => self.px(26.0) as f32 };
        (((1.0 - k) * dist) as i32 * if self.em_cima { -1 } else { 1 }, (k * 255.0) as u8)
    }

    /// Só mexe a janela (sem redesenhar nada dentro) — usado nos quadros de abrir/fechar.
    fn mover(&mut self) {
        let (d, a) = self.janela_animada();
        Tela::mover(self.hwnd, self.pos.0, self.pos.1 + d, a);
        // o desfoque de trás acompanha (senão ele fica parado onde o menu começou a deslizar, em cima da barra)
        let raio = if matches!(self.formato(), "gnome" | "win10") { 0 } else { self.px(self.op.cantos_menu.clamp(0, 24) as f32) };
        let ap = self.altura_painel();
        // (o vidro entra logo atrás do menu: as barras, já postas na frente ao abrir, continuam na frente)
        self.vidro.painel(self.hwnd, self.pos.0 + SOMBRA, self.pos.1 + d + SOMBRA, self.tam.0 - 2 * SOMBRA, ap, raio);
    }

    fn cores(&self) -> (u32, u32, u32, u32) {
        let fundo = if self.formato() == "gnome" { misturar(self.op.fundo, 0x000000, 0.45) } else { misturar(self.op.fundo, 0x202020, 0.55) };
        let txt = self.op.texto;
        (fundo, txt, misturar(txt, fundo, 0.42), misturar(fundo, 0xffffff, 0.075))
    }

    /// Caixa de pesquisa com cursor e seleção.
    fn caixa_busca(&mut self, t: &mut Tela, caixa: RECT, raio: f32, dica: &str, linha: bool) {
        let (fundo, txt, txt2, _) = self.cores();
        t.caixa(caixa.left as f32, caixa.top as f32, caixa.right as f32, caixa.bottom as f32, raio, misturar(fundo, 0xffffff, 0.06), 1.0);
        t.contorno(caixa.left as f32, caixa.top as f32, caixa.right as f32, caixa.bottom as f32, raio, 0xffffff, 0.06);
        if linha {
            t.caixa(caixa.left as f32 + raio.min(self.px(6.0) as f32), caixa.bottom as f32 - 2.0, caixa.right as f32 - raio.min(self.px(6.0) as f32),
                    caixa.bottom as f32, 1.0, self.op.destaque, 1.0);
        }
        let ih = caixa.bottom - caixa.top;
        let lupa = (ih as f32 * 0.9) as i32;
        t.texto("\u{E721}", self.glifos, RECT { left: caixa.left + self.px(8.0), top: caixa.top, right: caixa.left + self.px(8.0) + lupa, bottom: caixa.bottom }, 1, txt2, 1.0);
        let tx = RECT { left: caixa.left + self.px(14.0) + lupa, top: caixa.top, right: caixa.right - self.px(10.0), bottom: caixa.bottom };
        if self.busca.is_empty() {
            t.texto(dica, self.fonte_busca, tx, 0, txt2, 1.0);
        } else {
            let larg = |s: &str, f| tela::medir(s, f).0;
            if let Some((a, b)) = self.selecao() {
                let xa = tx.left + larg(&self.busca[..byte_de(&self.busca, a)], self.fonte_busca);
                let xb = tx.left + larg(&self.busca[..byte_de(&self.busca, b)], self.fonte_busca);
                t.caixa(xa as f32, (caixa.top + self.px(8.0)) as f32, xb.min(tx.right) as f32, (caixa.bottom - self.px(8.0)) as f32, 2.0, self.op.destaque, 0.45);
            }
            t.texto(&self.busca, self.fonte_busca, tx, 0, txt, 1.0);
        }
        if (self.cursor_t.elapsed().as_millis() / 530) % 2 == 0 {
            let antes = &self.busca[..byte_de(&self.busca, self.cursor)];
            let cx = (tx.left + if antes.is_empty() { 0 } else { tela::medir(antes, self.fonte_busca).0 } + 1).min(tx.right) as f32;
            let folga = (ih as f32 * 0.27).max(self.px(8.0) as f32);
            t.caixa(cx, caixa.top as f32 + folga, cx + 1.0, caixa.bottom as f32 - folga, 0.0, txt, 1.0);
        }
    }

    /// Grade de apps (fixados, recentes, blocos do Win 10). Devolve a altura usada.
    #[allow(clippy::too_many_arguments)]
    fn grade(&mut self, t: &mut Tela, itens: &[AppItem], x: i32, y: i32, larg: i32, cols: i32, ch: i32, max_linhas: i32,
             alvo: fn(usize) -> Alvo, blocos: bool) -> i32 {
        let (fundo, txt, _, hover_c) = self.cores();
        let cols = cols.max(1);
        let cw = larg / cols;
        let linhas = ((itens.len() as i32 + cols - 1) / cols).clamp(1, max_linhas.max(1));
        for (i, a) in itens.iter().enumerate().take((linhas * cols) as usize) {
            let cx = x + (i as i32 % cols) * cw;
            let cy = y + (i as i32 / cols) * ch;
            let hv = self.h(alvo(i));
            if blocos {
                // bloco do Windows 10: quadrado com a cor de destaque, ícone no meio e o nome embaixo
                let g = self.px(2.0);
                let r = RECT { left: cx + g, top: cy + g, right: cx + cw - g, bottom: cy + ch - g };
                t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(self.op.cantos_menu.clamp(0, 4) as f32) as f32,
                        misturar(misturar(self.op.destaque, fundo, 0.55), 0xffffff, 0.12 * hv), 1.0);
                if hv > 0.01 {
                    t.contorno(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, 0.0, 0xffffff, 0.5 * hv);
                }
                let tam = self.px(32.0);
                self.desenhar_icone_app(t, &a.caminho, &a.nome, (r.left + r.right - tam) / 2, r.top + (r.bottom - r.top - tam) / 2 - self.px(8.0), tam, 1.0);
                t.texto(&a.nome, self.fonte_peq, RECT { left: r.left + self.px(6.0), top: r.bottom - self.px(24.0), right: r.right - self.px(4.0), bottom: r.bottom - self.px(4.0) }, 0, 0xffffff, 1.0);
                self.areas.push((alvo(i), r));
                continue;
            }
            let r = RECT { left: cx + self.px(2.0), top: cy, right: cx + cw - self.px(2.0), bottom: cy + ch - self.px(4.0) };
            if hv > 0.01 {
                t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(6.0) as f32, hover_c, hv);
            }
            let tam = self.px(32.0);
            self.desenhar_icone_app(t, &a.caminho, &a.nome, (r.left + r.right - tam) / 2, r.top + self.px(12.0) - (hv * self.px(2.0) as f32) as i32, tam, 1.0);
            let rn = RECT { left: r.left + self.px(4.0), top: r.top + self.px(50.0), right: r.right - self.px(4.0), bottom: r.bottom };
            let cabe = tela::medir(&a.nome, self.fonte_peq).0 <= rn.right - rn.left;
            t.texto(&a.nome, self.fonte_peq, rn, if cabe { 1 } else { 0 }, txt, 1.0);
            self.areas.push((alvo(i), r));
        }
        linhas * ch
    }

    /// Lista (ou grade, com `grade = Some((colunas, altura da célula, ícone))`) com rolagem suave do que está em `vis`.
    fn lista_rolavel(&mut self, t: &mut Tela, topo: i32, base_lista: i32, xl: i32, xr: i32, grade: Option<(i32, i32, i32)>) {
        if base_lista - topo < self.px(20.0) {
            return;
        }
        let (fundo, txt, txt2, hover_c) = self.cores();
        let larg = self.tam.0;
        let mut lista = match self.lista_tela.take() {
            Some(l) if l.w == larg && l.h == base_lista - topo => l,
            _ => Tela::nova(larg, base_lista - topo),
        };
        lista.limpar();
        let lh = grade.map(|g| g.1).unwrap_or(self.px(40.0));
        let cols = grade.map(|g| g.0.max(1)).unwrap_or(1);
        let linhas = (self.vis.len() as i32 + cols - 1) / cols + self.tem_web() as i32;
        self.lista_lh = lh;
        self.lista_alt = base_lista - topo;
        self.max_rol = (linhas * lh - (base_lista - topo - self.px(8.0))).max(0) as f32;
        self.rolagem_alvo = self.rolagem_alvo.clamp(0.0, self.max_rol);
        self.rolagem = self.rolagem.clamp(0.0, self.max_rol);
        let rol = self.rolagem as i32;
        let primeira = (rol / lh).max(0) as usize;
        let visiveis = ((base_lista - topo) / lh + 2) as usize;
        let teclado = self.teclado_na_lista();
        let cw = (xr - xl) / cols;
        let itens: Vec<(usize, AppItem)> = self.vis.iter().cloned().enumerate().skip(primeira * cols as usize).take(visiveis * cols as usize).collect();
        for (k, a) in itens {
            let ly = (k as i32 / cols) * lh - rol;
            let lx = xl + (k as i32 % cols) * cw;
            let selecionado = teclado && k == self.sel;
            let hv = self.h(Alvo::Lista(k)).max(if selecionado { 1.0 } else { 0.0 });
            if let Some((_, ch, tam)) = grade {
                let r = RECT { left: lx + self.px(4.0), top: ly + self.px(2.0), right: lx + cw - self.px(4.0), bottom: ly + ch - self.px(4.0) };
                if hv > 0.01 {
                    lista.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(12.0) as f32, misturar(fundo, 0xffffff, 0.1), hv);
                }
                self.desenhar_icone_app(&mut lista, &a.caminho, &a.nome, (r.left + r.right - tam) / 2, r.top + self.px(14.0), tam, 1.0);
                // nome comprido: começa na esquerda e some num degradê (não invade a célula do lado)
                let rn = RECT { left: r.left + self.px(6.0), top: r.top + self.px(22.0) + tam, right: r.right - self.px(6.0), bottom: r.bottom - self.px(4.0) };
                let cabe = tela::medir(&a.nome, self.fonte).0 <= rn.right - rn.left;
                lista.texto(&a.nome, self.fonte, rn, if cabe { 1 } else { 0 }, txt, 1.0);
                self.areas.push((Alvo::Lista(k), RECT { top: (r.top + topo).max(topo), bottom: (r.bottom + topo).min(base_lista), ..r }));
                continue;
            }
            let r = RECT { left: xl, top: ly, right: xr, bottom: ly + lh - self.px(2.0) };
            if hv > 0.01 {
                lista.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(6.0) as f32,
                            if selecionado { misturar(fundo, 0xffffff, 0.1) } else { hover_c }, hv);
                if selecionado {
                    lista.caixa(r.left as f32, (r.top + self.px(10.0)) as f32, (r.left + self.px(3.0)) as f32, (r.bottom - self.px(10.0)) as f32, 1.5, self.op.destaque, 1.0);
                }
            }
            let tam = self.px(24.0);
            self.desenhar_icone_app(&mut lista, &a.caminho, &a.nome, r.left + self.px(12.0) + (hv * self.px(2.0) as f32) as i32, (r.top + r.bottom - tam) / 2, tam, 1.0);
            let wd = if a.dica.is_empty() || tela::medir(&a.dica, self.fonte_peq).0 > (xr - xl) * 2 / 5 { 0 } else { lista.texto(&a.dica, self.fonte_peq, RECT { left: r.left, top: r.top, right: r.right - self.px(12.0), bottom: r.bottom }, 2, txt2, 1.0) + self.px(16.0) };
            lista.texto(&a.nome, self.fonte, RECT { left: r.left + self.px(48.0), top: r.top, right: r.right - self.px(8.0) - wd, bottom: r.bottom }, 0, txt, 1.0);
            self.areas.push((Alvo::Lista(k), RECT { top: (r.top + topo).max(topo), bottom: (r.bottom + topo).min(base_lista), ..r }));
        }
        if self.tem_web() {
            let k = self.vis.len();
            let ly = ((k as i32 + cols - 1) / cols) * lh - rol;
            let r = RECT { left: xl, top: ly, right: xr, bottom: ly + self.px(40.0) - self.px(2.0) };
            let hv = self.h(Alvo::Web).max(if self.sel == k { 1.0 } else { 0.0 });
            if hv > 0.01 {
                lista.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(6.0) as f32, misturar(fundo, 0xffffff, 0.09), hv);
            }
            lista.texto("\u{E774}", self.glifos, RECT { left: r.left + self.px(14.0), top: r.top, right: r.left + self.px(40.0), bottom: r.bottom }, 0, txt, 1.0);
            let (nome_b, _) = buscador(&self.op.buscador);
            lista.texto(&format!("Pesquisar no {nome_b}: {}", self.busca.trim()), self.fonte, RECT { left: r.left + self.px(48.0), top: r.top, right: r.right - self.px(8.0), bottom: r.bottom }, 0, txt, 1.0);
            self.areas.push((Alvo::Web, RECT { top: (r.top + topo).max(topo), bottom: (r.bottom + topo).min(base_lista), ..r }));
        }
        if self.vis.is_empty() && !self.tem_web() && !self.busca.is_empty() {
            lista.texto("Nada encontrado", self.fonte, RECT { left: xl, top: 0, right: xr, bottom: self.px(40.0) }, 1, txt2, 1.0);
        }
        // barrinha de rolagem fininha
        if self.max_rol > 0.0 {
            let alt_l = (base_lista - topo) as f32;
            let prop = alt_l / (alt_l + self.max_rol);
            let ph = (alt_l * prop).max(self.px(24.0) as f32);
            let py = (alt_l - ph) * (self.rolagem / self.max_rol);
            let bxr = (xr + self.px(8.0)).min(larg - SOMBRA - self.px(6.0)) as f32;
            lista.caixa(bxr, py, bxr + self.px(3.0) as f32, py + ph, 1.5, txt2, 0.5);
        }
        // cola a lista com as bordas de cima/baixo esmaecendo (só as 10 linhas das pontas mudam; o resto é cópia direta)
        let lw = lista.w;
        let lhgt = lista.h;
        {
            let px = lista.pixels();
            let fade = 10.min(lhgt / 2);
            for yy in (0..fade).chain((lhgt - fade).max(fade)..lhgt) {
                let f = (((yy as f32 + 0.5) / fade as f32).min((lhgt - yy) as f32 / fade as f32).clamp(0.0, 1.0) * 256.0) as u32;
                for v in &mut px[(yy * lw) as usize..((yy + 1) * lw) as usize] {
                    let e = |s: u32| ((((*v >> s) & 0xff) * f) >> 8) << s;
                    *v = e(24) | e(16) | e(8) | e(0);
                }
            }
        }
        t.imagem(lista.pixels(), lw, lhgt, 0, topo, 1.0);
        self.lista_tela = Some(lista);
    }

    fn titulo(&self, t: &mut Tela, s: &str, x: i32, y: i32, xr: i32) {
        t.texto(s, self.fonte_tit, RECT { left: x, top: y, right: xr, bottom: y + self.px(22.0) }, 0, self.op.texto, 1.0);
    }

    /// Botão redondinho com símbolo (energia, trilho do Win 10).
    fn botao_glifo(&mut self, t: &mut Tela, r: RECT, g: &str, alvo: Alvo) {
        let (_, txt, _, hover_c) = self.cores();
        let hv = self.h(alvo);
        if hv > 0.01 {
            t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(6.0) as f32, hover_c, hv);
        }
        t.texto(g, self.glifos, r, 1, txt, 1.0);
        self.areas.push((alvo, r));
    }

    fn avatar(&self, t: &mut Tela, ax: f32, ay: f32, av: f32) {
        t.caixa(ax, ay, ax + av, ay + av, av / 2.0, misturar(self.op.destaque, 0x000000, 0.3), 1.0);
        let inicial: String = self.usuario.chars().next().unwrap_or('?').to_uppercase().collect();
        t.texto(&inicial, self.fonte_tit, RECT { left: ax as i32, top: ay as i32, right: (ax + av) as i32, bottom: (ay + av) as i32 }, 1, 0xffffff, 1.0);
    }

    /// Altura do painel (no formato só pesquisa ele cresce conforme os resultados).
    fn altura_painel(&self) -> i32 {
        let cheia = self.tam.1 - 2 * SOMBRA;
        if self.formato() != "pesquisa" {
            return cheia;
        }
        let linhas = self.total_lista().min(8) as i32;
        let barra = self.px(58.0);
        if linhas == 0 && self.busca.is_empty() {
            return barra;
        }
        (barra + self.px(10.0) + linhas.max(1) * self.px(44.0) + self.px(10.0)).min(cheia)
    }

    fn desenhar(&mut self) {
        let (larg, alt) = self.tam;
        let mut t = match self.tela.take() {
            Some(t) if t.w == larg && t.h == alt => t,
            _ => Tela::nova(larg, alt),
        };
        // a janela inteira desliza (o desenho de dentro fica parado = bem mais leve)
        let (desloc_janela, alfa) = self.janela_animada();
        let (fundo, txt, _txt2, hover_c) = self.cores();
        let formato = self.formato().to_string();
        // GNOME (tela cheia) e Windows 10 são retos
        let raio = if formato == "gnome" || formato == "win10" { 0.0 } else { self.px(self.op.cantos_menu.clamp(0, 24) as f32) as f32 };
        let opac = (self.op.opacidade.max(60) as f32 / 255.0).min(0.985);
        let ap = self.altura_painel();
        let (x0, y0, x1, y1) = (SOMBRA as f32, SOMBRA as f32, (larg - SOMBRA) as f32, (SOMBRA + ap) as f32);
        if self.base.is_empty() || self.base_alt != ap {
            t.limpar();
            if formato != "gnome" {
                // Windows 10 encostado na barra: a sombra não cai em cima dela (nem pega os cliques dela)
                let colado = formato == "win10" && !self.op.centro;
                for s in (1..=SOMBRA).rev() {
                    let a = 0.11 * (1.0 - s as f32 / SOMBRA as f32).powi(2);
                    let (cima, baixo) = if !colado { (s as f32 * 0.2, s as f32 * 0.8) } else if self.em_cima { (0.0, s as f32 * 0.8) } else { (s as f32 * 0.2, 0.0) };
                    t.caixa(x0 - s as f32 * 0.5, y0 - cima, x1 + s as f32 * 0.5, y1 + baixo, raio + s as f32, 0, a);
                }
            }
            t.caixa(x0, y0, x1, y1, raio, fundo, if formato == "gnome" { opac.min(0.93) } else { opac });
            self.base = t.pixels().to_vec();
            self.base_alt = ap;
        } else {
            t.copiar_de(&self.base);
        }
        self.areas.clear();
        let (bx0, by0, bx1, by1) = (SOMBRA, SOMBRA, larg - SOMBRA, SOMBRA + ap);
        match formato.as_str() {
            "pesquisa" => self.desenhar_pesquisa(&mut t, bx0, by0, bx1, by1),
            "gnome" => self.desenhar_gnome(&mut t, bx0, by0, bx1, by1),
            "kde" => self.desenhar_kde(&mut t, bx0, by0, bx1, by1, raio, opac),
            "win10" => self.desenhar_win10(&mut t, bx0, by0, bx1, by1),
            _ => self.desenhar_win11(&mut t, bx0, by0, bx1, by1, raio, opac, hover_c, txt),
        }
        if formato != "gnome" {
            t.contorno(x0, y0, x1, y1, raio, misturar(fundo, 0xffffff, 0.12), 1.0);
        }
        self.vidro.painel(self.hwnd, self.pos.0 + SOMBRA, self.pos.1 + desloc_janela + SOMBRA, self.tam.0 - 2 * SOMBRA, ap, raio as i32);
        t.mostrar(self.hwnd, self.pos.0, self.pos.1 + desloc_janela, alfa);
        self.tela = Some(t);
    }

    #[allow(clippy::too_many_arguments)]
    fn desenhar_win11(&mut self, t: &mut Tela, bx0: i32, by0: i32, bx1: i32, by1: i32, raio: f32, opac: f32, hover_c: u32, txt: u32) {
        let (fundo, ..) = self.cores();
        let m = self.px(24.0);
        let caixa = RECT { left: bx0 + m, top: by0 + m, right: bx1 - m, bottom: by0 + m + self.px(38.0) };
        self.caixa_busca(t, caixa, self.px(6.0) as f32, "Digite para pesquisar apps, arquivos e configurações", true);
        let rodape_h = self.px(62.0);
        let mut y = caixa.bottom + self.px(22.0);
        let fundo_lista = by1 - rodape_h;
        if self.busca.is_empty() {
            self.titulo(t, "Fixados", bx0 + m + self.px(8.0), y, bx1);
            y += self.px(32.0);
            let cols = self.op.colunas.clamp(3, 10);
            let fix = self.fixados.clone();
            y += self.grade(t, &fix, bx0 + m, y, bx1 - bx0 - 2 * m, cols, self.px(84.0), 3, Alvo::Fixado, false) + self.px(10.0);
            if !self.recentes.is_empty() {
                self.titulo(t, "Recentes", bx0 + m + self.px(8.0), y, bx1);
                y += self.px(32.0);
                let rec = self.recentes.clone();
                y += self.grade(t, &rec, bx0 + m, y, bx1 - bx0 - 2 * m, cols, self.px(84.0), 1, Alvo::Recente, false) + self.px(10.0);
            }
            if !self.op.mostrar_todos {
                y = fundo_lista;
            } else {
                self.titulo(t, "Todos os apps", bx0 + m + self.px(8.0), y, bx1);
                y += self.px(30.0);
            }
        } else {
            self.titulo(t, "Resultados", bx0 + m + self.px(8.0), y, bx1);
            y += self.px(30.0);
        }
        self.lista_rolavel(t, y, fundo_lista - self.px(4.0), bx0 + m, bx1 - m, None);
        // rodapé: usuário e energia
        let ry = by1 - rodape_h;
        t.caixa(bx0 as f32, ry as f32, bx1 as f32, by1 as f32, raio, 0x000000, 0.2);
        t.caixa(bx0 as f32, ry as f32, bx1 as f32, ry as f32 + raio, 0.0, fundo, opac);
        t.caixa(bx0 as f32, ry as f32, bx1 as f32, ry as f32 + raio, 0.0, 0x000000, 0.2);
        t.caixa(bx0 as f32 + 1.0, ry as f32, bx1 as f32 - 1.0, ry as f32 + 1.0, 0.0, misturar(fundo, 0xffffff, 0.1), 1.0);
        let ur = RECT { left: bx0 + m, top: ry + self.px(12.0), right: bx0 + m + self.px(220.0), bottom: by1 - self.px(12.0) };
        let hu = self.h(Alvo::Usuario);
        if hu > 0.01 {
            t.caixa(ur.left as f32, ur.top as f32, ur.right as f32, ur.bottom as f32, self.px(6.0) as f32, hover_c, hu);
        }
        let av = self.px(28.0) as f32;
        let ax = (ur.left + self.px(8.0)) as f32;
        let ay = (ur.top + ur.bottom) as f32 / 2.0 - av / 2.0;
        self.avatar(t, ax, ay, av);
        t.texto(&self.usuario.clone(), self.fonte, RECT { left: (ax + av) as i32 + self.px(10.0), top: ur.top, right: ur.right, bottom: ur.bottom }, 0, txt, 1.0);
        self.areas.push((Alvo::Usuario, ur));
        let er = RECT { left: bx1 - m - self.px(40.0), top: ry + self.px(12.0), right: bx1 - m, bottom: by1 - self.px(12.0) };
        self.botao_glifo(t, er, "\u{E7E8}", Alvo::Energia);
    }

    /// Windows 10: coluna fininha de botões, lista de apps no meio e blocos (fixados) à direita.
    fn desenhar_win10(&mut self, t: &mut Tela, bx0: i32, by0: i32, bx1: i32, by1: i32) {
        let (fundo, ..) = self.cores();
        let trilho = self.px(48.0);
        t.caixa(bx0 as f32, by0 as f32, (bx0 + trilho) as f32, by1 as f32, 0.0, misturar(fundo, 0x000000, 0.25), 0.6);
        // trilho: usuário em cima dos outros, energia por último
        let bh = self.px(44.0);
        let mut y = by1 - self.px(6.0) - bh * TRILHO.len() as i32;
        let uy = y - bh;
        let ur = RECT { left: bx0 + self.px(4.0), top: uy, right: bx0 + trilho - self.px(4.0), bottom: uy + bh };
        let hu = self.h(Alvo::Usuario);
        if hu > 0.01 {
            let (.., hover_c) = self.cores();
            t.caixa(ur.left as f32, ur.top as f32, ur.right as f32, ur.bottom as f32, self.px(6.0) as f32, hover_c, hu);
        }
        let av = self.px(26.0) as f32;
        self.avatar(t, (ur.left + ur.right) as f32 / 2.0 - av / 2.0, (ur.top + ur.bottom) as f32 / 2.0 - av / 2.0, av);
        self.areas.push((Alvo::Usuario, ur));
        for (i, (_, _, g)) in TRILHO.iter().enumerate() {
            let r = RECT { left: bx0 + self.px(4.0), top: y, right: bx0 + trilho - self.px(4.0), bottom: y + bh };
            self.botao_glifo(t, r, g, if i == TRILHO.len() - 1 { Alvo::Energia } else { Alvo::Trilho(i) });
            y += bh;
        }
        // lista de apps
        let m = self.px(12.0);
        let lx0 = bx0 + trilho + m;
        let lista_w = ((bx1 - bx0) as f32 * 0.42) as i32;
        let lx1 = lx0 + lista_w;
        let caixa = RECT { left: lx0, top: by1 - m - self.px(36.0), right: lx1, bottom: by1 - m };
        let mut topo = by0 + m;
        if self.busca.is_empty() && !self.recentes.is_empty() {
            self.titulo(t, "Recentes e todos os apps", lx0 + self.px(6.0), topo, lx1);
            topo += self.px(28.0);
        } else if !self.busca.is_empty() {
            self.titulo(t, "Resultados", lx0 + self.px(6.0), topo, lx1);
            topo += self.px(28.0);
        }
        self.lista_rolavel(t, topo, caixa.top - self.px(8.0), lx0, lx1, None);
        self.caixa_busca(t, caixa, self.px(self.op.cantos_menu.clamp(0, 6) as f32) as f32, "Pesquisar", true);
        // blocos
        let tx0 = lx1 + self.px(20.0);
        let tx1 = bx1 - m;
        self.titulo(t, "Fixados", tx0 + self.px(2.0), by0 + m, tx1);
        let cel = self.px(100.0);
        let cols = ((tx1 - tx0) / cel).max(1);
        let fix = self.fixados.clone();
        let linhas = ((by1 - by0 - self.px(60.0)) / cel).max(1);
        self.grade(t, &fix, tx0, by0 + m + self.px(32.0), cols * cel, cols, cel, linhas, Alvo::Fixado, true);
    }

    /// Só pesquisa (estilo Spotlight / Raycast): uma barra grande; os resultados aparecem embaixo.
    fn desenhar_pesquisa(&mut self, t: &mut Tela, bx0: i32, by0: i32, bx1: i32, by1: i32) {
        let (fundo, ..) = self.cores();
        let m = self.px(10.0);
        let caixa = RECT { left: bx0 + m, top: by0 + m, right: bx1 - m, bottom: by0 + self.px(58.0) - m };
        let (nome_b, _) = buscador(&self.op.buscador);
        let dica = if self.op.pesquisa_web { format!("Pesquisar apps, arquivos ou no {nome_b}") } else { "Pesquisar apps, arquivos e configurações".into() };
        let raio = self.px(self.op.cantos_menu.clamp(0, 12) as f32) as f32;
        self.caixa_busca(t, caixa, raio, &dica, false);
        if by1 - by0 > self.px(60.0) {
            t.caixa((bx0 + m) as f32, (by0 + self.px(58.0)) as f32, (bx1 - m) as f32, (by0 + self.px(59.0)) as f32, 0.0, misturar(fundo, 0xffffff, 0.1), 1.0);
            self.lista_rolavel(t, by0 + self.px(66.0), by1 - self.px(6.0), bx0 + m, bx1 - m, None);
        }
    }

    /// GNOME: tela inteira escurecida, pesquisa no alto e a grade de todos os apps.
    fn desenhar_gnome(&mut self, t: &mut Tela, bx0: i32, by0: i32, bx1: i32, by1: i32) {
        let cx = (bx0 + bx1) / 2;
        let bw = self.px(440.0).min(bx1 - bx0 - self.px(40.0));
        let by0 = by0 + self.reserva_cima;
        let caixa = RECT { left: cx - bw / 2, top: by0 + self.px(36.0), right: cx + bw / 2, bottom: by0 + self.px(36.0 + 42.0) };
        self.caixa_busca(t, caixa, self.px(21.0) as f32, "Digite para pesquisar", false);
        let er = RECT { left: bx1 - self.px(64.0), top: by0 + self.px(20.0), right: bx1 - self.px(20.0), bottom: by0 + self.px(64.0) };
        self.botao_glifo(t, er, "\u{E7E8}", Alvo::Energia);
        let topo = caixa.bottom + self.px(40.0);
        if self.busca.is_empty() {
            let cel = self.px(136.0);
            let largura = (bx1 - bx0 - self.px(160.0)).min(cel * 8);
            let cols = (largura / cel).max(3);
            let xl = cx - cols * cel / 2;
            self.lista_rolavel(t, topo, by1 - self.px(30.0) - self.reserva_baixo, xl, xl + cols * cel, Some((cols, self.px(130.0), self.px(64.0))));
        } else {
            let lw = self.px(640.0).min(bx1 - bx0 - self.px(40.0));
            self.lista_rolavel(t, topo, by1 - self.px(30.0) - self.reserva_baixo, cx - lw / 2, cx + lw / 2, None);
        }
    }

    /// KDE (Kickoff): usuário e pesquisa em cima, categorias à esquerda e a lista à direita.
    #[allow(clippy::too_many_arguments)]
    fn desenhar_kde(&mut self, t: &mut Tela, bx0: i32, by0: i32, bx1: i32, by1: i32, raio: f32, opac: f32) {
        let (fundo, txt, txt2, hover_c) = self.cores();
        let cab = self.px(60.0);
        // cabeçalho mais escuro
        t.caixa(bx0 as f32, by0 as f32, bx1 as f32, (by0 + cab) as f32, raio, 0x000000, 0.18);
        t.caixa(bx0 as f32, (by0 + cab) as f32 - raio, bx1 as f32, (by0 + cab) as f32, 0.0, fundo, opac);
        t.caixa(bx0 as f32, (by0 + cab) as f32 - raio, bx1 as f32, (by0 + cab) as f32, 0.0, 0x000000, 0.18);
        t.caixa(bx0 as f32, (by0 + cab) as f32, bx1 as f32, (by0 + cab + 1) as f32, 0.0, misturar(fundo, 0xffffff, 0.1), 1.0);
        let m = self.px(12.0);
        let av = self.px(34.0) as f32;
        let ur = RECT { left: bx0 + m - self.px(4.0), top: by0 + self.px(8.0), right: bx0 + self.px(200.0), bottom: by0 + cab - self.px(8.0) };
        let hu = self.h(Alvo::Usuario);
        if hu > 0.01 {
            t.caixa(ur.left as f32, ur.top as f32, ur.right as f32, ur.bottom as f32, self.px(6.0) as f32, hover_c, hu);
        }
        self.avatar(t, (bx0 + m) as f32, (by0 + cab / 2) as f32 - av / 2.0, av);
        t.texto(&self.usuario.clone(), self.fonte_tit, RECT { left: bx0 + m + av as i32 + self.px(10.0), top: ur.top, right: ur.right, bottom: ur.bottom }, 0, txt, 1.0);
        self.areas.push((Alvo::Usuario, ur));
        let caixa = RECT { left: bx0 + self.px(210.0), top: by0 + self.px(13.0), right: bx1 - m, bottom: by0 + cab - self.px(13.0) };
        self.caixa_busca(t, caixa, self.px(4.0) as f32, "Pesquisar...", false);
        // categorias
        let col = self.px(196.0);
        let ch = self.px(40.0);
        let mut y = by0 + cab + m;
        let pesquisando = !self.busca.is_empty();
        for (i, (nome, g)) in CATEGORIAS.iter().enumerate() {
            if i == 2 && self.recentes.is_empty() {
                continue;
            }
            let r = RECT { left: bx0 + m - self.px(4.0), top: y, right: bx0 + col, bottom: y + ch - self.px(2.0) };
            let atual = !pesquisando && self.categoria == i;
            let hv = self.h(Alvo::Categoria(i)).max(if atual { 1.0 } else { 0.0 });
            if hv > 0.01 {
                t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(4.0) as f32,
                        if atual { misturar(self.op.destaque, fundo, 0.6) } else { hover_c }, hv);
            }
            t.texto(g, self.glifos, RECT { left: r.left + self.px(8.0), top: r.top, right: r.left + self.px(34.0), bottom: r.bottom }, 1, if atual { txt } else { txt2 }, 1.0);
            t.texto(nome, self.fonte, RECT { left: r.left + self.px(44.0), top: r.top, right: r.right, bottom: r.bottom }, 0, txt, 1.0);
            self.areas.push((Alvo::Categoria(i), r));
            y += ch;
        }
        t.caixa((bx0 + col + m) as f32, (by0 + cab + m) as f32, (bx0 + col + m + 1) as f32, (by1 - m) as f32, 0.0, misturar(fundo, 0xffffff, 0.08), 1.0);
        self.lista_rolavel(t, by0 + cab + m, by1 - m, bx0 + col + 2 * m, bx1 - m - self.px(8.0), None);
    }

    fn alvo_em(&self, x: i32, y: i32) -> Option<Alvo> {
        self.areas.iter().rev().find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(a, _)| *a)
    }

    fn caminho_de(&self, alvo: Alvo) -> Option<(String, String)> {
        let a = match alvo {
            Alvo::Fixado(i) => self.fixados.get(i),
            Alvo::Recente(i) => self.recentes.get(i),
            Alvo::Lista(k) => self.vis.get(k),
            Alvo::Trilho(i) => return TRILHO.get(i).map(|t| (t.0.to_string(), t.1.to_string())),
            _ => None,
        };
        a.map(|a| (a.nome.clone(), a.caminho.clone()))
    }

    /// Um passo de animação; devolve true enquanto algo se mexe.
    fn passo(&mut self) -> (bool, bool) {
        let dt = self.ultimo_quadro.elapsed().as_secs_f32().clamp(0.001, 0.05);
        self.ultimo_quadro = Instant::now();
        let k = |base: f32| 1.0 - (1.0 - base).powf(dt / 0.0156);
        let janela = self.fechando.is_some() || self.abriu.elapsed().as_secs_f32() < 0.25;
        let mut falta = false;
        if (self.rolagem_alvo - self.rolagem).abs() > 0.5 {
            self.rolagem += (self.rolagem_alvo - self.rolagem) * k(0.28);
            falta = true;
        } else if self.rolagem != self.rolagem_alvo {
            self.rolagem = self.rolagem_alvo;
            falta = true;
        }
        let todos: Vec<Alvo> = self.areas.iter().map(|(a, _)| *a).collect();
        for a in todos {
            if !self.anim.iter().any(|(x, _)| *x == a) {
                self.anim.push((a, 0.0));
            }
        }
        let hover = self.hover;
        for (a, v) in self.anim.iter_mut() {
            let alvo = if hover == Some(*a) { 1.0 } else { 0.0 };
            if (alvo - *v).abs() > 0.02 {
                *v += (alvo - *v) * k(0.3);
                falta = true;
            } else if *v != alvo {
                *v = alvo;
                falta = true;
            }
        }
        (falta, janela)
    }

    /// Rola a lista até o item escolhido pelo teclado aparecer.
    fn mostrar_sel(&mut self) {
        let lh = self.lista_lh as f32;
        let y = self.sel as f32 * lh;
        let vis = (self.lista_alt as f32 - self.px(8.0) as f32).max(lh);
        if y < self.rolagem_alvo {
            self.rolagem_alvo = y;
        } else if y + lh > self.rolagem_alvo + vis {
            self.rolagem_alvo = y + lh - vis;
        }
    }
}

fn pesquisar_web(q: &str, motor: &str) {
    let codificado: String = q.trim().bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        b' ' => "+".into(),
        _ => format!("%{b:02X}"),
    }).collect();
    abrir(&format!("{}{codificado}", buscador(motor).1));
}

fn executar_energia(n: u8) {
    let rodar = |prog: &str, args: &str| unsafe {
        let p = w(prog);
        let a = w(args);
        ShellExecuteW(0, w("open").as_ptr(), p.as_ptr(), a.as_ptr(), std::ptr::null(), SW_HIDE);
    };
    match n {
        1 => unsafe { windows_sys::Win32::System::Shutdown::LockWorkStation(); },
        2 => rodar("rundll32.exe", "powrprof.dll,SetSuspendState 0,1,0"),
        3 => rodar("shutdown.exe", "/r /t 0"),
        4 => rodar("shutdown.exe", "/s /t 0"),
        _ => {}
    }
}

fn energia(hwnd: HWND) {
    use crate::contexto::Item as I;
    let itens = vec![I::novo(1, "Bloquear", "\u{E72E}"), I::novo(2, "Suspender", "\u{E708}"), I::separador(),
                     I::novo(3, "Reiniciar", "\u{E777}"), I::novo(4, "Desligar", "\u{E7E8}")];
    let r = crate::mostrar_menu(hwnd, itens);
    if r != 0 {
        fechar();
    }
    executar_energia(r as u8);
}

/// Guarda o app aberto pelo Iniciar na lista de recentes (só com a opção ligada).
fn lembrar_recente(caminho: &str) {
    let app = com(|m| m.op.mostrar_recentes && m.apps.iter().any(|a| a.caminho.eq_ignore_ascii_case(caminho))).unwrap_or(false);
    if !app {
        return;
    }
    let c = caminho.to_string();
    crate::com_app(|a| {
        a.cfg.menu_recentes.retain(|r| !r.eq_ignore_ascii_case(&c));
        a.cfg.menu_recentes.insert(0, c);
        a.cfg.menu_recentes.truncate(12);
        a.salvar_config();
    });
}

fn abrir_item(hwnd: HWND, alvo: Alvo) {
    let dados = com(|m| (m.caminho_de(alvo), m.busca.clone(), m.op.buscador.clone())).unwrap_or((None, String::new(), String::new()));
    match alvo {
        Alvo::Web => {
            fechar_animado(hwnd);
            pesquisar_web(&dados.1, &dados.2);
        }
        Alvo::Energia => energia(hwnd),
        Alvo::Usuario => {
            fechar_animado(hwnd);
            abrir("ms-settings:yourinfo");
        }
        Alvo::Categoria(i) => {
            com(|m| {
                m.categoria = i;
                m.filtrar();
                m.desenhar();
            });
        }
        _ => {
            if let Some((_, caminho)) = dados.0 {
                if !caminho.starts_with("orion:energia") {
                    com(|m| busca::lembrar_uso(&m.op.busca, &caminho));
                }
                fechar_animado(hwnd);
                if let Some(p) = caminho.strip_prefix("orion:config:") {
                    crate::pedir_ao_orion(p);
                } else if let Some(n) = caminho.strip_prefix("orion:energia:") {
                    executar_energia(n.parse().unwrap_or(0));
                } else {
                    lembrar_recente(&caminho);
                    abrir(&caminho);
                }
            }
        }
    }
}

fn salvar_fixados() {
    let lista = com(|m| m.fixados.iter().map(|a| a.caminho.clone()).collect::<Vec<_>>()).unwrap_or_default();
    crate::com_app(|a| {
        a.cfg.menu_fixados = lista;
        a.salvar_config();
    });
}

fn fixar_na_barra(caminho: &str) {
    if caminho.starts_with("orion:") {
        return;
    }
    crate::com_app(|a| {
        if !a.cfg.fixados.iter().any(|f| f.eq_ignore_ascii_case(caminho)) {
            a.cfg.fixados.push(caminho.to_string());
            a.salvar_config();
            a.montar();
            a.renderizar();
        }
    });
}

fn menu_contexto(hwnd: HWND, alvo: Alvo) {
    use crate::contexto::Item as I;
    let Some((nome, caminho)) = com(|m| m.caminho_de(alvo)).flatten() else { return };
    if caminho.starts_with("orion:") || matches!(alvo, Alvo::Trilho(_)) {
        return;
    }
    let fixado = matches!(alvo, Alvo::Fixado(_)) || com(|m| m.fixados.iter().any(|f| f.caminho.eq_ignore_ascii_case(&caminho))).unwrap_or(false);
    let mut itens = vec![I::novo(4, "Abrir", "\u{E8A7}"), I::separador(),
                         I::novo(1, if fixado { "Desafixar do Iniciar" } else { "Fixar no Iniciar" }, if fixado { "\u{E77A}" } else { "\u{E718}" }),
                         I::novo(2, "Fixar na barra de tarefas", "\u{E718}")];
    if let Alvo::Fixado(i) = alvo {
        itens.push(I::novo(5, "Mover para o começo", "\u{E70E}").perigoso_se(i == 0));
    }
    if matches!(alvo, Alvo::Recente(_)) {
        itens.push(I::novo(6, "Tirar dos recentes", "\u{E711}"));
    }
    if !caminho.starts_with("shell:") && !caminho.starts_with("ms-") && caminho.contains(":\\") {
        itens.push(I::separador());
        itens.push(I::novo(3, "Abrir o local do arquivo", "\u{E838}"));
    }
    let escolha = crate::mostrar_menu(hwnd, itens);
    if aberto() {
        unsafe { SetForegroundWindow(hwnd) }; // o Iniciar volta a ter o foco (clicar fora fecha de novo)
    }
    match escolha {
        4 => abrir_item(hwnd, alvo),
        1 => {
            com(|m| {
                if fixado {
                    m.fixados.retain(|f| !f.caminho.eq_ignore_ascii_case(&caminho));
                } else {
                    let a = m.apps.iter().find(|a| a.caminho.eq_ignore_ascii_case(&caminho)).cloned().unwrap_or_else(|| item(&nome, &caminho));
                    m.fixados.push(a);
                }
                if m.op.formato == "kde" && m.busca.is_empty() {
                    m.atualizar_vis();
                }
            });
            salvar_fixados();
            com(|m| m.desenhar());
        }
        2 => fixar_na_barra(&caminho),
        5 => {
            if let Alvo::Fixado(i) = alvo {
                com(|m| {
                    let a = m.fixados.remove(i);
                    m.fixados.insert(0, a);
                });
                salvar_fixados();
                com(|m| m.desenhar());
            }
        }
        6 => {
            com(|m| m.recentes.retain(|f| !f.caminho.eq_ignore_ascii_case(&caminho)));
            crate::com_app(|a| {
                a.cfg.menu_recentes.retain(|r| !r.eq_ignore_ascii_case(&caminho));
                a.salvar_config();
            });
            com(|m| {
                m.atualizar_vis();
                m.desenhar();
            });
        }
        3 => {
            let arg = w(&format!("/select,\"{}\"", caminho.trim_end_matches('\\')));
            unsafe { ShellExecuteW(0, w("open").as_ptr(), w("explorer.exe").as_ptr(), arg.as_ptr(), std::ptr::null(), SW_SHOWNORMAL) };
            fechar_animado(hwnd);
        }
        _ => {}
    }
}

trait Desliga {
    fn perigoso_se(self, nao: bool) -> Self;
}

impl Desliga for crate::contexto::Item {
    fn perigoso_se(mut self, nao: bool) -> Self {
        if nao {
            self.ativo = false;
        }
        self
    }
}

fn animar(hwnd: HWND) {
    let novo = com(|m| {
        let n = !m.animando;
        if n {
            m.animando = true;
            m.ultimo_quadro = Instant::now();
        }
        n
    }).unwrap_or(false);
    if novo {
        tela::quadros_ligar(hwnd); // só liga quando começa (antes cada movimento do mouse "zerava" o relógio)
    }
}

fn parar_animacao(hwnd: HWND) {
    com(|m| m.animando = false);
    tela::quadros_desligar(hwnd);
}

/// Se algo der errado aqui dentro, o erro é anotado e a barra continua viva (não fecha sozinha).
unsafe extern "system" fn proc_menu(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| proc_menu_dentro(hwnd, msg, wp, lp))) {
        Ok(r) => r,
        Err(_) => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Teclas da caixa de pesquisa (cursor, seleção, copiar/colar). Devolve true se cuidou da tecla.
fn tecla_texto(m: &mut Menu, vk: u16) -> bool {
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let n = m.busca.chars().count();
    match vk {
        VK_LEFT | VK_RIGHT => {
            let frente = vk == VK_RIGHT;
            let para = if ctrl {
                pular_palavra(&m.busca, m.cursor, frente)
            } else if let (Some((a, b)), false) = (m.selecao(), shift) {
                if frente { b } else { a } // sem Shift, com seleção: vai para a ponta dela
            } else if frente {
                (m.cursor + 1).min(n)
            } else {
                m.cursor.saturating_sub(1)
            };
            m.mover_cursor(para, shift);
        }
        VK_HOME => m.mover_cursor(0, shift),
        VK_END => m.mover_cursor(n, shift),
        0x41 if ctrl => {
            // Ctrl+A
            m.ancora = Some(0);
            m.cursor = n;
        }
        0x43 if ctrl => {
            // Ctrl+C: o selecionado (ou tudo, se nada estiver selecionado)
            let s = m.texto_selecionado();
            copiar_texto(if s.is_empty() { &m.busca } else { &s });
        }
        0x58 if ctrl => {
            // Ctrl+X
            let s = m.texto_selecionado();
            if s.is_empty() {
                copiar_texto(&m.busca);
                m.busca.clear();
                m.cursor = 0;
            } else {
                copiar_texto(&s);
                m.apagar_selecao();
            }
            m.mudou_busca();
        }
        0x56 if ctrl => {
            let s = colar_texto();
            if !s.is_empty() {
                m.inserir(&s);
            }
        }
        VK_BACK => {
            if !m.apagar_selecao() && m.cursor > 0 {
                let de = if ctrl { pular_palavra(&m.busca, m.cursor, false) } else { m.cursor - 1 };
                let (ba, bb) = (byte_de(&m.busca, de), byte_de(&m.busca, m.cursor));
                m.busca.replace_range(ba..bb, "");
                m.cursor = de;
            }
            m.mudou_busca();
        }
        VK_DELETE => {
            if !m.apagar_selecao() && m.cursor < n {
                let ate = if ctrl { pular_palavra(&m.busca, m.cursor, true) } else { m.cursor + 1 };
                let (ba, bb) = (byte_de(&m.busca, m.cursor), byte_de(&m.busca, ate));
                m.busca.replace_range(ba..bb, "");
            }
            m.mudou_busca();
        }
        _ => return false,
    }
    m.cursor_t = Instant::now();
    m.desenhar();
    true
}

unsafe fn proc_menu_dentro(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == tela::WM_QUADRO {
        tela::quadro_recebido(hwnd);
        return proc_menu_dentro(hwnd, WM_TIMER, T_ANIM, 0);
    }
    let xy = || ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match msg {
        WM_TIMER if wp == T_ANIM => {
            // fechando: quando terminar a animação, destrói
            let acabou = com(|m| m.fechando.map(|f| f.elapsed().as_secs_f32() > 0.13).unwrap_or(false)).unwrap_or(false);
            if acabou {
                DestroyWindow(hwnd);
                return 0;
            }
            let seguir = com(|m| {
                let (conteudo, janela) = m.passo();
                if conteudo {
                    m.desenhar();
                } else if janela {
                    m.mover(); // só abrindo/fechando: não precisa redesenhar nada
                }
                conteudo || janela
            }).unwrap_or(false);
            if !seguir {
                parar_animacao(hwnd);
            }
            0
        }
        WM_LISTA => {
            com(|m| {
                if let Ok(g) = APPS.lock() {
                    m.apps = g.clone();
                }
                m.fixados = fixados_de(&Opcoes { fixados: m.fixados.iter().map(|a| a.caminho.clone()).collect(), ..m.op.clone() }, &m.apps);
                m.refazer_vis();
                m.pedir_arquivos();
                m.desenhar();
            });
            0
        }
        WM_ACHOU => {
            if let Some((texto, achados)) = busca::resposta() {
                com(|m| {
                    if texto == m.busca {
                        m.arqs = achados.into_iter().map(|a| (a.pontos, AppItem { dica: a.pasta, ..item(&a.nome, &a.caminho) })).collect();
                        m.arqs_de = texto;
                        m.refazer_vis();
                        m.desenhar();
                    }
                });
            }
            0
        }
        WM_ICONE => {
            com(|m| m.desenhar());
            0
        }
        WM_TIMER if wp == 2 => {
            // cursor piscando (só redesenha quando ele muda de estado)
            com(|m| m.desenhar());
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy();
            // arrastando um app: o "fantasma" segue o mouse
            let arr = com(|m| m.arrasto).flatten();
            if let Some((alvo, x0, y0, f)) = arr {
                if f == 0 && ((x - x0).abs() > 6 || (y - y0).abs() > 6) {
                    let dados = com(|m| {
                        let c = m.caminho_de(alvo).map(|x| x.1).unwrap_or_default();
                        let tam = m.px(32.0);
                        let ic = m.icone(&c, tam);
                        (tela::icone(ic, tam), tam, m.esc)
                    });
                    if let Some((Some(img), tam, esc)) = dados {
                        let fh = tela::fantasma(&img, tam, esc);
                        com(|m| m.arrasto = Some((alvo, x0, y0, fh)));
                    }
                } else if f != 0 {
                    tela::mover_fantasma(f);
                }
                return 0;
            }
            com(|m| {
                let n = m.alvo_em(x, y);
                if n != m.hover {
                    m.hover = n;
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                    // KDE: passar o mouse numa categoria já mostra ela
                    if let Some(Alvo::Categoria(i)) = n {
                        if m.categoria != i && m.busca.is_empty() {
                            m.categoria = i;
                            m.filtrar();
                            m.desenhar();
                        }
                    }
                }
            });
            animar(hwnd);
            0
        }
        0x02A3 => {
            com(|m| m.hover = None);
            animar(hwnd);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = xy();
            if let Some(a) = com(|m| m.alvo_em(x, y)).flatten() {
                let arrastavel = matches!(a, Alvo::Fixado(_) | Alvo::Lista(_) | Alvo::Recente(_))
                    && com(|m| m.caminho_de(a).map(|c| !c.1.starts_with("orion:")).unwrap_or(false)).unwrap_or(false);
                if arrastavel {
                    com(|m| m.arrasto = Some((a, x, y, 0)));
                    SetCapture(hwnd);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = xy();
            let arr = com(|m| m.arrasto.take()).flatten();
            ReleaseCapture();
            if let Some((alvo, _, _, f)) = arr {
                if f != 0 {
                    // soltou um app arrastado: em cima da barra = fixa na barra
                    DestroyWindow(f);
                    let mut p = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut p);
                    let barra = crate::com_app(|a| (a.rect_tela(), a.px(12))).unwrap_or((RECT { left: 0, top: 0, right: 0, bottom: 0 }, 0));
                    let (r, folga) = barra;
                    if p.x >= r.left && p.x < r.right && p.y >= r.top - folga && p.y < r.bottom + folga {
                        if let Some((_, c)) = com(|m| m.caminho_de(alvo)).flatten() {
                            fixar_na_barra(&c);
                        }
                    }
                    return 0;
                }
            }
            if let Some(a) = com(|m| m.alvo_em(x, y)).flatten() {
                abrir_item(hwnd, a);
            }
            0
        }
        WM_RBUTTONUP => {
            let (x, y) = xy();
            if let Some(a) = com(|m| m.alvo_em(x, y)).flatten() {
                menu_contexto(hwnd, a);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xffff) as i16 as i32;
            com(|m| m.rolagem_alvo = (m.rolagem_alvo - delta as f32 * m.px(40.0) as f32 / 120.0 * 2.5).clamp(0.0, m.max_rol));
            animar(hwnd);
            0
        }
        WM_CHAR => {
            let c = char::from_u32(wp as u32).unwrap_or('\0');
            if !c.is_control() {
                com(|m| {
                    m.inserir(&c.to_string());
                    m.desenhar();
                });
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wp as u16;
            if com(|m| tecla_texto(m, vk)).unwrap_or(false) {
                return 0;
            }
            match vk {
                VK_ESCAPE => {
                    let limpou = com(|m| {
                        if m.busca.is_empty() {
                            false
                        } else {
                            m.busca.clear();
                            m.cursor = 0;
                            m.ancora = None;
                            m.mudou_busca();
                            m.desenhar();
                            true
                        }
                    }).unwrap_or(false);
                    if !limpou {
                        fechar_animado(hwnd);
                    }
                }
                VK_DOWN | VK_UP | VK_TAB => {
                    com(|m| {
                        let total = m.total_lista();
                        if total > 0 && m.teclado_na_lista() {
                            let desce = vk == VK_DOWN || (vk == VK_TAB && GetKeyState(VK_SHIFT as i32) >= 0);
                            m.sel = if desce { (m.sel + 1).min(total - 1) } else { m.sel.saturating_sub(1) };
                            m.mostrar_sel();
                        }
                    });
                    animar(hwnd);
                }
                VK_RETURN => {
                    let alvo = com(|m| {
                        if !m.teclado_na_lista() {
                            None
                        } else if m.sel < m.vis.len() {
                            Some(Alvo::Lista(m.sel))
                        } else if m.tem_web() {
                            Some(Alvo::Web)
                        } else {
                            None
                        }
                    }).flatten();
                    if let Some(a) = alvo {
                        abrir_item(hwnd, a);
                    }
                }
                _ => {}
            }
            0
        }
        WM_ACTIVATE => {
            // perdeu o foco para o nosso próprio menu do botão direito: continua aberto
            let para_menu = {
                let mut b = [0u16; 32];
                let n = GetClassNameW(lp as HWND, b.as_mut_ptr(), 32);
                String::from_utf16_lossy(&b[..n.max(0) as usize]) == "OrionContexto"
            };
            if (wp & 0xffff) == 0 && !para_menu && com(|m| m.arrasto.is_none()).unwrap_or(true) {
                fechar_animado(hwnd);
            }
            if (wp & 0xffff) != 0 {
                SetFocus(hwnd);
            }
            0
        }
        WM_DESTROY => {
            busca::JANELA.store(0, Ordering::SeqCst);
            parar_animacao(hwnd);
            MENU.with(|c| {
                let Ok(mut g) = c.try_borrow_mut() else { return };
                if let Some(m) = g.take() {
                    for f in [m.fonte, m.fonte_peq, m.fonte_tit, m.fonte_busca, m.glifos] {
                        DeleteObject(f);
                    }
                    let _ = m.icones; // os ícones ficam guardados para a próxima vez
                    if let Some((_, _, _, f)) = m.arrasto {
                        if f != 0 {
                            DestroyWindow(f);
                        }
                    }
                }
            });
            FECHOU.with(|f| *f.borrow_mut() = Some(Instant::now()));
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn b(nome: &str, caminho: &str, alvo: &str) -> Bruto {
        Bruto { nome: nome.into(), caminho: caminho.into(), alvo: alvo.into() }
    }

    #[test]
    fn junta_sem_repetir() {
        let v = juntar([
            b("Bloco de Notas", "shell:AppsFolder\\Bloco", "c:\\windows\\notepad.exe|"),
            b("Steam", "shell:AppsFolder\\Steam", "c:\\steam\\steam.exe|"),
            b("Bloco de Notas", "C:\\Menu\\Notepad.lnk", "c:\\windows\\notepad.exe|"),
            b("Steam", "C:\\Users\\Public\\Desktop\\Steam.lnk", "d:\\outro\\steam.exe|"),
            b("CPUID HWMonitor", "C:\\Desktop\\CPUID HWMonitor.lnk", "c:\\hw\\hwmonitor.exe|"),
            b("HWMonitor", "C:\\Menu\\HWMonitor.lnk", "c:\\hw\\hwmonitor.exe|"),
            b("Firefox", "a", "c:\\ff\\firefox.exe|"),
            b("Navegação privativa do Firefox", "b", "c:\\ff\\firefox.exe|-private-window"),
            b("Sifu", "C:\\Desktop\\Sifu.url", "com.epicgames.launcher://apps/1"),
            b("Display Driver Uninstaller", "c", "c:\\ddu\\display driver uninstaller.exe|"),
            b("Samples", "c2", "c:\\sdk\\samples|"),
            b("Uninstall ShareX", "d", "c:\\sharex\\unins000.exe|"),
            b("Desinstalar o AIC", "e", ""),
            b("Ajuda do WinRAR", "f", "c:\\winrar\\winrar.chm|"),
            b("Node.js website", "g", "https://nodejs.org/"),
        ]);
        let nomes: Vec<&str> = v.iter().map(|a| a.nome.as_str()).collect();
        assert_eq!(nomes, ["Bloco de Notas", "CPUID HWMonitor", "Display Driver Uninstaller", "Firefox", "Navegação privativa do Firefox", "Sifu", "Steam"]);
        let acha = |q: &str| v.iter().find(|a| pontuar(&Consulta::nova(q), &a.chave, &a.extra, false).is_some()).map(|a| a.nome.as_str());
        assert_eq!(acha("notepad"), Some("Bloco de Notas"));
        assert_eq!(acha("hw monitor"), Some("CPUID HWMonitor"));
    }

    #[test]
    fn icone_por_tipo() {
        assert_eq!(chave_icone("D:\\a\\B.PDF").0, "tipo:.pdf");
        assert_eq!(chave_icone("D:\\a\\fotos\\").0, "tipo:pasta");
        assert_eq!(chave_icone("D:\\a\\x.exe").0, "D:\\a\\x.exe");
        assert_eq!(chave_icone("shell:AppsFolder\\x").0, "shell:AppsFolder\\x");
    }

    /// cargo test --release listar_apps -- --ignored --nocapture
    #[test]
    #[ignore]
    fn listar_apps() {
        crate::sistema::iniciar_com();
        let t = Instant::now();
        let v = ler_apps(&[]);
        println!("{} apps em {:?}", v.len(), t.elapsed());
        let t = Instant::now();
        let n = crate::shell::todos_os_apps().len();
        println!("AppsFolder de novo: {n} em {:?}", t.elapsed());
        let t = Instant::now();
        ler_apps(&[]);
        println!("tudo de novo: {:?}", t.elapsed());
        for a in &v {
            println!("{} [{}]", a.nome, a.extra);
        }
    }
}
