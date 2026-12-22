//! Barra de tarefas do Orion — leve, customizável, estilo Windows 10 (com preset Windows 11).
//! Opcional: só roda quando ligada nas Configurações do Orion. Se "substituir" estiver ligado,
//! esconde a barra do Windows enquanto estiver aberta e devolve ao fechar.
//!
//! Desenho em GDI com buffer duplo; só redesenha quando algo muda. A bolinha do Orion só anima
//! enquanto ele está ativo (o resto do tempo a barra fica parada, sem gastar CPU).
#![windows_subsystem = "windows"]

mod alternador;
mod areas;
mod bandeja;
mod busca;
mod calendario;
mod contexto;
mod menu;
mod painel;
mod shell;
mod sistema;
mod monitor;
mod memoria;
mod perfil;
mod monitor_painel;
mod musica;
mod notif;
mod notif_painel;
mod tela;
mod traynotify;
mod config;
mod janelas;
mod appbar;
mod maximizadas;
mod tela_cheia;
mod dock;
mod desenho;
mod acoes;
mod ganchos;

use serde::{Deserialize, Serialize};
use config::*;
use janelas::*;
use appbar::*;
use maximizadas::*;
use desenho::*;
use acoes::*;
use ganchos::*;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::time::{Instant, SystemTime};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASSE: &str = "OrionBarra";
const CLASSE_TOPO: &str = "OrionBarraTopo";
const T_OCULTAR: usize = 10;
/// Esta é a barra de cima do estilo Dock (o mesmo programa, aberto com --topo pelo dock).
static TOPO: AtomicBool = AtomicBool::new(false);

fn topo() -> bool {
    TOPO.load(Ordering::Relaxed)
}

/// Barra de outro monitor (aberta pela principal com --tela esquerda,cima,direita,baixo).
static TELA_EXTRA: std::sync::OnceLock<RECT> = std::sync::OnceLock::new();

fn extra() -> bool {
    TELA_EXTRA.get().is_some()
}

/// Retângulo do monitor desta barra: o de --tela, ou o principal.
pub(crate) fn tela_rect() -> RECT {
    TELA_EXTRA.get().copied().unwrap_or_else(|| unsafe {
        RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) }
    })
}

/// Lê "--tela l,t,r,b".
fn ler_tela(args: &[String]) -> Option<RECT> {
    let v: Vec<i32> = args.iter().position(|a| a == "--tela").and_then(|i| args.get(i + 1))?
        .split(',').filter_map(|n| n.trim().parse().ok()).collect();
    (v.len() == 4 && v[2] > v[0] && v[3] > v[1]).then(|| RECT { left: v[0], top: v[1], right: v[2], bottom: v[3] })
}
const WM_ORION_ESTADO: u32 = WM_APP + 1; // wParam = modo (0 dormindo, 1 ouvindo, 2 pensando, 3 falando), lParam = nível 0-100
const WM_ORION_FECHAR: u32 = WM_APP + 2;
const WM_APPBAR: u32 = WM_APP + 3;
const WM_SAIU_MOUSE: u32 = 0x02A3; // WM_MOUSELEAVE
const T_RELOGIO: usize = 1;
const T_JANELAS: usize = 3;
const T_CONFIG: usize = 4;
const T_UI: usize = 5;
const T_TELA: usize = 6;
const T_ORB: usize = 7;
const T_REPOSICIONAR: usize = 8;
const T_AREA: usize = 9;
const WM_REDESENHAR: u32 = WM_APP + 5;
const WM_ABRIR_MENU: u32 = WM_APP + 4;


/// "15:45|08/12/2026" (a barra separa hora e data pelo "|"), com as opções de 12 h, segundos e dia da semana.
fn texto_do_relogio(st: &SYSTEMTIME, segundos: bool, doze: bool, dia_semana: bool) -> String {
    let (h, sufixo) = if doze {
        let h12 = if st.wHour % 12 == 0 { 12 } else { st.wHour % 12 };
        (format!("{h12}"), if st.wHour < 12 { " AM" } else { " PM" })
    } else {
        (format!("{:02}", st.wHour), "")
    };
    let hora = if segundos { format!("{h}:{:02}:{:02}{sufixo}", st.wMinute, st.wSecond) } else { format!("{h}:{:02}{sufixo}", st.wMinute) };
    let mut data = format!("{:02}/{:02}/{}", st.wDay, st.wMonth, st.wYear);
    if dia_semana {
        const DIAS: [&str; 7] = ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."];
        let d = calendario::dia_da_semana(st.wYear as i32, st.wMonth as i32, st.wDay as i32);
        data = format!("{} {data}", DIAS[d as usize]);
    }
    format!("{hora}|{data}")
}

// ---------------------------------------------------------------- estado
#[derive(Clone, Copy, PartialEq)]
enum Alvo {
    Iniciar,
    Orion,
    Janela(isize),
    Fixado(usize),
    Relogio,
    AreaDeTrabalho,
    Bandeja,
    Setinha,
    Tray(usize), // ícone de app em segundo plano fixado direto na barra
    Titulo,      // barra de cima do estilo Dock: nome do app em foco
    Notif,       // sino das notificações
    Musica(Option<musica::Botao>), // plugin Música: os botões, ou None = capa e título
    Monitor,     // barra de cima do estilo Dock: uso de CPU, memória, GPU e disco
}

/// Estado das animações de cada botão (a posição desliza, o fundo acende aos poucos...).
#[derive(Clone, Copy)]
struct Anim {
    x: f32,
    larg: f32,
    hover: f32,
    ativo: f32,
    aparecer: f32,
    press: f32,
    zoom: f32, // dock do estilo Dock: 1 = normal
}

struct Arrasto {
    chave: String,
    ofs: i32,
    inicio: i32,
    x: i32,
    ativo: bool,
}

struct Botao {
    chave: String,
    alvo: Alvo,
    rc: RECT,
    icone: HICON,
    rotulo: String,
    ativo: bool,     // janela em primeiro plano
    aberto: bool,    // programa aberto (fixado que está rodando)
    grupo: Vec<isize>, // todas as janelas do app, quando o botão é de um app
}

struct Janela {
    hwnd: HWND,
    titulo: String,
    exe: String,
    app: String, // o que agrupa: identidade do app no Windows ou o caminho do programa sem a versão
}

/// Cópia do ícone de uma janela (`origem` = o do app, para saber se ele trocou).
struct Guardado {
    h: HICON,
    origem: HICON,
    vezes: u32, // tentativas sem achar ícone nenhum
    quando: Instant,
}

struct App {
    hwnd: HWND,
    cfg: Config,
    cfg_caminho: PathBuf,
    cfg_mtime: Option<SystemTime>,
    escala: f32,
    janelas: Vec<Janela>,
    botoes: Vec<Botao>,
    hover: Option<Alvo>,
    rastreando_mouse: bool,
    icones: HashMap<isize, Guardado>,
    icones_exe: HashMap<String, HICON>,
    orion_modo: u32,
    orion_nivel: f32,
    orion_suave: f32,
    inicio: Instant,
    fonte: HFONT,
    fonte_peq: HFONT,
    escondeu_windows: bool,
    escondida_tela_cheia: bool,
    estado_windows_autohide: Option<usize>,
    appbar: bool,
    ultimo_relogio: String,
    anim: HashMap<String, Anim>,
    ordem: Vec<String>,
    arrasto: Option<Arrasto>,
    pressionado: Option<String>,
    animando: bool,
    vol: (f32, bool),
    rede: sistema::Rede,
    bat: Option<(u8, bool)>,
    ciclo: u32,
    fonte_icones: HFONT,
    face_icones: String,
    tela: Option<tela::Tela>,
    fonte_peq_ic: HFONT,
    ultimo_quadro: Instant,
    arrasto_fora: bool,
    ultimo_appbar: Option<(i32, i32, i32, i32)>,
    area_antes: Option<(i32, i32, i32, i32)>,
    tentativas_area: u32,
    ultima_janela: Option<(i32, i32, i32, i32)>,
    ultimo_vidro: Option<(bool, bool, i32, i32, i32)>,
    orb_fundo: Option<(RECT, Vec<u32>, f32, f32)>, // área, o que tem atrás, centro y, tamanho
    destaque_win: u32,
    pos_janela: (i32, i32),
    cru: Config,                  // como está no arquivo (sem os ajustes do estilo Dock)
    extra: i32,                   // dock: faixa transparente em cima, para os ícones crescerem
    margem_dock: i32,             // dock: espaço livre embaixo dele (fica dentro da janela)
    mouse_x: Option<i32>,
    dock_mostrar: bool,
    descida: f32,                 // dock escondido: 0 = à vista, 1 = fora da tela
    titulo_app: String,
    nomes_apps: HashMap<String, String>,
    fonte_titulo: HFONT,
    fonte_musica: HFONT,          // símbolos de tocar, pausar, voltar e passar
    fonte_selo: HFONT,            // número do sino
    filho: Option<std::process::Child>, // a barra de cima (só no dock do estilo Dock)
    filho_vezes: u32,
    uso: monitor::Uso,            // último uso do sistema mostrado na barra de cima
    dock_livre: bool,             // nenhuma janela em cima do dock: com "ocultar", ele fica à vista
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}



impl App {
    fn arquivo_estado(&self) -> PathBuf {
        self.cfg_caminho.with_file_name("barra_windows_antes.txt")
    }


    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.escala).round() as i32
    }


    fn destaque(&self) -> u32 {
        if self.cfg.usar_destaque_windows { self.destaque_win } else { cor(&self.cfg.cor_destaque, 0xffcd60) }
    }

    fn rect_tela(&self) -> RECT {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(self.hwnd, &mut r) };
        r
    }

    fn cores_painel(&self) -> painel::Cores {
        painel::Cores { fundo: cor(&self.cfg.cor_fundo, 0x101010), destaque: self.destaque(),
                        texto: cor(&self.cfg.cor_texto, 0xffffff), cantos: self.cfg.cantos }
    }

    fn opcoes_busca(&self) -> busca::Opcoes {
        let c = &self.cfg;
        busca::Opcoes { arquivos: c.busca_arquivos, pastas: c.busca_pastas.clone(), aprender: c.busca_aprender,
                        niveis: if c.busca_subpastas { c.busca_niveis.clamp(1, 3) } else { 0 },
                        arq_usos: self.cfg_caminho.with_file_name("iniciar_usos.json") }
    }

    fn opcoes_menu(&self) -> menu::Opcoes {
        menu::Opcoes { fundo: cor(&self.cfg.cor_fundo, 0x101010), destaque: self.destaque(),
                       texto: cor(&self.cfg.cor_texto, 0xffffff), largura: self.cfg.menu_largura,
                       altura: self.cfg.menu_altura, colunas: self.cfg.menu_colunas,
                       centro: self.cfg.menu_posicao == "centro" || (self.cfg.menu_posicao.is_empty() && self.cfg.alinhamento == "centro"),
                       fixados: self.cfg.menu_fixados.clone(), mostrar_todos: self.cfg.menu_mostrar_todos,
                       cantos_menu: self.cfg.menu_cantos, opacidade: self.cfg.menu_opacidade, pesquisa_web: self.cfg.menu_pesquisa_web,
                       formato: self.cfg.menu_formato.clone(), buscador: self.cfg.menu_buscador.clone(),
                       pesquisa_config: self.cfg.menu_pesquisa_config, mostrar_recentes: self.cfg.menu_mostrar_recentes,
                       recentes: self.cfg.menu_recentes.clone(), busca: self.opcoes_busca() }
    }

    fn salvar_ordem_fixados(&mut self) {
        // a ordem dos fixados segue a ordem que você arrastou
        let mut novos: Vec<String> = vec![];
        for k in &self.ordem {
            if let Some(p) = k.strip_prefix("f:") {
                if let Some(orig) = self.cfg.fixados.iter().find(|f| f.to_lowercase() == p) {
                    novos.push(orig.clone());
                }
            }
        }
        if novos.len() == self.cfg.fixados.len() && novos != self.cfg.fixados {
            self.cfg.fixados = novos;
            self.salvar_config();
        }
    }

    /// Uso do sistema aparece em qualquer barra com lado direito (no dock do estilo Dock não: lá fica na de cima).
    pub(crate) fn monitor_ligado(&self) -> bool {
        !self.dock() && !self.cfg.topo_monitor.is_empty()
    }

    /// "CPU 12%   Memória 48%   GPU 30%   Disco 61%" (na ordem escolhida).
    fn texto_monitor(&self) -> String {
        if !self.monitor_ligado() {
            return String::new();
        }
        let u = self.uso;
        let partes: Vec<String> = self.cfg.topo_monitor.iter().filter_map(|k| {
            let (nome, v) = match k.as_str() {
                "cpu" => ("CPU", u.cpu),
                "memoria" => ("Memória", u.memoria),
                "gpu" => ("GPU", u.gpu),
                "disco" => ("Disco", u.disco),
                _ => return None,
            };
            Some(format!("{nome} {}", v.map(|v| format!("{v}%")).unwrap_or_else(|| "–".into())))
        }).collect();
        partes.join("   ")
    }

    fn altura(&self) -> i32 {
        self.px(self.cfg.altura.clamp(28, 72))
    }




    fn criar_fontes(&mut self) {
        unsafe {
            if self.fonte != 0 {
                DeleteObject(self.fonte);
                DeleteObject(self.fonte_peq);
            }
            carregar_fontes();
            let face = face_texto(&self.cfg.fonte);
            definir_fonte_ui(&face);
            definir_paineis(self.cfg.efeito_vidro, self.cfg.menu_opacidade);
            let nome = w(&face);
            self.fonte = CreateFontW(-self.px(12), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, nome.as_ptr());
            self.fonte_peq = CreateFontW(-self.px(11), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, nome.as_ptr());
            if self.fonte_icones != 0 {
                DeleteObject(self.fonte_icones);
            }
            self.face_icones = face_icones();
            let f = w(&self.face_icones);
            if self.fonte_peq_ic != 0 {
                DeleteObject(self.fonte_peq_ic);
            }
            self.fonte_peq_ic = CreateFontW(-self.px(11), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, f.as_ptr());
            self.fonte_icones = CreateFontW(-self.px(15), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, f.as_ptr());
            if self.fonte_titulo != 0 {
                DeleteObject(self.fonte_titulo);
            }
            if self.fonte_musica != 0 {
                DeleteObject(self.fonte_musica);
            }
            self.fonte_musica = CreateFontW(-self.px(13), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, f.as_ptr());
            if self.fonte_selo != 0 {
                DeleteObject(self.fonte_selo);
            }
            self.fonte_selo = CreateFontW(-self.px(9), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, nome.as_ptr());
            self.fonte_titulo = CreateFontW(-self.px(12), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, nome.as_ptr());
            tela::limpar_textos();
        }
    }

    // ---- monta a lista de botões e onde cada um fica
    // A ordem é fixa: cada app fica onde apareceu (e onde você arrastar), igual à barra do Windows.
    fn montar(&mut self) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(self.hwnd, &mut rc) };
        if self.lado_dock() != 0 {
            rc.right = rc.bottom; // dock em pé: o comprimento é a altura da janela (senão os apps não cabem)
        }
        let h = self.altura();
        let win11 = self.cfg.estilo == "win11";
        let larg_icone = if self.dock() {
            self.px(self.cfg.tamanho_icone.clamp(16, 48) + 14)
        } else if topo() {
            self.px(40)
        } else {
            self.px(if win11 { 44 } else { 48 })
        };
        let larg_rot = self.px(self.cfg.largura_botao.clamp(90, 320));
        let fg = unsafe { GetForegroundWindow() };
        let novo = |chave: String, alvo, icone, rotulo: String, ativo, aberto| Botao { chave, alvo, rc: RECT { left: 0, top: 0, right: 0, bottom: h }, icone, rotulo, ativo, aberto, grupo: vec![] };
        let mut fixos: Vec<Botao> = vec![];
        if self.cfg.botao_iniciar {
            fixos.push(novo("iniciar".into(), Alvo::Iniciar, 0, String::new(), menu::aberto() && !topo(), false));
        }
        if self.cfg.orion_na_barra {
            fixos.push(novo("orion".into(), Alvo::Orion, 0, "Mintaka".into(), self.orion_modo != 0, false));
        }
        // apps: fixados (que viram o botão da janela quando o programa abre) + janelas abertas
        let mut apps: Vec<Botao> = vec![];
        let mut usados: Vec<isize> = vec![];
        // a barra de cima não mostra apps (eles ficam no dock)
        let fixados = if topo() { vec![] } else { self.cfg.fixados.clone() };
        // com os nomes ao lado cada janela tem o seu botão; sem eles, um botão por app (como no Windows)
        let agrupar = self.cfg.agrupar && !self.cfg.mostrar_rotulos;
        let livres: Vec<(HWND, String, String, String)> = if topo() { vec![] } else {
            self.janelas.iter().map(|j| (j.hwnd, j.titulo.clone(), j.exe.clone(), j.app.clone())).collect()
        };
        let do_grupo = |k: usize, usados: &Vec<isize>| -> Vec<usize> {
            if !agrupar {
                return vec![k];
            }
            (0..livres.len()).filter(|&i| livres[i].3 == livres[k].3 && !usados.contains(&livres[i].0)).collect()
        };
        let mut do_app = |s: &mut App, chave: String, g: Vec<usize>, usados: &mut Vec<isize>| {
            // o botão representa a janela em foco, ou a primeira
            let k = g.iter().copied().find(|&i| livres[i].0 == fg).unwrap_or(g[0]);
            let (jh, titulo, exe, app) = &livres[k];
            let ic = s.icone(*jh, exe, app);
            let mut b = novo(chave, Alvo::Janela(*jh), ic, titulo.clone(), *jh == fg, true);
            b.grupo = g.iter().map(|&i| livres[i].0).collect();
            usados.extend(&b.grupo);
            apps.push(b);
        };
        let mut fechados: Vec<(String, usize)> = vec![];
        for (i, caminho) in fixados.iter().enumerate() {
            let alvo_exe = caminho.to_lowercase();
            let (chave, base) = (format!("f:{alvo_exe}"), sem_versao(&alvo_exe));
            match (0..livres.len()).find(|&k| !livres[k].2.is_empty() && sem_versao(&livres[k].2) == base && !usados.contains(&livres[k].0)) {
                Some(k) => do_app(self, chave, do_grupo(k, &usados), &mut usados),
                None => fechados.push((chave, i)),
            }
        }
        for k in 0..livres.len() {
            if !usados.contains(&livres[k].0) {
                let chave = if agrupar { format!("a:{}", livres[k].3) } else { format!("j:{}", livres[k].0) };
                do_app(self, chave, do_grupo(k, &usados), &mut usados);
            }
        }
        for (chave, i) in fechados {
            let ic = self.icone_exe(&fixados[i]);
            apps.push(novo(chave, Alvo::Fixado(i), ic, nome_do_exe(&fixados[i]), false, false));
        }
        // primeira vez: os fixados ficam na ordem deles, abertos ou não
        apps.sort_by_key(|b| fixados.iter().position(|f| b.chave.strip_prefix("f:") == Some(f.to_lowercase().as_str())).unwrap_or(usize::MAX));
        let presentes: Vec<String> = apps.iter().map(|b| b.chave.clone()).collect();
        self.ordem.retain(|k| presentes.contains(k));
        for k in &presentes {
            if !self.ordem.contains(k) {
                self.ordem.push(k.clone()); // app novo entra no fim (não "pula" para a frente)
            }
        }
        let pos = |k: &str, ordem: &Vec<String>| ordem.iter().position(|o| o == k).unwrap_or(usize::MAX);
        apps.sort_by_key(|b| pos(&b.chave, &self.ordem));
        // GNOME: o botão de "mostrar aplicativos" fica no fim do dock
        let (mut esquerda, resto) = if self.dock() && self.gnome() { (apps, fixos) } else { (fixos, apps) };
        esquerda.extend(resto);
        if topo() && self.cfg.topo_mostrar_app {
            self.atualizar_titulo(fg);
            let (lt, _) = tela::medir(&self.titulo_app, self.fonte_titulo);
            let mut b = novo("titulo".into(), Alvo::Titulo, 0, self.titulo_app.clone(), false, false);
            b.rc.right = lt + self.px(20);
            esquerda.push(b);
        }
        // dock sem a barra de cima: a música e o sino ficam no fim do dock
        let pecas = self.pecas_musica();
        if self.dock() {
            for (chave, alvo, l) in &pecas {
                let mut b = novo(chave.to_string(), *alvo, 0, String::new(), false, false);
                b.rc.right = *l;
                esquerda.push(b);
            }
        }
        let sino = self.tem_sino();
        if sino && self.dock() {
            esquerda.push(novo("notif".into(), Alvo::Notif, 0, String::new(), notif_painel::aberto(), false));
        }
        let mut total = 0;
        for b in esquerda.iter_mut() {
            let larg = match b.alvo {
                Alvo::Titulo | Alvo::Musica(_) => b.rc.right,
                Alvo::Iniciar if topo() && self.gnome() => tela::medir("Atividades", self.fonte_titulo).0 + self.px(24),
                Alvo::Iniciar | Alvo::Orion => larg_icone,
                Alvo::Janela(_) if self.cfg.mostrar_rotulos => larg_rot,
                _ => larg_icone,
            };
            b.rc.right = larg;
            total += larg;
        }
        // lado direito: ícones de internet/som/bateria, relógio e "mostrar área de trabalho"
        let mut direita: Vec<Botao> = vec![];
        let larg_area = if self.cfg.mostrar_area_de_trabalho { self.px(if win11 { 12 } else { 8 }) } else { 0 };
        let larg_relogio = if !self.cfg.mostrar_relogio {
            0
        } else if topo() {
            tela::medir(&self.texto_relogio_linha(), self.fonte).0 + self.px(20)
        } else {
            self.px(if self.cfg.mostrar_segundos { 92 } else { 80 })
        };
        let n_band = if self.bat.is_some() { 3 } else { 2 };
        let larg_band = if self.cfg.mostrar_bandeja { self.px(24 * n_band + 16) } else { 0 };
        let mut x = rc.right - larg_area;
        let caixa = |chave: &str, alvo, l, r| Botao { chave: chave.into(), alvo, rc: RECT { left: l, top: 0, right: r, bottom: h }, icone: 0, rotulo: String::new(), ativo: false, aberto: false, grupo: vec![] };
        if larg_area > 0 {
            direita.push(caixa("area", Alvo::AreaDeTrabalho, x, rc.right));
        }
        if sino && !self.dock() {
            let l = self.px(36);
            let mut b = caixa("notif", Alvo::Notif, x - l, x);
            b.ativo = notif_painel::aberto();
            direita.push(b);
            x -= l;
        }
        if larg_relogio > 0 && topo() && self.gnome() {
            // GNOME: relógio no meio da barra de cima
            let l = (rc.right - larg_relogio) / 2;
            let mut b = caixa("relogio", Alvo::Relogio, l, l + larg_relogio);
            b.ativo = calendario::aberto();
            direita.push(b);
        } else if larg_relogio > 0 {
            let mut b = caixa("relogio", Alvo::Relogio, x - larg_relogio, x);
            b.ativo = calendario::aberto();
            direita.push(b);
            x -= larg_relogio;
        }
        let texto_monitor = self.texto_monitor();
        if !texto_monitor.is_empty() {
            let l = tela::medir(&texto_monitor, self.fonte).0 + self.px(20);
            direita.push(caixa("monitor", Alvo::Monitor, x - l, x));
            x -= l;
        }
        if larg_band > 0 {
            let mut b = caixa("bandeja", Alvo::Bandeja, x - larg_band, x);
            b.ativo = painel::aberto();
            direita.push(b);
            x -= larg_band;
        }
        if self.cfg.mostrar_setinha && bandeja::ativa() {
            // ícones que você arrastou da setinha para a barra
            let l = self.px(if win11 { 26 } else { 24 });
            let fixos = self.cfg.bandeja_fixos.clone();
            for (i, k) in fixos.iter().enumerate().rev() {
                if let Some((h, dica)) = bandeja::icone_de(k) {
                    let mut b = caixa(&format!("t:{k}"), Alvo::Tray(i), x - l, x);
                    b.icone = h;
                    b.rotulo = dica;
                    direita.push(b);
                    x -= l;
                }
            }
            let l = self.px(if win11 { 28 } else { 24 });
            let mut b = caixa("setinha", Alvo::Setinha, x - l, x);
            b.ativo = bandeja::aberto();
            direita.push(b);
            x -= l;
        }
        if !self.dock() {
            for (chave, alvo, l) in pecas.iter().rev() {
                direita.push(caixa(chave, *alvo, x - l, x));
                x -= l;
            }
        }
        let limite = if topo() && self.gnome() && larg_relogio > 0 { (rc.right - larg_relogio) / 2 - self.px(8) } else { x - self.px(8) };
        // no centro; se o lado direito (música, monitor) chega lá, recua só o que falta
        let mut cx = if self.cfg.alinhamento == "centro" { ((rc.right - total) / 2).min(limite - total).max(0) } else { 0 };
        for b in esquerda.iter_mut() {
            let larg = b.rc.right;
            let larg = if cx + larg > limite { (limite - cx).max(0) } else { larg };
            b.rc.left = cx;
            b.rc.right = cx + larg;
            cx += larg;
        }
        esquerda.retain(|b| b.rc.right > b.rc.left + self.px(10));
        esquerda.extend(direita);
        // animações: quem é novo aparece subindo; quem mudou de lugar desliza até lá
        let primeira = self.anim.is_empty();
        let chaves: Vec<String> = esquerda.iter().map(|b| b.chave.clone()).collect();
        self.anim.retain(|k, _| chaves.contains(k));
        for b in &esquerda {
            let app = matches!(b.alvo, Alvo::Janela(_) | Alvo::Fixado(_));
            self.anim.entry(b.chave.clone()).or_insert(Anim {
                x: b.rc.left as f32,
                larg: (b.rc.right - b.rc.left) as f32,
                hover: 0.0,
                ativo: if b.ativo { 1.0 } else { 0.0 },
                aparecer: if primeira || !app || !self.cfg.animacoes { 1.0 } else { 0.0 },
                press: 0.0,
                zoom: 1.0,
            });
        }
        self.botoes = esquerda;
        self.conferir_dock_livre();
        self.pedir_animacao();
    }

    fn pedir_animacao(&mut self) {
        if !self.animando {
            self.animando = true;
            self.ultimo_quadro = Instant::now();
            tela::quadros_ligar(self.hwnd);
        }
    }

    /// Um passo de animação (60 por segundo, só enquanto algo está se mexendo). Devolve true se ainda falta.
    fn passo_animacao(&mut self) -> bool {
        let rapido = !self.cfg.animacoes;
        // anda conforme o tempo que passou de verdade (mesma velocidade mesmo se um quadro atrasar)
        let dt = self.ultimo_quadro.elapsed().as_secs_f32().clamp(0.001, 0.05);
        self.ultimo_quadro = Instant::now();
        let vel = self.cfg.velocidade_animacao.clamp(0.3, 3.0) * dt / 0.0156;
        let mut falta = false;
        let arrastando = self.arrasto.as_ref().filter(|a| a.ativo).map(|a| a.chave.clone());
        let dock = self.dock();
        let amp = if dock && self.cfg.mac_ampliar { self.cfg.mac_ampliacao.clamp(1.0, 2.2) } else { 1.0 };
        let raio_zoom = self.px(self.cfg.tamanho_icone.clamp(16, 48) + 14) as f32 * 1.7;
        let mx = if arrastando.is_some() { None } else { self.mouse_x };
        let mut aproxima = |v: &mut f32, alvo: f32, k: f32, tol: f32| {
            if rapido {
                *v = alvo;
                return;
            }
            let d = alvo - *v;
            if d.abs() < tol {
                *v = alvo;
            } else {
                *v += d * (1.0 - (1.0 - k).powf(vel));
                falta = true;
            }
        };
        for b in &self.botoes {
            if let Some(a) = self.anim.get_mut(&b.chave) {
                if arrastando.as_deref() != Some(b.chave.as_str()) {
                    aproxima(&mut a.x, b.rc.left as f32, 0.3, 0.5);
                }
                aproxima(&mut a.larg, (b.rc.right - b.rc.left) as f32, 0.3, 0.5);
                aproxima(&mut a.hover, if self.hover == Some(b.alvo) { 1.0 } else { 0.0 }, 0.25, 0.02);
                aproxima(&mut a.ativo, if b.ativo { 1.0 } else { 0.0 }, 0.22, 0.02);
                aproxima(&mut a.aparecer, 1.0, 0.16, 0.02);
                aproxima(&mut a.press, if self.pressionado.as_deref() == Some(b.chave.as_str()) { 1.0 } else { 0.0 }, 0.35, 0.02);
                // dock: cresce conforme a distância do mouse (curva suave, os vizinhos crescem um pouco também)
                let alvo_zoom = match mx {
                    _ if matches!(b.alvo, Alvo::Musica(_)) => 1.0, // o título largo não cresce
                    Some(m) if amp > 1.0 => {
                        let d = (m as f32 - (b.rc.left + b.rc.right) as f32 / 2.0) / raio_zoom;
                        1.0 + (amp - 1.0) * (-d * d).exp()
                    }
                    _ => 1.0,
                };
                aproxima(&mut a.zoom, alvo_zoom, 0.38, 0.003);
            }
        }
        let alvo_desc = if dock && self.cfg.dock_ocultar && !self.dock_mostrar && !self.dock_livre { 1.0 } else { 0.0 };
        aproxima(&mut self.descida, alvo_desc, 0.22, 0.004);
        falta || arrastando.is_some()
    }

    fn texto_relogio(&self) -> String {
        let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut st) };
        texto_do_relogio(&st, self.cfg.mostrar_segundos, self.cfg.relogio_12h, self.cfg.mostrar_dia_semana)
    }

    /// Barra de cima: data e hora numa linha só ("ter. 08/12/2026   15:45").
    fn texto_relogio_linha(&self) -> String {
        let rel = self.texto_relogio();
        let (hora, data) = rel.split_once('|').unwrap_or((rel.as_str(), ""));
        if self.cfg.mostrar_data { format!("{data}   {hora}") } else { hora.to_string() }
    }

    /// Nome do app em foco para a barra de cima (o nome de verdade do programa, ex.: "Google Chrome").
    fn atualizar_titulo(&mut self, fg: HWND) {
        if fg != 0 && fg != self.hwnd {
            let achada = self.janelas.iter().find(|j| j.hwnd == fg).map(|j| (j.exe.clone(), j.titulo.clone()));
            if let Some((exe, titulo)) = achada {
                self.titulo_app = if exe.is_empty() {
                    titulo
                } else {
                    self.nomes_apps.entry(exe.clone()).or_insert_with(|| descricao_do_exe(&exe).unwrap_or_else(|| nome_do_exe(&exe))).clone()
                };
            } else {
                let c = classe_janela(fg);
                if c == "Progman" || c == "WorkerW" {
                    self.titulo_app = "Área de trabalho".into();
                }
            }
        }
        if self.titulo_app.is_empty() {
            self.titulo_app = "Área de trabalho".into();
        }
    }



    fn fonte_peq_icones(&self) -> HFONT {
        self.fonte_peq_ic
    }

    fn indice_em(&self, x: i32, y: i32) -> Option<usize> {
        if self.dock() {
            // no dock só os ícones recebem o mouse (o resto é transparente): basta ver o x
            let xf = x as f32;
            return self.layout_dock().iter().position(|p| xf >= p.0 && xf < p.1);
        }
        self.botoes.iter().position(|b| x >= b.rc.left && x < b.rc.right && y >= b.rc.top && y < b.rc.bottom)
    }

    fn botao_em(&self, x: i32, y: i32) -> Option<Alvo> {
        self.indice_em(x, y).map(|i| self.botoes[i].alvo)
    }
}






/// Se algo der errado aqui dentro, o erro é anotado e a barra continua viva (não fecha sozinha).
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| wndproc_dentro(hwnd, msg, wp, lp))) {
        Ok(r) => r,
        Err(_) => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn wndproc_dentro(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == tela::WM_QUADRO {
        tela::quadro_recebido(hwnd);
        return wndproc_dentro(hwnd, WM_TIMER, T_UI, 0);
    }
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            BeginPaint(hwnd, &mut ps);
            EndPaint(hwnd, &ps);
            com_app(|a| a.renderizar());
            0
        }
        WM_REDESENHAR => {
            // vários pedidos seguidos viram um desenho só
            let mut m: MSG = std::mem::zeroed();
            while PeekMessageW(&mut m, hwnd, WM_REDESENHAR, WM_REDESENHAR, PM_REMOVE) != 0 {}
            com_app(|a| {
                a.montar();
                a.renderizar();
            });
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER => {
            match wp {
                T_RELOGIO => {
                    let mudou = com_app(|a| {
                        let r = a.texto_relogio();
                        let mut m = r != a.ultimo_relogio;
                        a.ultimo_relogio = r;
                        // som a cada 1 s, internet a cada 5 s, bateria a cada 30 s
                        a.ciclo = a.ciclo.wrapping_add(1);
                        if a.cfg.mostrar_bandeja {
                            if let Some(v) = sistema::volume() {
                                if v != a.vol {
                                    a.vol = v;
                                    m = true;
                                }
                            }
                            if a.ciclo % 5 == 1 {
                                let r = sistema::rede();
                                if r != a.rede {
                                    a.rede = r;
                                    m = true;
                                }
                            }
                            if a.ciclo % 30 == 1 {
                                let b = sistema::bateria();
                                if b != a.bat {
                                    let mudou_qtd = b.is_some() != a.bat.is_some();
                                    a.bat = b;
                                    if mudou_qtd {
                                        a.montar();
                                    }
                                    m = true;
                                }
                            }
                        }
                        if a.monitor_ligado() && a.ciclo % 2 == 0 {
                            let u = monitor::uso();
                            if u != a.uso {
                                let antes = a.texto_monitor();
                                a.uso = u;
                                if a.texto_monitor().len() != antes.len() {
                                    a.montar(); // a largura mudou (ex.: 9% -> 10%)
                                }
                                m = true;
                            }
                        }
                        // o Iniciar / painel fecharam? apaga o destaque do botão
                        let ini = a.botoes.iter().any(|b| (b.alvo == Alvo::Iniciar && b.ativo != (menu::aberto() && !topo())) || (b.alvo == Alvo::Bandeja && b.ativo != painel::aberto())
                                                         || (b.alvo == Alvo::Setinha && b.ativo != bandeja::aberto())
                                                         || (b.alvo == Alvo::Notif && b.ativo != notif_painel::aberto())
                                                         || (b.alvo == Alvo::Relogio && b.ativo != calendario::aberto()));
                        if a.ciclo % 5 == 0 {
                            bandeja::manter_na_frente();
                        }
                        if a.ciclo % 3 == 0 && !orion_vivo() {
                            // o Orion fechou (ou caiu): a barra fecha junto e a do Windows volta
                            PostMessageW(a.hwnd, WM_ORION_FECHAR, 0, 0);
                        }
                        if a.ciclo == 4 && bandeja::quantos() < 3 {
                            bandeja::pedir_icones(); // de novo, só se quase ninguém respondeu da primeira vez
                        }
                        if ini {
                            a.montar();
                        }
                        a.conferir_tela_cheia();
                        a.conferir_dock_livre();
                        if a.cfg.substituir_barra_windows && !extra() && !SEM_EXPLORER.load(Ordering::Relaxed) {
                            // o Windows às vezes mostra a barra dele de novo (ex.: depois de trocar de resolução)
                            let mut voltou = false;
                            for b in barras_windows() {
                                let mut r: RECT = std::mem::zeroed();
                                GetWindowRect(b, &mut r);
                                // visível E dentro da tela (com "ocultar automaticamente" ela fica fora)
                                if IsWindowVisible(b) != 0 && MonitorFromRect(&r, MONITOR_DEFAULTTONULL) != 0 && r.bottom - r.top > 4 {
                                    voltou = true;
                                }
                            }
                            if voltou && a.ciclo % 3 == 0 {
                                a.esconder_windows();
                            }
                        }
                        m
                    }).unwrap_or(false);
                    if mudou {
                        redesenhar(hwnd);
                    }
                }
                T_UI => {
                    let continuar = com_app(|a| {
                        let c = a.passo_animacao();
                        if !c {
                            a.animando = false;
                            tela::quadros_desligar(a.hwnd);
                        }
                        c
                    }).unwrap_or(false);
                    if !continuar {
                        KillTimer(hwnd, T_UI);
                    }
                    redesenhar(hwnd);
                }
                T_ORB => {
                    // a bolinha anima sozinha (30 quadros/s falando, ~20 quieta); só o pedaço dela é refeito
                    let (seguir, rapido) = com_app(|a| {
                        a.orion_suave += (a.orion_nivel - a.orion_suave) * 0.35;
                        let ativa = a.orion_modo != 0 || a.orion_suave > 0.01;
                        let seguir = a.cfg.orion_na_barra && (ativa || (a.cfg.orb_respirar && a.cfg.animacoes));
                        if seguir && !a.animando {
                            a.renderizar_orb();
                        }
                        (seguir, ativa)
                    }).unwrap_or((false, false));
                    if !seguir {
                        KillTimer(hwnd, T_ORB);
                    } else {
                        // dock ou barra escondidos: ninguém vê a bolinha, então só confere de vez em quando
                        let some = com_app(|a| a.orb_escondida()).unwrap_or(false);
                        SetTimer(hwnd, T_ORB, if some { 300 } else if rapido { 33 } else { 66 }, None);
                    }
                }
                T_AREA => {
                    com_app(|a| {
                        if let Some(livre) = a.area_antes {
                            encaixar_maximizadas(a.hwnd, livre);
                        }
                        a.tentativas_area += 1;
                        if a.tentativas_area >= 2 {
                            a.area_antes = None;
                            KillTimer(hwnd, T_AREA);
                        }
                    });
                }
                T_REPOSICIONAR => {
                    KillTimer(hwnd, T_REPOSICIONAR);
                    com_app(|a| {
                        let esc = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
                        if (esc - a.escala).abs() > 0.01 {
                            a.escala = esc;
                            a.criar_fontes();
                        }
                        a.posicionar();
                        a.montar();
                        a.renderizar();
                    });
                }
                T_OCULTAR => {
                    KillTimer(hwnd, T_OCULTAR);
                    com_app(|a| {
                        if menu::aberto() {
                            // a pesquisa ainda está aberta: o dock fica à vista e confere de novo depois
                            SetTimer(hwnd, T_OCULTAR, 800, None);
                        } else if a.mouse_x.is_none() && a.arrasto.is_none() && a.dock_mostrar {
                            a.dock_mostrar = false;
                            a.pedir_animacao();
                        }
                    });
                }
                T_TELA => {
                    KillTimer(hwnd, T_TELA);
                    com_app(|a| a.conferir_tela_cheia());
                }
                T_JANELAS => {
                    KillTimer(hwnd, T_JANELAS);
                    com_app(|a| {
                        a.atualizar_janelas();
                        a.montar();
                    });
                    redesenhar(hwnd);
                }
                T_CONFIG => {
                    let mudou = com_app(|a| {
                        a.cuidar_topo(); // a barra de cima caiu? abre de novo
                        a.cuidar_monitores();
                        let m = a.ler_config();
                        if m {
                            a.aplicar_config();
                        }
                        // de vez em quando confere a lista de janelas (rede de segurança dos eventos)
                        if a.atualizar_janelas() {
                            a.montar();
                            return true;
                        }
                        m
                    }).unwrap_or(false);
                    if mudou {
                        redesenhar(hwnd);
                    }
                }
                _ => {}
            }
            0
        }
        WM_MOUSEMOVE => {
            let x = (lp & 0xffff) as i16 as i32;
            let y = ((lp >> 16) & 0xffff) as i16 as i32;
            let (x, y) = com_app(|a| a.para_logico(x, y)).unwrap_or((x, y));
            com_app(|a| {
                if !a.rastreando_mouse {
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                    a.rastreando_mouse = true;
                }
                if a.dock() {
                    // a ampliação segue o mouse; mexeu no dock escondido: ele volta
                    if a.mouse_x != Some(x) {
                        a.mouse_x = Some(x);
                        if a.cfg.mac_ampliar {
                            a.pedir_animacao();
                        }
                    }
                    if !a.dock_mostrar {
                        a.dock_mostrar = true;
                        a.pedir_animacao();
                    }
                    KillTimer(hwnd, T_OCULTAR);
                }
                // arrastar um app: passa de 6 px e ele "solta" da barra e segue o mouse
                let limiar = a.px(6);
                let alt = a.altura();
                let mut reordenar = None;
                if let Some(arr) = a.arrasto.as_mut() {
                    arr.x = x;
                    let saiu = arr.chave.starts_with("t:") && (y < -limiar || y > alt + limiar);
                    if !arr.ativo && ((x - arr.inicio).abs() > limiar || saiu) {
                        arr.ativo = true;
                    }
                    if arr.ativo {
                        reordenar = Some((arr.chave.clone(), x - arr.ofs));
                    }
                }
                if let Some((chave, esq)) = reordenar {
                    a.pressionado = None;
                    a.arrasto_fora = y < -a.px(12) || y > a.altura() + a.px(12);
                    if chave.starts_with("t:") {
                        a.pedir_animacao();
                        return;
                    }
                    let larg = a.botoes.iter().find(|b| b.chave == chave).map(|b| b.rc.right - b.rc.left).unwrap_or(0);
                    let centro = esq + larg / 2;
                    let antes = a.botoes.iter().filter(|b| matches!(b.alvo, Alvo::Janela(_) | Alvo::Fixado(_)) && b.chave != chave && (b.rc.left + b.rc.right) / 2 < centro).count();
                    if let Some(i) = a.ordem.iter().position(|k| *k == chave) {
                        if i != antes {
                            let k = a.ordem.remove(i);
                            a.ordem.insert(antes.min(a.ordem.len()), k);
                            a.montar(); // os outros deslizam para abrir espaço
                        }
                    }
                    a.pedir_animacao();
                    return;
                }
                let novo = a.botao_em(x, y);
                if novo != a.hover {
                    a.hover = novo;
                    a.pedir_animacao();
                }
            });
            0
        }
        WM_SAIU_MOUSE => {
            com_app(|a| {
                a.hover = None;
                a.rastreando_mouse = false;
                a.mouse_x = None;
                if a.dock() && a.cfg.dock_ocultar {
                    SetTimer(hwnd, T_OCULTAR, 700, None);
                }
                a.pedir_animacao();
            });
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lp & 0xffff) as i16 as i32;
            let y = ((lp >> 16) & 0xffff) as i16 as i32;
            let (x, y) = com_app(|a| a.para_logico(x, y)).unwrap_or((x, y));
            com_app(|a| {
                if let Some(i) = a.indice_em(x, y) {
                    let esq = if a.dock() { a.layout_dock()[i].0 as i32 } else { a.botoes[i].rc.left };
                    let (chave, alvo) = (a.botoes[i].chave.clone(), a.botoes[i].alvo);
                    a.pressionado = Some(chave.clone());
                    if matches!(alvo, Alvo::Janela(_) | Alvo::Fixado(_) | Alvo::Tray(_)) {
                        a.arrasto = Some(Arrasto { chave, ofs: x - esq, inicio: x, x, ativo: false });
                        SetCapture(hwnd);
                    }
                    a.pedir_animacao();
                }
            });
            0
        }
        WM_LBUTTONUP => {
            let x = (lp & 0xffff) as i16 as i32;
            let y = ((lp >> 16) & 0xffff) as i16 as i32;
            let (x, y) = com_app(|a| a.para_logico(x, y)).unwrap_or((x, y));
            let (arrastou, alvo) = com_app(|a| {
                let arr = a.arrasto.take();
                a.pressionado = None;
                a.pedir_animacao();
                let arrastou = arr.as_ref().map(|r| r.ativo).unwrap_or(false);
                let fora = std::mem::replace(&mut a.arrasto_fora, false);
                if arrastou {
                    if let Some(k) = arr.as_ref().and_then(|r| r.chave.strip_prefix("t:")).map(String::from) {
                        if fora {
                            // tirou da barra: o ícone volta para a setinha
                            a.cfg.bandeja_fixos.retain(|x| *x != k);
                            a.salvar_config();
                        }
                    } else {
                        a.salvar_ordem_fixados();
                    }
                    a.montar();
                }
                (arrastou, a.botao_em(x, y))
            }).unwrap_or((false, None));
            ReleaseCapture();
            if !arrastou {
                if let Some(alvo) = alvo {
                    clique(hwnd, alvo);
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            com_app(|a| {
                if a.arrasto.take().map(|r| r.ativo).unwrap_or(false) {
                    a.montar();
                }
                a.pressionado = None;
                a.pedir_animacao();
            });
            0
        }
        WM_MOUSEWHEEL => {
            // rodinha em cima do som/internet: muda o volume
            let delta = ((wp >> 16) & 0xffff) as i16 as i32;
            let mut p = POINT { x: (lp & 0xffff) as i16 as i32, y: ((lp >> 16) & 0xffff) as i16 as i32 };
            ScreenToClient(hwnd, &mut p);
            let na_bandeja = com_app(|a| a.botao_em(p.x, p.y) == Some(Alvo::Bandeja)).unwrap_or(false);
            if !na_bandeja {
                // rodinha em cima dos apps: vai para a janela de cima / de baixo na ordem da barra
                let prox = com_app(|a| {
                    if !a.cfg.rodinha_troca_janela {
                        return None;
                    }
                    let hs: Vec<isize> = a.botoes.iter().filter_map(|b| if let Alvo::Janela(h) = b.alvo { Some(h) } else { None }).collect();
                    if hs.is_empty() {
                        return None;
                    }
                    let fg = GetForegroundWindow();
                    let i = hs.iter().position(|h| *h == fg).map(|i| i as i32).unwrap_or(-1);
                    let n = hs.len() as i32;
                    Some(hs[(i + if delta < 0 { 1 } else { -1 }).rem_euclid(n) as usize])
                }).flatten();
                if let Some(h) = prox {
                    ativar(h);
                }
            }
            if na_bandeja {
                if let Some((v, _)) = sistema::volume() {
                    let novo = (v + delta as f32 / 120.0 * 0.02).clamp(0.0, 1.0);
                    sistema::definir_volume(novo);
                    com_app(|a| a.vol = (novo, false));
                    redesenhar(hwnd);
                }
            }
            0
        }
        WM_MBUTTONUP => {
            // botão do meio numa janela da barra: fecha ela (igual ao Windows)
            let x = (lp & 0xffff) as i16 as i32;
            let y = ((lp >> 16) & 0xffff) as i16 as i32;
            let (x, y) = com_app(|a| a.para_logico(x, y)).unwrap_or((x, y));
            let alvo = com_app(|a| if a.cfg.clique_meio_fecha { a.botao_em(x, y) } else { None }).flatten();
            if let Some(Alvo::Janela(h)) = alvo {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            0
        }
        WM_RBUTTONUP => {
            let x = (lp & 0xffff) as i16 as i32;
            let y = ((lp >> 16) & 0xffff) as i16 as i32;
            let (x, y) = com_app(|a| a.para_logico(x, y)).unwrap_or((x, y));
            let alvo = com_app(|a| a.botao_em(x, y)).flatten();
            clique_direito(hwnd, alvo);
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT, // clicar na barra não rouba o foco da janela atual
        WM_ORION_ESTADO => {
            let iniciar = com_app(|a| {
                let antes = a.orion_modo;
                a.orion_modo = wp as u32;
                a.orion_nivel = (lp as f32 / 100.0).clamp(0.0, 1.0);
                antes == 0 && a.orion_modo != 0
            }).unwrap_or(false);
            if iniciar {
                SetTimer(hwnd, T_ORB, 33, None);
            }
            0
        }
        alternador::WM_ALTERNAR => {
            alternador::pedido(wp, lp);
            0
        }
        WM_EXPLORER => {
            if wp == 0 {
                bandeja::parar();
            } else {
                com_app(|a| a.explorer_voltou());
                if com_app(|a| a.cfg.mostrar_setinha).unwrap_or(false) && !extra() {
                    bandeja::iniciar(redesenhar_barra);
                }
            }
            0
        }
        WM_ABRIR_MENU => {
            abrir_menu_iniciar();
            0
        }
        notif::WM_NOTIF => {
            chegou_notificacao(hwnd);
            0
        }
        memoria::WM_MEMORIA => {
            avisar_memoria();
            0
        }
        WM_ORION_FECHAR => {
            DestroyWindow(hwnd);
            0
        }
        WM_SETTINGCHANGE if wp == 0x2F => 0, // SPI_SETWORKAREA: é a gente (ou o YASB) mudando a área: ignorar evita o "pisca-pisca"
        0x0320 | WM_SETTINGCHANGE => {
            // cor de destaque / tema mudou: só cores, sem mexer na posição
            let mudou = com_app(|a| {
                let n = destaque_do_windows();
                let m = n != a.destaque_win;
                a.destaque_win = n;
                m
            }).unwrap_or(false);
            if mudou {
                redesenhar(hwnd);
            }
            0
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            // tela mudou de verdade: reposiciona (uma vez só, depois que o Windows se acalmar)
            SetTimer(hwnd, T_REPOSICIONAR, 400, None);
            0
        }
        WM_APPBAR => {
            if wp as u32 == ABN_POSCHANGED {
                // outra barra (YASB, Windows...) mudou: confere daqui a pouco, e só mexe se precisar
                SetTimer(hwnd, T_REPOSICIONAR, 300, None);
            } else if wp as u32 == ABN_FULLSCREENAPP {
                // o próprio Windows avisa quando um app entra/sai de tela cheia
                com_app(|a| a.conferir_tela_cheia());
            }
            0
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION | WM_DESTROY => {
            bandeja::parar();
            painel::ao_fechar_barra();
            notif::avisos::ao_fechar();
            com_app(|a| {
                if let Some(mut f) = a.filho.take() {
                    dock::fechar_filho(&mut f);
                }
                a.devolver_windows();
                if a.appbar {
                    let mut d: APPBARDATA = std::mem::zeroed();
                    d.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
                    d.hWnd = hwnd;
                    SHAppBarMessage(ABM_REMOVE, &mut d);
                    a.appbar = false;
                }
            });
            if msg == WM_DESTROY {
                PostQuitMessage(0);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let args: Vec<String> = std::env::args().collect();
        // avisos do Windows de volta ao normal: o vigia (espera a barra acabar) e o RunOnce (faltou luz)
        if let Some(i) = args.iter().position(|a| a == "--vigia-avisos") {
            return notif::avisos::vigiar(args.get(i + 1).and_then(|p| p.parse().ok()).unwrap_or(0));
        }
        if args.iter().any(|a| a == "--devolver-avisos") {
            return notif::avisos::desfazer();
        }
        TOPO.store(args.iter().any(|a| a == "--topo"), Ordering::SeqCst);
        notif::avisos::DONO.store(!topo() && (!args.iter().any(|a| a == "--tela") || notif::avisos::testando()) && !notif::exemplo(), Ordering::SeqCst);
        if let Some(r) = ler_tela(&args) {
            let _ = TELA_EXTRA.set(r);
        }
        // uma barra só (e uma barra de cima só) por monitor
        let nome_mutex = format!("{}{}", if topo() { "OrionBarra_topo" } else { "OrionBarra_unica" },
                                 TELA_EXTRA.get().map(|r| format!("_{}_{}", r.left, r.top)).unwrap_or_default());
        let mutex = CreateMutexW(std::ptr::null(), 1, w(&nome_mutex).as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        // --restaurar: só devolve a barra do Windows (o Orion usa se algo der errado)
        if args.iter().any(|a| a == "--restaurar") {
            notif::avisos::desfazer();
            let cfg = args.iter().skip(1).find(|a| !a.starts_with("--")).map(PathBuf::from)
                .unwrap_or_else(|| std::env::current_exe().unwrap_or_default().with_file_name("barra.json"));
            let arq = cfg.with_file_name("barra_windows_antes.txt");
            if let Some(antes) = std::fs::read_to_string(&arq).ok().and_then(|t| t.trim().parse::<usize>().ok()) {
                estado_appbar_windows(Some(antes));
                let _ = std::fs::remove_file(&arq);
            }
            for b in barras_windows() {
                ShowWindow(b, SW_SHOWNA);
                SetWindowPos(b, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            CloseHandle(mutex);
            return;
        }
        let pai: u32 = args.iter().position(|a| a == "--pai").and_then(|i| args.get(i + 1)).and_then(|p| p.parse().ok()).unwrap_or(0);
        PAI.store(pai as isize, Ordering::SeqCst);
        {
            let log = std::env::current_exe().unwrap_or_default().with_file_name("barra_erro.log");
            std::panic::set_hook(Box::new(move |info| {
                let onde = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
                let msg = info.payload().downcast_ref::<&str>().map(|s| s.to_string())
                    .or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
                let mut st: SYSTEMTIME = std::mem::zeroed();
                GetLocalTime(&mut st);
                let linha = format!("{:02}/{:02} {:02}:{:02}:{:02}  {onde}  {msg}\n", st.wDay, st.wMonth, st.wHour, st.wMinute, st.wSecond);
                let _ = std::fs::OpenOptions::new().create(true).append(true).open(&log)
                    .and_then(|mut f| std::io::Write::write_all(&mut f, linha.as_bytes()));
            }));
        }
        let cfg_caminho = args.iter().skip(1).find(|a| !a.starts_with("--") && a.parse::<u32>().is_err()).map(PathBuf::from).unwrap_or_else(|| {
            std::env::current_exe().unwrap_or_default().with_file_name("barra.json")
        });
        let inst = GetModuleHandleW(std::ptr::null());
        // a das outras telas tem outro nome de classe: o Orion conversa só com a principal
        let classe = w(if topo() { CLASSE_TOPO } else if extra() { "OrionBarraExtra" } else { CLASSE });
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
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
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_NOACTIVATE,
            classe.as_ptr(),
            w("Barra do Mintaka").as_ptr(),
            WS_POPUP,
            0, 0, 100, 40, 0, 0, inst, std::ptr::null(),
        );
        if hwnd == 0 {
            return;
        }
        let mut app = App {
            hwnd,
            cfg: Config::default(),
            cfg_caminho,
            cfg_mtime: None,
            escala: GetDpiForWindow(hwnd).max(96) as f32 / 96.0,
            janelas: vec![],
            botoes: vec![],
            hover: None,
            rastreando_mouse: false,
            icones: HashMap::new(),
            icones_exe: HashMap::new(),
            orion_modo: 0,
            orion_nivel: 0.0,
            orion_suave: 0.0,
            inicio: Instant::now(),
            fonte: 0,
            fonte_peq: 0,
            escondeu_windows: false,
            escondida_tela_cheia: false,
            estado_windows_autohide: None,
            appbar: false,
            ultimo_relogio: String::new(),
            anim: HashMap::new(),
            ordem: vec![],
            arrasto: None,
            pressionado: None,
            animando: false,
            vol: (0.0, false),
            rede: sistema::Rede::default(),
            bat: None,
            ciclo: 0,
            fonte_icones: 0,
            face_icones: String::new(),
            tela: None,
            fonte_peq_ic: 0,
            ultimo_quadro: Instant::now(),
            arrasto_fora: false,
            ultimo_appbar: None,
            area_antes: None,
            tentativas_area: 0,
            ultima_janela: None,
            ultimo_vidro: None,
            orb_fundo: None,
            destaque_win: destaque_do_windows(),
            pos_janela: (0, 0),
            cru: Config::default(),
            extra: 0,
            margem_dock: 0,
            mouse_x: None,
            dock_mostrar: true,
            descida: 0.0,
            titulo_app: String::new(),
            nomes_apps: HashMap::new(),
            fonte_titulo: 0,
            fonte_selo: 0,
            fonte_musica: 0,
            filho: None,
            filho_vezes: 0,
            uso: monitor::Uso::default(),
            dock_livre: false,
        };
        sistema::iniciar_com();
        BARRA_HWND.store(hwnd, Ordering::SeqCst);
        app.ler_config();
        // apps e arquivos do Iniciar em segundo plano (a barra de cima e as dos outros monitores deixam para quando abrir)
        if !topo() && !extra() {
            menu::atualizar_lista(app.opcoes_busca());
        }
        app.vol = sistema::volume().unwrap_or((0.0, false));
        app.rede = sistema::rede();
        app.bat = sistema::bateria();
        if !extra() {
            app.ligar_gancho();
        }
        if notif::avisos::DONO.load(Ordering::SeqCst) && !app.cfg.notif_avisos {
            notif::avisos::desfazer(); // sobrou algo de uma queda
        }
        app.ligar_notificacoes();
        musica::ligar(hwnd, app.tem_musica());
        let setinha = app.cfg.mostrar_setinha && !extra();
        if app.cfg_mtime.is_none() {
            app.salvar_config(); // primeira vez: cria o arquivo com o padrão, para dar para editar
        }
        app.criar_fontes();
        if app.cfg.substituir_barra_windows && !extra() {
            app.esconder_windows();
        }
        app.posicionar();
        app.atualizar_janelas();
        app.montar();
        app.cuidar_topo();
        monitor::ligar(app.monitor_ligado());
        memoria::automatica(hwnd, &app.cfg);
        memoria::preparar();
        APP.with(|a| *a.borrow_mut() = Some(app));
        bandeja::ao_soltar(soltar_na_barra);
        if setinha {
            bandeja::iniciar(redesenhar_barra);
        }
        vigiar_explorer(hwnd);
        SetTimer(hwnd, T_ORB, 50, None);
        redesenhar(hwnd);
        // avisos do Windows quando janelas abrem, fecham, trocam de título ou de foco (sem ficar perguntando)
        let ganchos = [
            SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0, Some(evento_janelas), 0, 0, WINEVENT_OUTOFCONTEXT),
            SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, 0, Some(evento_janelas), 0, 0, WINEVENT_OUTOFCONTEXT),
            SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE, 0, Some(evento_janelas), 0, 0, WINEVENT_OUTOFCONTEXT),
            SetWinEventHook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, 0, Some(evento_janelas), 0, 0, WINEVENT_OUTOFCONTEXT),
            SetWinEventHook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, 0, Some(evento_janelas), 0, 0, WINEVENT_OUTOFCONTEXT),
            // janela em foco mudou de tamanho: vídeo/jogo entrando ou saindo da tela cheia (F, F11, duplo clique)
            SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, 0, Some(evento_janelas), 0, 0, WINEVENT_OUTOFCONTEXT),
        ];
        SetTimer(hwnd, T_RELOGIO, 1000, None);
        SetTimer(hwnd, T_CONFIG, 1500, None);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        com_app(|a| a.conferir_tela_cheia()); // abriu com um vídeo em tela cheia na frente: já some
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        for g in ganchos {
            if g != 0 {
                UnhookWinEvent(g);
            }
        }
        atualizar_gancho(false, false, false);
        CloseHandle(mutex);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn hora(h: u16, m: u16, s: u16) -> SYSTEMTIME {
        SYSTEMTIME { wYear: 2026, wMonth: 12, wDayOfWeek: 0, wDay: 8, wHour: h, wMinute: m, wSecond: s, wMilliseconds: 0 }
    }

    #[test]
    fn formatos_do_relogio() {
        assert_eq!(texto_do_relogio(&hora(15, 4, 9), false, false, false), "15:04|08/12/2026");
        assert_eq!(texto_do_relogio(&hora(15, 4, 9), true, false, false), "15:04:09|08/12/2026");
        assert_eq!(texto_do_relogio(&hora(15, 4, 9), false, true, false), "3:04 PM|08/12/2026");
        assert_eq!(texto_do_relogio(&hora(0, 30, 0), false, true, false), "12:30 AM|08/12/2026");
        assert_eq!(texto_do_relogio(&hora(12, 0, 0), false, true, true), "12:00 PM|ter. 08/12/2026");
    }
}
