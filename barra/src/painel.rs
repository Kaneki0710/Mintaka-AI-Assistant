//! Painel de configurações rápidas (igual ao do Windows 11), mas tudo funciona aqui mesmo,
//! sem abrir as Configurações do Windows: Wi-Fi (liga/desliga e escolhe a rede), Bluetooth,
//! microfone, luz noturna, economia de energia, Orion, volume e bateria.
//! Desenho suavizado, sombra, animação de abrir e de trocar de tela.

use crate::sistema::{self, Rede, RedeWifi};
use crate::tela::Tela;
use crate::{abrir, contexto, misturar, w};
use std::cell::{Cell, RefCell};
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Item {
    Wifi,
    WifiLista,
    Bluetooth,
    Microfone,
    Luz,
    Economia,
    Orion,
    Mudo,
    Volume,
    Engrenagem,
    Energia,
    Perfil,
    Captura,
    Projetar,
    Transferencia,
    Voltar,
    WifiChave,
    Rede(usize),
    MaisWifi,
    SenhaCampo,
    SenhaOlho,
    SenhaOk,
    SenhaCancelar,
}

/// Rede nova escolhida na lista: o painel pede a senha num campo próprio.
struct Senha {
    rede: RedeWifi,
    texto: String, // nunca vai para log
    ver: bool,
    erro: String,
    conectando: bool,
}

/// O que o PC tem (bit 0 = Wi-Fi, bit 1 = Bluetooth). Fica guardado entre aberturas do painel para
/// não piscar o botão; começa "tem tudo" até a primeira leitura.
static TEM_RADIOS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(3);

pub struct Cores {
    pub fundo: u32,
    pub destaque: u32,
    pub texto: u32,
    #[allow(dead_code)]
    pub cantos: i32,
}

#[derive(Default, Clone)]
struct Estado {
    wifi: Option<bool>,
    bt: Option<bool>,
    mic: Option<bool>, // Some(true) = mudo
    luz: bool,
    eco: bool,
    redes: Vec<RedeWifi>,
    carregando_redes: bool,
    tem_wifi: bool,
    tem_bt: bool,
}

fn estado_inicial() -> Estado {
    let t = TEM_RADIOS.load(std::sync::atomic::Ordering::Relaxed);
    Estado { luz: sistema::luz_noturna(), eco: sistema::economia(), mic: sistema::microfone_mudo(),
             redes: sistema::redes_guardadas(), tem_wifi: t & 1 != 0, tem_bt: t & 2 != 0, ..Default::default() }
}

struct Painel {
    hwnd: HWND,
    esc: f32,
    cores: Cores,
    vol: f32,
    mudo: bool,
    rede: Rede,
    bat: Option<(u8, bool)>,
    est: Estado,
    hover: Option<Item>,
    anim: Vec<(Item, f32)>,
    arrastando: bool,
    areas: Vec<(Item, RECT)>,
    trilho: RECT,
    fonte: HFONT,
    fonte_peq: HFONT,
    fonte_titulo: HFONT,
    icones: HFONT,
    icones_peq: HFONT,
    atalho_orion: Vec<u16>,
    abriu: Instant,
    pos: (i32, i32),
    tam: (i32, i32),
    em_cima: bool,
    lista: bool,  // mostrando a lista de redes Wi-Fi
    redes_t: Instant,               // quando a lista mudou (as linhas aparecem uma a uma)
    transicao: Option<(Tela, Tela)>, // as duas telas prontas enquanto deslizam (não redesenha a cada quadro)
    troca: f32,   // 0 = tela principal, 1 = lista (animado)
    aviso: String,
    base: Vec<u32>,
    tela: Option<Tela>,
    vidro: crate::desenho::Vidro,
    ultimo_quadro: Instant,
    animando: bool,
    nome: String, // seu nome no Windows (rodapé)
    senha: Option<Senha>,
}

thread_local! {
    static PAINEL: RefCell<Option<Painel>> = const { RefCell::new(None) };
    static FECHOU: RefCell<Option<Instant>> = const { RefCell::new(None) };
    static MENU_ABERTO: Cell<bool> = const { Cell::new(false) }; // menu de uma rede por cima do painel
}

const SOMBRA: i32 = 16;
const WM_ESTADO: u32 = WM_APP + 20;
const T_ANIM: usize = 1;
const T_ATUALIZA: usize = 2;
const T_REDES: usize = 3;
const WM_REDES: u32 = WM_APP + 21;
const WM_BUSCA_FIM: u32 = WM_APP + 22;
const WM_SENHA_FIM: u32 = WM_APP + 23;
const WM_MENU_REDE: u32 = WM_APP + 24;
const WM_FALHA_REDE: u32 = WM_APP + 25;

/// Rede em que você clicou com o botão direito, o perfil salvo dela e onde abrir o menu.
type PedidoMenu = (RedeWifi, Option<sistema::Perfil>, (i32, i32));

fn com<R>(f: impl FnOnce(&mut Painel) -> R) -> Option<R> {
    PAINEL.with(|p| p.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

pub fn aberto() -> bool {
    PAINEL.with(|p| p.borrow().is_some())
}

/// Desliga o que o painel ligou por conta própria (luz noturna) quando a barra fecha.
pub fn ao_fechar_barra() {
    if sistema::luz_noturna() {
        sistema::definir_luz_noturna(false);
    }
}

/// Lê o estado dos rádios etc. numa thread (o Windows demora para responder) e avisa o painel.
fn ler_estado(hwnd: HWND, redes: bool) {
    let h = hwnd as isize;
    std::thread::spawn(move || {
        sistema::iniciar_com();
        let wifi = sistema::radio_ligado(true);
        let bt = sistema::radio_ligado(false);
        let tem_wifi = wifi.is_some() || sistema::tem_wifi();
        let tem_bt = bt.is_some();
        TEM_RADIOS.store(tem_wifi as u8 | (tem_bt as u8) << 1, std::sync::atomic::Ordering::Relaxed);
        let mut e = Estado {
            wifi,
            bt,
            tem_wifi,
            tem_bt,
            mic: sistema::microfone_mudo(),
            luz: sistema::luz_noturna(),
            eco: sistema::economia(),
            ..Default::default()
        };
        if redes {
            e.redes = sistema::redes_wifi();
        }
        let caixa = Box::new(e);
        unsafe { PostMessageW(h as HWND, WM_ESTADO, redes as usize, Box::into_raw(caixa) as isize) };
    });
}

/// Lista de redes numa thread; chega pelo WM_REDES.
fn ler_redes(hwnd: HWND) {
    let h = hwnd as isize;
    std::thread::spawn(move || {
        let v = Box::new(sistema::redes_wifi());
        unsafe { PostMessageW(h as HWND, WM_REDES, 0, Box::into_raw(v) as isize) };
    });
}

/// Abre o painel encostado na barra (ou fecha, se já estiver aberto).
pub fn alternar(barra: &RECT, direita: i32, esc: f32, cores: Cores, icones_face: &str, atalho_orion: Vec<u16>) {
    if aberto() {
        // pega a janela e fecha FORA do empréstimo (o fechar chama o WM_DESTROY, que mexe no painel)
        if let Some(h) = com(|p| p.hwnd) {
            unsafe { DestroyWindow(h) };
        }
        return;
    }
    if FECHOU.with(|f| f.borrow().map(|t| t.elapsed().as_millis() < 250).unwrap_or(false)) {
        return;
    }
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let classe = w("OrionPainel");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(proc_painel),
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
        let larg = (360.0 * esc) as i32 + 2 * SOMBRA;
        let alt = (412.0 * esc) as i32 + 2 * SOMBRA;
        let margem = (10.0 * esc) as i32;
        let x = (direita - larg + SOMBRA).max(barra.left - SOMBRA + margem);
        let em_cima = barra.top <= 0 && barra.bottom < 200;
        let y = if em_cima { barra.bottom + margem - SOMBRA } else { barra.top - alt - margem + SOMBRA };
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED, classe.as_ptr(), w("Configurações rápidas").as_ptr(),
                                   WS_POPUP, x, y, larg, alt, 0, 0, inst, std::ptr::null());
        if hwnd == 0 {
            return;
        }
        let face = w(icones_face);
        let ui = w(&crate::desenho::fonte_ui());
        let semi = w(&crate::desenho::fonte_ui());
        let q = ANTIALIASED_QUALITY as u32;
        let px = |v: f32| (v * esc) as i32;
        let (vol, mudo) = sistema::volume().unwrap_or((0.0, true));
        let p = Painel {
            hwnd,
            esc,
            cores,
            vol,
            mudo,
            rede: sistema::rede(),
            bat: sistema::bateria(),
            est: estado_inicial(),
            hover: None,
            anim: vec![],
            arrastando: false,
            areas: vec![],
            trilho: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            fonte: CreateFontW(-px(12.5), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, ui.as_ptr()),
            fonte_peq: CreateFontW(-px(11.0), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, ui.as_ptr()),
            fonte_titulo: CreateFontW(-px(14.0), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, q, 0, semi.as_ptr()),
            icones: CreateFontW(-px(16.0), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, face.as_ptr()),
            icones_peq: CreateFontW(-px(11.0), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, face.as_ptr()),
            atalho_orion,
            abriu: Instant::now(),
            pos: (x, y),
            tam: (larg, alt),
            em_cima,
            lista: false,
            redes_t: Instant::now(),
            transicao: None,
            troca: 0.0,
            aviso: String::new(),
            base: vec![],
            tela: None,
            vidro: Default::default(),
            ultimo_quadro: Instant::now(),
            animando: false,
            nome: crate::perfil::nome(),
            senha: None,
        };
        PAINEL.with(|c| *c.borrow_mut() = Some(p));
        com(|p| p.desenhar());
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        animar(hwnd);
        SetTimer(hwnd, T_ATUALIZA, 1000, None);
        ler_estado(hwnd, false);
        ler_redes(hwnd); // já deixa a lista pronta para quando você abrir as redes
    }
}

fn icone_wifi(r: &Rede, ligado: Option<bool>) -> &'static str {
    if ligado == Some(false) {
        return "\u{EB55}";
    }
    if !r.wifi {
        crate::desenho::painel_icone_rede(r)
    } else {
        sinal(r.sinal)
    }
}

fn sinal(s: u32) -> &'static str {
    if s > 75 { "\u{E701}" } else if s > 50 { "\u{E874}" } else if s > 25 { "\u{E873}" } else { "\u{E872}" }
}

fn icone_volume(v: f32, mudo: bool) -> &'static str {
    if mudo || v <= 0.001 {
        "\u{E74F}"
    } else if v < 0.34 {
        "\u{E993}"
    } else if v < 0.67 {
        "\u{E994}"
    } else {
        "\u{E995}"
    }
}

fn suave(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

/// Copia `src` para `dst` deslocado em dx, só dentro de [x0, x1) (o resto fica de fora).
fn colar_recortado(dst: &mut Tela, src: &mut Tela, dx: i32, x0: i32, x1: i32, y0: i32, y1: i32) {
    let w = dst.w;
    let dh = dst.h;
    let sw = src.w;
    let s: &[u32] = src.pixels();
    let d = dst.pixels();
    for y in y0.max(0)..y1.min(dh) {
        for x in x0.max(0)..x1.min(w) {
            let sx = x - dx;
            if sx < 0 || sx >= sw {
                continue;
            }
            let p = s[(y * sw + sx) as usize];
            let a = (p >> 24) & 0xff;
            if a == 0 {
                continue;
            }
            // "por cima" com pixels pré-multiplicados
            let q = d[(y * w + x) as usize];
            let inv = 255 - a;
            let mix = |sh: u32| ((((p >> sh) & 0xff) + (((q >> sh) & 0xff) * inv) / 255).min(255)) << sh;
            d[(y * w + x) as usize] = mix(24) | mix(16) | mix(8) | mix(0);
        }
    }
}

impl Painel {
    fn px(&self, v: f32) -> i32 {
        (v * self.esc).round() as i32
    }

    fn h(&self, item: Item) -> f32 {
        self.anim.iter().find(|(i, _)| *i == item).map(|(_, v)| *v).unwrap_or(0.0)
    }

    fn janela_animada(&self) -> (i32, u8) {
        let k = suave(self.abriu.elapsed().as_secs_f32() / 0.18);
        (((1.0 - k) * self.px(14.0) as f32) as i32 * if self.em_cima { -1 } else { 1 }, (k * 255.0) as u8)
    }

    fn mover(&self) {
        let (d, a) = self.janela_animada();
        Tela::mover(self.hwnd, self.pos.0, self.pos.1 + d, a);
    }

    fn desenhar(&mut self) {
        let (larg, alt) = self.tam;
        let mut t = match self.tela.take() {
            Some(t) if t.w == larg && t.h == alt => t,
            _ => Tela::nova(larg, alt),
        };
        let (desloc_janela, alfa) = self.janela_animada();
        let desloc = 0; // quem desliza é a janela (o desenho fica parado = mais leve)
        let fundo = misturar(self.cores.fundo, 0x202020, 0.6);
        let raio = self.px(10.0) as f32;
        let (x0, y0, x1, y1) = (SOMBRA as f32, (SOMBRA + desloc) as f32, (larg - SOMBRA) as f32, (alt - SOMBRA + desloc) as f32);
        if self.base.is_empty() {
            for s in (1..=SOMBRA).rev() {
                let a = 0.1 * (1.0 - s as f32 / SOMBRA as f32).powi(2);
                t.caixa(x0 - s as f32 * 0.5, y0 - s as f32 * 0.2, x1 + s as f32 * 0.5, y1 + s as f32 * 0.8, raio + s as f32, 0, a);
            }
            t.caixa(x0, y0, x1, y1, raio, fundo, crate::desenho::opac_paineis());
            self.base = t.pixels().to_vec();
        } else {
            t.copiar_de(&self.base);
        }
        self.areas.clear();
        let base = RECT { left: SOMBRA, top: SOMBRA + desloc, right: larg - SOMBRA, bottom: alt - SOMBRA + desloc };
        let largura = base.right - base.left;
        if self.troca <= 0.001 {
            self.tela_principal(&mut t, base, fundo);
        } else if self.troca >= 0.999 {
            self.tela_redes(&mut t, base, fundo);
        } else {
            // as duas telas deslizam de lado, recortadas na caixa do painel
            let deslize = (suave(self.troca) * largura as f32) as i32;
            let (mut a, mut b) = match self.transicao.take() {
                Some(par) => par,
                None => {
                    let mut a = Tela::nova(larg, alt);
                    self.tela_principal(&mut a, base, fundo);
                    let mut b = Tela::nova(larg, alt);
                    self.tela_redes(&mut b, base, fundo);
                    (a, b)
                }
            };
            self.areas.clear(); // durante o deslize, nada é clicável
            colar_recortado(&mut t, &mut a, -deslize, base.left, base.right, base.top, base.bottom);
            colar_recortado(&mut t, &mut b, largura - deslize, base.left, base.right, base.top, base.bottom);
            self.transicao = Some((a, b));
        }
        if self.troca <= 0.001 || self.troca >= 0.999 {
            self.transicao = None;
        }
        t.contorno(x0, y0, x1, y1, raio, misturar(fundo, 0xffffff, 0.13), 1.0);
        self.vidro.painel(self.hwnd, self.pos.0 + SOMBRA, self.pos.1 + desloc_janela + SOMBRA, self.tam.0 - 2 * SOMBRA,
                          self.tam.1 - 2 * SOMBRA, raio as i32);
        t.mostrar(self.hwnd, self.pos.0, self.pos.1 + desloc_janela, alfa);
        self.tela = Some(t);
    }

    fn tela_principal(&mut self, t: &mut Tela, b: RECT, fundo: u32) {
        let m = self.px(16.0);
        let gap = self.px(10.0);
        let tw = (b.right - b.left - 2 * m - 2 * gap) / 3;
        let th = self.px(46.0);
        let tile = misturar(fundo, 0xffffff, 0.075);
        let nome_wifi = if self.est.wifi == Some(false) { "Wi-Fi".to_string() } else if self.rede.wifi { self.rede.nome.clone() }
                        else if self.rede.internet { "Cabo de rede".into() } else { "Sem internet".into() };
        let mic_ligado = self.est.mic.map(|m| !m);
        let sem_internet = self.est.tem_wifi && self.rede.wifi && self.rede.sem_internet() && self.est.wifi != Some(false);
        let tiles: Vec<(Item, &str, String, Option<bool>)> = [
            (Item::Wifi, icone_wifi(&self.rede, self.est.wifi), nome_wifi, self.est.wifi.or(Some(self.rede.wifi))),
            (Item::Bluetooth, "\u{E702}", "Bluetooth".into(), self.est.bt),
            (Item::Microfone, if mic_ligado == Some(false) { "\u{EC54}" } else { "\u{E720}" }, "Microfone".into(), mic_ligado),
            (Item::Luz, "\u{E708}", "Luz noturna".into(), Some(self.est.luz)),
            (Item::Economia, "\u{EBB5}", "Economia".into(), Some(self.est.eco)),
            (Item::Orion, "\u{E99A}", "Mintaka".into(), Some(true)),
            // atalhos (não ligam nada: fazem na hora)
            (Item::Captura, "\u{E722}", "Captura".into(), Some(false)),
            (Item::Projetar, "\u{E7F4}", "Projetar".into(), Some(false)),
            (Item::Transferencia, "\u{E77F}", "Área de transf.".into(), Some(false)),
        ].into_iter()
            // sem placa de Wi-Fi ou sem rádio Bluetooth: o botão some e os outros sobem para o lugar
            .filter(|(i, ..)| match i { Item::Wifi => self.est.tem_wifi, Item::Bluetooth => self.est.tem_bt, _ => true })
            .collect();
        let rotulo_h = self.px(22.0);
        // "Conectado, sem internet" embaixo do nome da rede: a primeira linha ganha espaço
        let extra0 = if sem_internet { self.px(14.0) } else { 0 };
        for (i, (item, ic, rotulo, ligado)) in tiles.iter().enumerate() {
            let col = (i % 3) as i32;
            let lin = (i / 3) as i32;
            let x = b.left + m + col * (tw + gap);
            let y = b.top + m + lin * (th + rotulo_h + gap) + if lin > 0 { extra0 } else { 0 };
            let r = RECT { left: x, top: y, right: x + tw, bottom: y + th };
            let on = *ligado == Some(true);
            let h = self.h(*item);
            let c = if on { misturar(self.cores.destaque, 0xffffff, 0.12 * h) } else { misturar(tile, 0xffffff, 0.06 * h) };
            let cantos = self.px(6.0) as f32;
            if *item == Item::Wifi && self.est.wifi != Some(false) {
                // Wi-Fi: lado esquerdo liga/desliga, setinha da direita abre as redes
                let corte = r.right - self.px(30.0);
                t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, cantos, c, 1.0);
                let hl = self.h(Item::WifiLista);
                if hl > 0.01 {
                    t.caixa(corte as f32, r.top as f32, r.right as f32, r.bottom as f32, cantos, 0xffffff, 0.1 * hl);
                }
                t.caixa(corte as f32, r.top as f32 + self.px(10.0) as f32, corte as f32 + 1.0, r.bottom as f32 - self.px(10.0) as f32, 0.0,
                        if on { 0 } else { 0xffffff }, 0.18);
                let frente = if on { 0x000000 } else { self.cores.texto };
                t.texto(ic, self.icones, RECT { left: r.left, top: r.top, right: corte, bottom: r.bottom }, 1, frente, 1.0);
                t.texto("\u{E76C}", self.icones_peq, RECT { left: corte, top: r.top, right: r.right, bottom: r.bottom }, 1, frente, 1.0);
                self.areas.push((Item::WifiLista, RECT { left: corte, ..r }));
                self.areas.push((*item, RECT { right: corte, ..r }));
            } else {
                t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, cantos, c, if ligado.is_none() { 0.5 } else { 1.0 });
                if !on {
                    t.contorno(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, cantos, 0xffffff, 0.06);
                }
                let frente = if on { 0x000000 } else if ligado.is_none() { misturar(self.cores.texto, fundo, 0.5) } else { self.cores.texto };
                t.texto(ic, self.icones, r, 1, frente, 1.0);
                self.areas.push((*item, r));
            }
            let rr = RECT { left: r.left - self.px(4.0), top: r.bottom + self.px(2.0), right: r.right + self.px(4.0), bottom: r.bottom + rotulo_h };
            t.texto(rotulo, self.fonte_peq, rr, 1, misturar(self.cores.texto, fundo, 0.1), 1.0);
            if *item == Item::Wifi && sem_internet {
                let r2 = RECT { top: rr.bottom - self.px(3.0), bottom: rr.bottom + extra0, ..rr };
                t.texto("Conectado, sem internet", self.fonte_peq, r2, 1, misturar(self.cores.texto, fundo, 0.4), 1.0);
            }
        }
        // volume
        let linhas = (tiles.len() as i32 + 2) / 3;
        let vy = b.top + m + linhas * (th + rotulo_h + gap) + extra0 + self.px(10.0);
        let ic_r = RECT { left: b.left + m - self.px(4.0), top: vy, right: b.left + m + self.px(30.0), bottom: vy + self.px(34.0) };
        let hm = self.h(Item::Mudo);
        if hm > 0.01 {
            t.caixa(ic_r.left as f32, ic_r.top as f32, ic_r.right as f32, ic_r.bottom as f32, self.px(5.0) as f32, tile, hm);
        }
        t.texto(icone_volume(self.vol, self.mudo), self.icones, ic_r, 1, self.cores.texto, 1.0);
        self.areas.push((Item::Mudo, ic_r));
        let tx0 = b.left + m + self.px(42.0);
        let tx1 = b.right - m - self.px(40.0);
        let ty = vy + self.px(17.0);
        self.trilho = RECT { left: tx0 - self.px(6.0), top: ty - self.px(14.0), right: tx1 + self.px(6.0), bottom: ty + self.px(14.0) };
        let v = if self.mudo { 0.0 } else { self.vol };
        let kx = tx0 as f32 + (tx1 - tx0) as f32 * v;
        let fy = ty as f32;
        t.caixa(tx0 as f32, fy - 2.0, tx1 as f32, fy + 2.0, 2.0, misturar(fundo, 0xffffff, 0.42), 1.0);
        t.caixa(tx0 as f32, fy - 2.0, kx.max(tx0 as f32 + 1.0), fy + 2.0, 2.0, self.cores.destaque, 1.0);
        let hv = self.h(Item::Volume).max(if self.arrastando { 1.0 } else { 0.0 });
        let k = self.px(10.0) as f32;
        t.caixa(kx - k, fy - k, kx + k, fy + k, k, 0x454545, 1.0);
        t.contorno(kx - k, fy - k, kx + k, fy + k, k, 0xffffff, 0.08);
        let k2 = self.px(5.0) as f32 + self.px(1.5) as f32 * hv;
        t.caixa(kx - k2, fy - k2, kx + k2, fy + k2, k2, self.cores.destaque, 1.0);
        t.texto(&format!("{}", (v * 100.0).round() as i32), self.fonte,
                RECT { left: tx1 + self.px(8.0), top: vy, right: b.right - m, bottom: vy + self.px(34.0) }, 1, self.cores.texto, 1.0);
        self.areas.push((Item::Volume, self.trilho));
        // rodapé: bateria (ou aviso) e engrenagem
        let ry = b.bottom - self.px(46.0);
        let raio = self.px(10.0) as f32;
        t.caixa(b.left as f32, ry as f32, b.right as f32, b.bottom as f32, raio, 0x000000, 0.18);
        t.caixa(b.left as f32, ry as f32, b.right as f32, ry as f32 + raio, 0.0, fundo, crate::desenho::opac_paineis());
        t.caixa(b.left as f32, ry as f32, b.right as f32, ry as f32 + raio, 0.0, 0x000000, 0.18);
        t.caixa(b.left as f32 + 1.0, ry as f32, b.right as f32 - 1.0, ry as f32 + 1.0, 0.0, misturar(fundo, 0xffffff, 0.1), 1.0);
        // esquerda: sua foto e seu nome (abre a conta no Windows); um aviso toma o lugar por uns segundos
        let foto = self.px(26.0);
        let pr = RECT { left: b.left + m - self.px(6.0), top: ry + self.px(7.0), right: b.right - m - self.px(150.0), bottom: b.bottom - self.px(7.0) };
        let hp = self.h(Item::Perfil);
        if hp > 0.01 {
            t.caixa(pr.left as f32, pr.top as f32, pr.right as f32, pr.bottom as f32, self.px(5.0) as f32, tile, hp);
        }
        let fcy = (ry + b.bottom) as f32 / 2.0;
        crate::perfil::desenhar(t, (b.left + m) as f32 + foto as f32 / 2.0, fcy, foto, fundo, self.cores.texto, self.cores.destaque, self.fonte_peq);
        let nr = RECT { left: b.left + m + foto + self.px(10.0), top: ry, right: pr.right, bottom: b.bottom };
        if !self.aviso.is_empty() {
            t.texto(&self.aviso, self.fonte_peq, RECT { right: b.right - m - self.px(84.0), ..nr }, 0, misturar(self.cores.texto, fundo, 0.15), 1.0);
        } else {
            t.texto(&self.nome, self.fonte, nr, 0, self.cores.texto, 1.0);
            self.areas.push((Item::Perfil, pr));
            // bateria (ou sinal do Wi-Fi) ao lado dos botões
            let info = if let Some((pct, carregando)) = self.bat { format!("{}{pct}%", if carregando { "⚡" } else { "" }) }
                       else if self.rede.wifi { format!("Wi-Fi {}%", self.rede.sinal) } else { String::new() };
            t.texto(&info, self.fonte_peq, RECT { left: pr.right, top: ry, right: b.right - m - self.px(80.0), bottom: b.bottom }, 2,
                    misturar(self.cores.texto, fundo, 0.35), 1.0);
        }
        let en = RECT { left: b.right - m - self.px(32.0), top: ry + self.px(7.0), right: b.right - m, bottom: b.bottom - self.px(7.0) };
        let hn = self.h(Item::Energia);
        if hn > 0.01 {
            t.caixa(en.left as f32, en.top as f32, en.right as f32, en.bottom as f32, self.px(5.0) as f32, tile, hn);
        }
        t.texto("\u{E7E8}", self.icones, en, 1, self.cores.texto, 1.0);
        self.areas.push((Item::Energia, en));
        let eng = RECT { left: en.left - self.px(38.0), top: en.top, right: en.left - self.px(6.0), bottom: en.bottom };
        let he = self.h(Item::Engrenagem);
        if he > 0.01 {
            t.caixa(eng.left as f32, eng.top as f32, eng.right as f32, eng.bottom as f32, self.px(5.0) as f32, tile, he);
        }
        t.texto("\u{E713}", self.icones, eng, 1, self.cores.texto, 1.0);
        self.areas.push((Item::Engrenagem, eng));
    }

    fn tela_redes(&mut self, t: &mut Tela, b: RECT, fundo: u32) {
        let m = self.px(14.0);
        let tile = misturar(fundo, 0xffffff, 0.075);
        // cabeçalho: voltar, título e chave liga/desliga
        let vr = RECT { left: b.left + m - self.px(4.0), top: b.top + m - self.px(4.0), right: b.left + m + self.px(30.0), bottom: b.top + m + self.px(30.0) };
        let hv = self.h(Item::Voltar);
        if hv > 0.01 {
            t.caixa(vr.left as f32, vr.top as f32, vr.right as f32, vr.bottom as f32, self.px(5.0) as f32, tile, hv);
        }
        t.texto("\u{E72B}", self.icones, vr, 1, self.cores.texto, 1.0);
        self.areas.push((Item::Voltar, vr));
        t.texto("Wi-Fi", self.fonte_titulo, RECT { left: vr.right + self.px(8.0), top: vr.top, right: b.right - m - self.px(60.0), bottom: vr.bottom }, 0, self.cores.texto, 1.0);
        let ligado = self.est.wifi != Some(false);
        let sw = RECT { left: b.right - m - self.px(42.0), top: vr.top + self.px(7.0), right: b.right - m, bottom: vr.bottom - self.px(7.0) };
        let hh = (sw.bottom - sw.top) as f32;
        if ligado {
            t.caixa(sw.left as f32, sw.top as f32, sw.right as f32, sw.bottom as f32, hh / 2.0, self.cores.destaque, 1.0);
            let r = hh / 2.0 - self.px(4.0) as f32;
            let cx = sw.right as f32 - hh / 2.0;
            t.caixa(cx - r, sw.top as f32 + hh / 2.0 - r, cx + r, sw.top as f32 + hh / 2.0 + r, r, 0x000000, 1.0);
        } else {
            t.contorno(sw.left as f32, sw.top as f32, sw.right as f32, sw.bottom as f32, hh / 2.0, self.cores.texto, 0.8);
            let r = hh / 2.0 - self.px(5.0) as f32;
            let cx = sw.left as f32 + hh / 2.0;
            t.caixa(cx - r, sw.top as f32 + hh / 2.0 - r, cx + r, sw.top as f32 + hh / 2.0 + r, r, self.cores.texto, 0.9);
        }
        self.areas.push((Item::WifiChave, sw));
        // barrinha "procurando" correndo embaixo do título
        if self.est.carregando_redes && ligado {
            let yb = (vr.bottom + self.px(4.0)) as f32;
            let (bx0, bx1) = ((b.left + m) as f32, (b.right - m) as f32);
            let larg_b = bx1 - bx0;
            let fase = (self.abriu.elapsed().as_secs_f32() * 0.9).fract();
            let c0 = bx0 + larg_b * (fase * 1.4 - 0.4);
            let c1 = c0 + larg_b * 0.4;
            t.caixa(bx0, yb, bx1, yb + 2.0, 1.0, misturar(fundo, 0xffffff, 0.08), 1.0);
            if c1 > bx0 && c0 < bx1 {
                t.caixa(c0.max(bx0), yb, c1.min(bx1), yb + 2.0, 1.0, self.cores.destaque, 1.0);
            }
        }
        // lista
        let mut y = vr.bottom + self.px(10.0);
        let linha = self.px(44.0);
        let fim = b.bottom - self.px(44.0);
        let apagado = misturar(self.cores.texto, fundo, 0.35);
        if ligado && self.senha.is_some() {
            self.form_senha(t, b, y, fundo);
        } else if !ligado {
            t.texto("O Wi-Fi está desligado", self.fonte, RECT { left: b.left + m, top: y, right: b.right - m, bottom: y + linha }, 1, apagado, 1.0);
        } else if self.est.redes.is_empty() {
            let txt = if self.est.carregando_redes { "Procurando redes…" } else { "Nenhuma rede encontrada" };
            t.texto(txt, self.fonte, RECT { left: b.left + m, top: y, right: b.right - m, bottom: y + linha }, 1, apagado, 1.0);
        }
        let redes = if ligado && self.senha.is_none() { self.est.redes.clone() } else { vec![] };
        for (i, r) in redes.iter().enumerate() {
            if y + linha > fim {
                break;
            }
            // cada linha entra subindo um pouquinho, uma depois da outra
            let ent = suave((self.redes_t.elapsed().as_secs_f32() - i as f32 * 0.03) / 0.2);
            let sobe = ((1.0 - ent) * self.px(8.0) as f32) as i32;
            let yl = y + sobe;
            let rr = RECT { left: b.left + m - self.px(4.0), top: yl, right: b.right - m + self.px(4.0), bottom: yl + linha - self.px(2.0) };
            let h = self.h(Item::Rede(i));
            if r.conectada {
                t.caixa(rr.left as f32, rr.top as f32, rr.right as f32, rr.bottom as f32, self.px(6.0) as f32, tile, ent);
            }
            if h > 0.01 {
                t.caixa(rr.left as f32, rr.top as f32, rr.right as f32, rr.bottom as f32, self.px(6.0) as f32, 0xffffff, 0.06 * h);
            }
            t.texto(sinal(r.sinal), self.icones, RECT { left: rr.left + self.px(6.0), top: rr.top, right: rr.left + self.px(34.0), bottom: rr.bottom }, 1, self.cores.texto, ent);
            let sem_net = r.conectada && !self.rede.internet;
            let sub = if r.conectada { if h > 0.3 { "Conectada · clique para desconectar" } else if sem_net { "Conectado, sem internet" } else { "Conectada" } }
                      else if r.perfil.is_empty() { if r.protegida { if h > 0.3 { "Clique para digitar a senha" } else { "Protegida" } } else { "Aberta" } }
                      else if h > 0.3 { "Clique para conectar" } else { "Salva" };
            let tx = rr.left + self.px(42.0);
            t.texto(&r.nome, self.fonte, RECT { left: tx, top: rr.top + self.px(4.0), right: rr.right - self.px(30.0), bottom: rr.top + linha / 2 + self.px(2.0) }, 0, self.cores.texto, ent);
            t.texto(sub, self.fonte_peq, RECT { left: tx, top: rr.top + linha / 2 - self.px(2.0), right: rr.right - self.px(30.0), bottom: rr.bottom - self.px(2.0) }, 0,
                    if r.conectada { self.cores.destaque } else { apagado }, ent);
            if r.protegida {
                t.texto("\u{E72E}", self.icones_peq, RECT { left: rr.right - self.px(30.0), top: rr.top, right: rr.right - self.px(6.0), bottom: rr.bottom }, 1, apagado, ent);
            }
            self.areas.push((Item::Rede(i), rr));
            y += linha;
        }
        let ry = b.bottom - self.px(44.0);
        t.caixa(b.left as f32 + 1.0, ry as f32, b.right as f32 - 1.0, ry as f32 + 1.0, 0.0, misturar(fundo, 0xffffff, 0.1), 1.0);
        let mr = RECT { left: b.left + m, top: ry, right: b.right - m, bottom: b.bottom };
        let hm = self.h(Item::MaisWifi);
        t.texto("Mais configurações de Wi-Fi", self.fonte, mr, 0, misturar(self.cores.destaque, 0xffffff, 0.25 * hm), 1.0);
        self.areas.push((Item::MaisWifi, RECT { right: mr.left + self.px(190.0), ..mr }));
    }

    /// Campo de senha (no lugar da lista) para uma rede nova.
    fn form_senha(&mut self, t: &mut Tela, b: RECT, y: i32, fundo: u32) {
        let Some(s) = &self.senha else { return };
        let m = self.px(14.0);
        let apagado = misturar(self.cores.texto, fundo, 0.35);
        let (x0, x1) = (b.left + m, b.right - m);
        let mut y = y + self.px(6.0);
        t.texto(sinal(s.rede.sinal), self.icones, RECT { left: x0, top: y, right: x0 + self.px(28.0), bottom: y + self.px(28.0) }, 1, self.cores.texto, 1.0);
        t.texto(&s.rede.nome, self.fonte_titulo, RECT { left: x0 + self.px(36.0), top: y, right: x1, bottom: y + self.px(28.0) }, 0, self.cores.texto, 1.0);
        y += self.px(36.0);
        let aberta = !s.rede.protegida;
        t.texto(if aberta { "Rede aberta (sem senha)" } else { "Digite a senha da rede" }, self.fonte_peq, RECT { left: x0, top: y, right: x1, bottom: y + self.px(18.0) }, 0, apagado, 1.0);
        y += self.px(22.0);
        // campo
        let campo = RECT { left: x0, top: y, right: x1, bottom: y + self.px(34.0) };
        let cantos = self.px(5.0) as f32;
        t.caixa(campo.left as f32, campo.top as f32, campo.right as f32, campo.bottom as f32, cantos, misturar(fundo, 0x000000, 0.25), 1.0);
        t.contorno(campo.left as f32, campo.top as f32, campo.right as f32, campo.bottom as f32, cantos, 0xffffff, 0.12);
        t.caixa(campo.left as f32 + cantos, campo.bottom as f32 - 2.0, campo.right as f32 - cantos, campo.bottom as f32, 0.0, self.cores.destaque, 1.0);
        let olho = RECT { left: campo.right - self.px(34.0), ..campo };
        let mostrado: String = if s.ver { s.texto.clone() } else { "\u{25CF}".repeat(s.texto.chars().count()) };
        let txt = if s.conectando { mostrado } else { format!("{mostrado}|") };
        t.texto(&txt, self.fonte, RECT { left: campo.left + self.px(10.0), right: olho.left, ..campo }, 0, self.cores.texto, 1.0);
        let ho = self.h(Item::SenhaOlho);
        if ho > 0.01 {
            t.caixa(olho.left as f32 + 3.0, olho.top as f32 + 3.0, olho.right as f32 - 3.0, olho.bottom as f32 - 3.0, cantos, 0xffffff, 0.08 * ho);
        }
        t.texto(if s.ver { "\u{ED1A}" } else { "\u{E7B3}" }, self.icones_peq, olho, 1, apagado, 1.0);
        self.areas.push((Item::SenhaCampo, campo));
        self.areas.push((Item::SenhaOlho, olho));
        y = campo.bottom + self.px(8.0);
        // erro ou "conectando"
        let (msg, cor) = if s.conectando { ("Conectando…".to_string(), apagado) } else { (s.erro.clone(), 0x6B6BFF) };
        t.texto(&msg, self.fonte_peq, RECT { left: x0, top: y, right: x1, bottom: y + self.px(18.0) }, 0, cor, 1.0);
        y += self.px(26.0);
        // botões
        let meio = (x0 + x1) / 2;
        let ok = RECT { left: x0, top: y, right: meio - self.px(4.0), bottom: y + self.px(32.0) };
        let canc = RECT { left: meio + self.px(4.0), top: y, right: x1, bottom: y + self.px(32.0) };
        let pode = !s.conectando && (aberta || !s.texto.is_empty());
        let hk = self.h(Item::SenhaOk);
        t.caixa(ok.left as f32, ok.top as f32, ok.right as f32, ok.bottom as f32, cantos, misturar(self.cores.destaque, 0xffffff, 0.12 * hk), if pode { 1.0 } else { 0.45 });
        t.texto("Conectar", self.fonte, ok, 1, 0x000000, 1.0);
        let hc = self.h(Item::SenhaCancelar);
        let tile = misturar(fundo, 0xffffff, 0.075);
        t.caixa(canc.left as f32, canc.top as f32, canc.right as f32, canc.bottom as f32, cantos, misturar(tile, 0xffffff, 0.06 * hc), 1.0);
        t.texto("Cancelar", self.fonte, canc, 1, self.cores.texto, 1.0);
        if pode {
            self.areas.push((Item::SenhaOk, ok));
        }
        self.areas.push((Item::SenhaCancelar, canc));
    }

    fn item_em(&self, x: i32, y: i32) -> Option<Item> {
        self.areas.iter().rev().find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(i, _)| *i)
    }

    fn volume_por_x(&mut self, x: i32) {
        let t = self.trilho;
        let (a, b) = (t.left + self.px(6.0), t.right - self.px(6.0));
        let v = ((x - a) as f32 / (b - a).max(1) as f32).clamp(0.0, 1.0);
        self.vol = v;
        self.mudo = false;
        sistema::definir_volume(v);
    }

    /// Um passo das animações. Devolve true enquanto algo se mexe.
    fn passo(&mut self) -> (bool, bool) {
        let dt = self.ultimo_quadro.elapsed().as_secs_f32().clamp(0.001, 0.05);
        self.ultimo_quadro = Instant::now();
        let k = |base: f32| 1.0 - (1.0 - base).powf(dt / 0.0156);
        let janela = self.abriu.elapsed().as_secs_f32() < 0.2;
        let mut falta = self.lista && (self.est.carregando_redes || self.redes_t.elapsed().as_secs_f32() < 0.6);
        let alvo_t = if self.lista { 1.0 } else { 0.0 };
        if (self.troca - alvo_t).abs() > 0.002 {
            self.troca += (alvo_t - self.troca) * k(0.22);
            falta = true;
        } else if self.troca != alvo_t {
            self.troca = alvo_t;
            falta = true; // desenha o quadro final (senão a tela fica parada no meio do deslize)
        }
        let hover = self.hover;
        let todos: Vec<Item> = self.areas.iter().map(|(i, _)| *i).collect();
        for i in todos {
            if !self.anim.iter().any(|(x, _)| *x == i) {
                self.anim.push((i, 0.0));
            }
        }
        for (i, v) in self.anim.iter_mut() {
            let alvo = if hover == Some(*i) { 1.0 } else { 0.0 };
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
}

/// Tenta conectar com a senha do campo, numa thread; o resultado chega pelo WM_SENHA_FIM.
fn conectar_senha(hwnd: HWND) {
    let Some((rede, senha)) = com(|p| {
        let s = p.senha.as_mut()?;
        if s.conectando {
            return None;
        }
        s.conectando = true;
        s.erro.clear();
        Some((s.rede.clone(), s.texto.clone()))
    }).flatten() else { return };
    com(|p| p.desenhar());
    let h = hwnd as isize;
    std::thread::spawn(move || {
        let r = sistema::conectar_com_senha(&rede, &senha);
        drop(senha);
        let erro = Box::new(r.err());
        unsafe { PostMessageW(h as HWND, WM_SENHA_FIM, 0, Box::into_raw(erro) as isize) };
    });
}

/// Clique numa rede (ou "Conectar"/"Desconectar" no menu dela).
fn usar_rede(hwnd: HWND, r: RedeWifi) {
    let aviso = |t: String| { com(|p| { p.aviso = t; p.desenhar(); }); };
    if r.conectada {
        sistema::desconectar_wifi();
        aviso(format!("Desconectado de {}", r.nome));
    } else if !r.perfil.is_empty() {
        let ok = sistema::conectar_wifi(&r.perfil);
        aviso(if ok { format!("Conectando em {}…", r.nome) } else { format!("Não consegui conectar em {}", r.nome) });
    } else if !sistema::sabe_conectar(&r) {
        // WEP ou rede de empresa: só pelas configurações do Windows
        unsafe { DestroyWindow(hwnd) };
        abrir("ms-availablenetworks:");
        return;
    } else {
        // rede nova: pede a senha aqui mesmo (rede aberta conecta direto)
        let protegida = r.protegida;
        com(|p| {
            p.senha = Some(Senha { rede: r, texto: String::new(), ver: false, erro: String::new(), conectando: false });
            p.hover = None;
            p.desenhar();
        });
        if !protegida {
            conectar_senha(hwnd);
        }
        return;
    }
    unsafe { SetTimer(hwnd, T_REDES, 2500, None) };
}

// itens do menu de uma rede
const M_CONECTAR: usize = 1;
const M_AUTOMATICA: usize = 2;
const M_ESQUECER: usize = 3;
const M_WINDOWS: usize = 4;

/// Opções do botão direito numa rede: só as que servem para ela (`perfil` = rede salva neste PC).
fn itens_da_rede(r: &RedeWifi, perfil: Option<sistema::Perfil>, internet: bool) -> Vec<contexto::Item> {
    use contexto::Item as I;
    let trava = |i: I, fixo: bool| if fixo { i.desligado() } else { i };
    let info = |t: String, glifo| I::novo(0, &t, glifo).desligado();
    let estado = if r.conectada { if internet { "Conectada" } else { "Conectada, sem internet" } }
                 else if perfil.is_some() { "Salva" } else { "Nunca usada neste PC" };
    let propriedades = vec![
        info(format!("Estado: {estado}"), "\u{E946}"),
        info(format!("Sinal: {}%", r.sinal), sinal(r.sinal)),
        info(format!("Segurança: {}", sistema::nome_seguranca(r.auth)), "\u{E72E}"),
        I::separador(),
        I::novo(M_WINDOWS, "Abrir no Windows", "\u{E713}"),
    ];
    let mut v = vec![if r.conectada { I::novo(M_CONECTAR, "Desconectar", "\u{E711}") } else { I::novo(M_CONECTAR, "Conectar", "\u{E701}") }];
    if let Some(p) = perfil {
        v.push(trava(I::marca(M_AUTOMATICA, "Conectar automaticamente", p.automatica), p.fixo));
    }
    v.push(I::sub("Propriedades", "\u{E946}", propriedades));
    if let Some(p) = perfil {
        v.push(I::separador());
        v.push(trava(I::novo(M_ESQUECER, "Esquecer esta rede", "\u{E74D}").perigoso(), p.fixo));
    }
    v
}

/// Menu no estilo da barra, por cima do painel. O painel perde o foco para o menu e mesmo assim continua
/// aberto; só fecha se você clicou fora dos dois ou foi para outro programa. None = o painel fechou.
fn menu_no_painel(hwnd: HWND, itens: Vec<contexto::Item>, (x, y): (i32, i32)) -> Option<usize> {
    let est = com(|p| contexto::Estilo { fundo: p.cores.fundo, destaque: p.cores.destaque, texto: p.cores.texto, esc: p.esc })?;
    MENU_ABERTO.with(|m| m.set(true));
    let id = contexto::mostrar(hwnd, itens, x, y, est);
    MENU_ABERTO.with(|m| m.set(false));
    unsafe {
        if IsWindow(hwnd) == 0 {
            return None;
        }
        let mut p = POINT { x: 0, y: 0 };
        let mut r: RECT = std::mem::zeroed();
        GetCursorPos(&mut p);
        GetWindowRect(hwnd, &mut r);
        let apertado = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| GetAsyncKeyState(*k as i32) as u16 & 0x8000 != 0);
        let clicou_fora = apertado && PtInRect(&r, p) == 0;
        let mut pid = 0u32;
        let frente = GetForegroundWindow();
        GetWindowThreadProcessId(frente, &mut pid);
        let outro_app = frente != 0 && pid != windows_sys::Win32::System::Threading::GetCurrentProcessId();
        if id == 0 && (clicou_fora || outro_app) {
            DestroyWindow(hwnd);
            return None;
        }
        SetForegroundWindow(hwnd);
    }
    Some(id)
}

/// Muda a rede salva numa thread e devolve a lista nova; se o Windows recusar, o painel mostra o motivo.
fn mudar_rede(hwnd: HWND, falhou: String, f: impl FnOnce() -> bool + Send + 'static) {
    let h = hwnd as isize;
    std::thread::spawn(move || unsafe {
        if f() {
            PostMessageW(h as HWND, WM_REDES, 0, Box::into_raw(Box::new(sistema::redes_wifi())) as isize);
        } else {
            PostMessageW(h as HWND, WM_FALHA_REDE, 0, Box::into_raw(Box::new(falhou)) as isize);
        }
    });
}

/// Botão direito numa rede: o menu abre com o que a thread descobriu do perfil dela.
fn menu_da_rede(hwnd: HWND, r: RedeWifi, perfil: Option<sistema::Perfil>, onde: (i32, i32)) {
    use contexto::Item as I;
    let internet = com(|p| p.rede.internet).unwrap_or(true);
    let nome = r.nome.clone();
    match menu_no_painel(hwnd, itens_da_rede(&r, perfil, internet), onde) {
        Some(M_CONECTAR) => usar_rede(hwnd, r),
        Some(M_AUTOMATICA) => {
            let ligar = !perfil.is_some_and(|p| p.automatica);
            mudar_rede(hwnd, format!("Não deu para mudar {nome}"), move || sistema::definir_automatica(&r.perfil, ligar));
        }
        Some(M_ESQUECER) => {
            let certeza = vec![I::aviso(&format!("Esquecer {nome}?"), "Para usar de novo, vai precisar da senha", "\u{E701}"),
                               I::novo(1, "Esquecer", "\u{E74D}").perigoso(), I::novo(2, "Cancelar", "\u{E711}")];
            if menu_no_painel(hwnd, certeza, onde) == Some(1) {
                mudar_rede(hwnd, format!("Não deu para esquecer {nome}"), move || sistema::esquecer_rede(&r.perfil));
            }
        }
        Some(M_WINDOWS) => {
            unsafe { DestroyWindow(hwnd) };
            abrir("ms-settings:network-wifi");
        }
        _ => {}
    }
}

fn animar(hwnd: HWND) {
    let novo = com(|p| {
        let n = !p.animando;
        if n {
            p.animando = true;
            p.ultimo_quadro = Instant::now();
        }
        n
    }).unwrap_or(false);
    if novo {
        crate::tela::quadros_ligar(hwnd); // só liga quando começa (antes cada movimento do mouse "zerava" o relógio)
    }
}

fn parar_animacao(hwnd: HWND) {
    com(|p| p.animando = false);
    crate::tela::quadros_desligar(hwnd);
}

/// Se algo der errado aqui dentro, o erro é anotado e a barra continua viva (não fecha sozinha).
unsafe extern "system" fn proc_painel(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| proc_painel_dentro(hwnd, msg, wp, lp))) {
        Ok(r) => r,
        Err(_) => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn proc_painel_dentro(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == crate::tela::WM_QUADRO {
        crate::tela::quadro_recebido(hwnd);
        return proc_painel_dentro(hwnd, WM_TIMER, T_ANIM, 0);
    }
    let xy = || ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match msg {
        WM_TIMER if wp == T_ANIM => {
            let seguir = com(|p| {
                let (conteudo, janela) = p.passo();
                if conteudo {
                    p.desenhar();
                } else if janela {
                    p.mover();
                }
                conteudo || janela
            }).unwrap_or(false);
            if !seguir {
                parar_animacao(hwnd);
            }
            0
        }
        WM_TIMER if wp == T_ATUALIZA => {
            // volume e rede mudam por fora (teclas de mídia, outro app): acompanha
            let mudou = com(|p| {
                let (v, m) = sistema::volume().unwrap_or((p.vol, p.mudo));
                let r = sistema::rede();
                let mud = (v - p.vol).abs() > 0.004 || m != p.mudo || r != p.rede;
                if !p.arrastando {
                    p.vol = v;
                    p.mudo = m;
                }
                p.rede = r;
                mud
            }).unwrap_or(false);
            if mudou {
                com(|p| p.desenhar());
            }
            0
        }
        WM_TIMER if wp == T_REDES => {
            KillTimer(hwnd, T_REDES);
            let lista = com(|p| p.lista).unwrap_or(false);
            ler_estado(hwnd, lista);
            0
        }
        WM_REDES => {
            let v = Box::from_raw(lp as *mut Vec<RedeWifi>);
            com(|p| {
                // só anima se mudou de verdade (rede nova, outra ordem...)
                let antes: Vec<&str> = p.est.redes.iter().map(|r| r.nome.as_str()).collect();
                let depois: Vec<&str> = v.iter().map(|r| r.nome.as_str()).collect();
                if antes != depois {
                    p.redes_t = Instant::now();
                }
                p.est.redes = *v;
                p.transicao = None;
            });
            animar(hwnd);
            0
        }
        WM_SENHA_FIM => {
            let erro = *Box::from_raw(lp as *mut Option<String>);
            com(|p| {
                match erro {
                    None => {
                        let nome = p.senha.take().map(|s| s.rede.nome).unwrap_or_default();
                        p.aviso = format!("Conectado em {nome}");
                    }
                    Some(e) => {
                        if let Some(s) = p.senha.as_mut() {
                            s.conectando = false;
                            s.texto.clear();
                            s.erro = e;
                        }
                    }
                }
                p.transicao = None;
                p.desenhar();
            });
            SetTimer(hwnd, T_REDES, 800, None);
            0
        }
        WM_CHAR => {
            let c = wp as u32;
            let mut enviar = false;
            com(|p| {
                let Some(s) = p.senha.as_mut() else { return };
                if s.conectando {
                    return;
                }
                match c {
                    0x0D => enviar = !s.texto.is_empty(),
                    0x08 => { s.texto.pop(); }
                    0x16 => {
                        let cabe = 63usize.saturating_sub(s.texto.chars().count());
                        s.texto.extend(crate::menu::colar_texto().trim().chars().take(cabe));
                    }
                    c if c >= 0x20 && s.texto.chars().count() < 63 => {
                        if let Some(ch) = char::from_u32(c) { s.texto.push(ch); }
                    }
                    _ => return,
                }
                s.erro.clear();
                p.desenhar();
            });
            if enviar {
                conectar_senha(hwnd);
            }
            0
        }
        WM_BUSCA_FIM => {
            com(|p| p.est.carregando_redes = false);
            animar(hwnd);
            0
        }
        WM_ESTADO => {
            let e = Box::from_raw(lp as *mut Estado);
            let com_redes = wp != 0;
            com(|p| {
                let redes = if com_redes { e.redes.clone() } else { p.est.redes.clone() };
                let carregando = p.est.carregando_redes;
                p.est = Estado { redes, carregando_redes: carregando, ..*e };
                p.transicao = None;
                p.desenhar();
            });
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy();
            com(|p| {
                if p.arrastando {
                    p.volume_por_x(x);
                    p.desenhar();
                }
                let novo = p.item_em(x, y);
                if novo != p.hover {
                    p.hover = novo;
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                }
            });
            animar(hwnd);
            0
        }
        0x02A3 => {
            com(|p| p.hover = None);
            animar(hwnd);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = xy();
            let no_trilho = com(|p| {
                if p.item_em(x, y) == Some(Item::Volume) {
                    p.arrastando = true;
                    p.volume_por_x(x);
                    p.desenhar();
                    true
                } else {
                    false
                }
            }).unwrap_or(false);
            if no_trilho {
                SetCapture(hwnd);
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = xy();
            let (item, estava_arrastando, atalho) = com(|p| {
                let a = p.arrastando;
                p.arrastando = false;
                (p.item_em(x, y), a, p.atalho_orion.clone())
            }).unwrap_or((None, false, vec![]));
            ReleaseCapture();
            if estava_arrastando {
                com(|p| p.desenhar());
                return 0;
            }
            let aviso = |t: String| { com(|p| { p.aviso = t; p.desenhar(); }); };
            match item {
                Some(Item::Wifi) | Some(Item::WifiChave) => {
                    // liga/desliga aqui mesmo (sem abrir as configurações)
                    let ligar = com(|p| p.est.wifi == Some(false)).unwrap_or(true);
                    com(|p| p.est.wifi = Some(ligar));
                    aviso(if ligar { "Ligando o Wi-Fi…".into() } else { "Wi-Fi desligado".into() });
                    let h = hwnd as isize;
                    std::thread::spawn(move || {
                        sistema::iniciar_com();
                        let ok = sistema::definir_radio(true, ligar);
                        if !ok {
                            abrir("ms-availablenetworks:"); // o Windows não deixou: último recurso
                        }
                        std::thread::sleep(std::time::Duration::from_millis(1500));
                        unsafe { PostMessageW(h as HWND, WM_TIMER, T_REDES, 0) };
                    });
                }
                Some(Item::WifiLista) => {
                    // abre na hora com a lista que já temos; a busca nova roda por trás e atualiza sozinha
                    com(|p| { p.lista = true; p.est.carregando_redes = true; p.hover = None; p.redes_t = Instant::now(); p.transicao = None; });
                    let h = hwnd as isize;
                    std::thread::spawn(move || {
                        sistema::procurar_redes();
                        for espera in [1200u64, 1500, 1300] {
                            std::thread::sleep(std::time::Duration::from_millis(espera));
                            let v = Box::new(sistema::redes_wifi());
                            unsafe { PostMessageW(h as HWND, WM_REDES, 0, Box::into_raw(v) as isize) };
                        }
                        unsafe { PostMessageW(h as HWND, WM_BUSCA_FIM, 0, 0) };
                    });
                    animar(hwnd);
                }
                Some(Item::SenhaOk) => conectar_senha(hwnd),
                Some(Item::SenhaCancelar) => {
                    com(|p| { p.senha = None; p.hover = None; p.desenhar(); });
                }
                Some(Item::SenhaOlho) => {
                    com(|p| { if let Some(s) = p.senha.as_mut() { s.ver = !s.ver; } p.desenhar(); });
                }
                Some(Item::Voltar) => {
                    com(|p| { p.lista = false; p.hover = None; p.senha = None; });
                    animar(hwnd);
                }
                Some(Item::Rede(i)) => {
                    let rede = com(|p| p.est.redes.get(i).cloned()).flatten();
                    if let Some(r) = rede {
                        usar_rede(hwnd, r);
                    }
                }
                Some(Item::MaisWifi) => {
                    DestroyWindow(hwnd);
                    abrir("ms-settings:network-wifi");
                }
                Some(Item::Bluetooth) => {
                    match com(|p| p.est.bt).flatten() {
                        None => aviso("Este PC não tem Bluetooth (ou está desativado no Windows)".into()),
                        Some(lig) => {
                            com(|p| p.est.bt = Some(!lig));
                            aviso(if lig { "Bluetooth desligado".into() } else { "Bluetooth ligado".into() });
                            let h = hwnd as isize;
                            std::thread::spawn(move || {
                                sistema::iniciar_com();
                                sistema::definir_radio(false, !lig);
                                std::thread::sleep(std::time::Duration::from_millis(800));
                                unsafe { PostMessageW(h as HWND, WM_TIMER, T_REDES, 0) };
                            });
                        }
                    }
                }
                Some(Item::Microfone) => {
                    sistema::alternar_microfone();
                    let m = sistema::microfone_mudo();
                    com(|p| p.est.mic = m);
                    aviso(match m { Some(true) => "Microfone mudo".into(), Some(false) => "Microfone ligado".into(), None => "Nenhum microfone encontrado".into() });
                }
                Some(Item::Luz) => {
                    let lig = !sistema::luz_noturna();
                    sistema::definir_luz_noturna(lig);
                    com(|p| p.est.luz = lig);
                    aviso(if lig { "Luz noturna ligada (cores mais quentes)".into() } else { "Luz noturna desligada".into() });
                }
                Some(Item::Economia) => {
                    sistema::alternar_economia();
                    let e = sistema::economia();
                    com(|p| p.est.eco = e);
                    aviso(if e { "Economia de energia ligada".into() } else { "Economia de energia desligada".into() });
                }
                Some(Item::Engrenagem) => {
                    DestroyWindow(hwnd);
                    abrir("ms-settings:");
                }
                Some(Item::Perfil) => {
                    DestroyWindow(hwnd);
                    abrir("ms-settings:yourinfo");
                }
                Some(Item::Energia) => {
                    DestroyWindow(hwnd);
                    crate::menu_energia();
                }
                Some(Item::Captura) => {
                    DestroyWindow(hwnd);
                    abrir("ms-screenclip:");
                }
                Some(Item::Projetar) => {
                    DestroyWindow(hwnd);
                    crate::apertar(&[VK_LWIN, b'P' as u16]);
                }
                Some(Item::Transferencia) => {
                    DestroyWindow(hwnd);
                    crate::apertar(&[VK_LWIN, b'V' as u16]);
                }
                Some(Item::Orion) => {
                    DestroyWindow(hwnd);
                    if !atalho.is_empty() {
                        crate::apertar(&atalho);
                    }
                }
                Some(Item::Mudo) => {
                    sistema::alternar_mudo();
                    com(|p| { p.mudo = !p.mudo; p.desenhar(); });
                }
                _ => {}
            }
            0
        }
        WM_RBUTTONUP => {
            let (x, y) = xy();
            let rede = com(|p| match p.item_em(x, y) { Some(Item::Rede(i)) => p.est.redes.get(i).cloned(), _ => None }).flatten();
            if let Some(r) = rede {
                let mut onde = POINT { x, y };
                ClientToScreen(hwnd, &mut onde);
                let h = hwnd as isize;
                // ler o perfil pergunta ao serviço de Wi-Fi: numa thread, e o menu abre quando a resposta chega
                std::thread::spawn(move || {
                    let perfil = if r.perfil.is_empty() { None } else { sistema::perfil_rede(&r.perfil) };
                    let pedido: Box<PedidoMenu> = Box::new((r, perfil, (onde.x, onde.y)));
                    unsafe { PostMessageW(h as HWND, WM_MENU_REDE, 0, Box::into_raw(pedido) as isize) };
                });
            }
            0
        }
        WM_MENU_REDE => {
            let (r, perfil, onde) = *Box::from_raw(lp as *mut PedidoMenu);
            if !MENU_ABERTO.with(|m| m.get()) {
                menu_da_rede(hwnd, r, perfil, onde);
            }
            0
        }
        WM_FALHA_REDE => {
            let texto = *Box::from_raw(lp as *mut String);
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            if !MENU_ABERTO.with(|m| m.get()) {
                menu_no_painel(hwnd, vec![contexto::Item::aviso(&texto, "O Windows não deixou fazer essa mudança", "\u{E7BA}")], (p.x, p.y));
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xffff) as i16 as i32;
            com(|p| {
                let v = (p.vol + if delta > 0 { 0.02 } else { -0.02 }).clamp(0.0, 1.0);
                p.vol = v;
                p.mudo = false;
                sistema::definir_volume(v);
                p.desenhar();
            });
            0
        }
        WM_KEYDOWN => {
            if wp as u16 == VK_ESCAPE {
                // com o campo de senha aberto, o Esc só cancela a senha
                let tinha = com(|p| { let t = p.senha.take().is_some(); if t { p.desenhar(); } t }).unwrap_or(false);
                if !tinha {
                    DestroyWindow(hwnd);
                }
            }
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xffff) == 0 && !MENU_ABERTO.with(|m| m.get()) {
                DestroyWindow(hwnd); // clicou fora: fecha, igual ao Windows
            }
            0
        }
        WM_DESTROY => {
            parar_animacao(hwnd);
            PAINEL.with(|c| {
                let Ok(mut g) = c.try_borrow_mut() else { return };
                if let Some(p) = g.take() {
                    for f in [p.fonte, p.fonte_peq, p.fonte_titulo, p.icones, p.icones_peq] {
                        DeleteObject(f);
                    }
                }
            });
            FECHOU.with(|f| *f.borrow_mut() = Some(Instant::now()));
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
