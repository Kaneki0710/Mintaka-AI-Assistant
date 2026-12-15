//! Menu das notificações (abre no ícone da barra) e os avisos novos, que saem junto do mesmo ícone.
//! As duas janelas usam o mesmo cartão e as cores do tema. Fechadas, não gastam nada.

use crate::notif::{self, Acesso, Nota};
use crate::tela::{self, Tela};
use crate::{abrir, misturar, w};
use std::cell::RefCell;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// De onde as janelas saem: o ícone na tela e a beirada em que a barra está.
#[derive(Clone)]
pub struct Ancora {
    pub botao: RECT,
    pub lado: u8, // 0 = barra embaixo (abre para cima), 1 = esquerda, 2 = direita, 3 = barra em cima (abre para baixo)
    pub esc: f32,
    pub fundo: u32,
    pub destaque: u32,
    pub texto: u32,
    pub face_icones: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Limpar,
    Config,
    Permissao,
    Nota(u32),
    Fechar(u32),
    Grupo(usize),
}

struct Cartao {
    nota: Nota,
    linhas: Vec<String>,
    y: i32,
    alt: i32,
    nasceu: Instant,
    chegou: Instant, // o brilho de chegada conta daqui (passar o mouse só renova o `nasceu`)
}

struct Titulo {
    nome: String,
    icone: isize,
    ids: Vec<u32>,
    y: i32,
}

struct Jan {
    hwnd: HWND,
    aviso: bool,
    a: Ancora,
    fonte: HFONT,
    fonte_neg: HFONT,
    fonte_peq: HFONT,
    fonte_titulo: HFONT,
    icones: HFONT,
    icones_peq: HFONT,
    cartoes: Vec<Cartao>,
    titulos: Vec<Titulo>,
    acesso: Acesso,
    conteudo: i32, // altura de tudo, sem cortar
    rol: f32,
    rol_alvo: f32,
    pos: (i32, i32),
    tam: (i32, i32),
    hover: Option<Item>,
    dentro: bool,
    areas: Vec<(Item, RECT)>,
    base: Vec<u32>,
    tela: Option<Tela>,
    vidro: crate::desenho::Vidro,
    abriu: Instant,
    saindo: Option<Instant>,
    animando: bool,
}

thread_local! {
    static JANS: RefCell<[Option<Jan>; 2]> = const { RefCell::new([None, None]) };
    static FECHOU: RefCell<Option<Instant>> = const { RefCell::new(None) };
}

const SOMBRA: i32 = 16;
const T_VENCE: usize = 1;
const DURA: f32 = 9.0; // segundos que um aviso fica na tela
const MAX_AVISOS: usize = 3;
const ENTRADA: f32 = 0.38; // segundos até o aviso assentar no lugar
const BRILHO: f32 = 2.4; // segundos que o aviso novo pulsa na cor de destaque
// medidas do aviso: margem, ícone, vão até o texto e altura das linhas (app, título, texto)
const AV_M: f32 = 16.0;
const AV_ICONE: f32 = 44.0;
const AV_VAO: f32 = 14.0;
const AV_APP: f32 = 20.0;
const AV_TITULO: f32 = 26.0;
const AV_LINHA: f32 = 21.0;

fn com<R>(aviso: bool, f: impl FnOnce(&mut Jan) -> R) -> Option<R> {
    JANS.with(|p| p.try_borrow_mut().ok().and_then(|mut g| g[aviso as usize].as_mut().map(f)))
}

fn janela(aviso: bool) -> HWND {
    com(aviso, |j| j.hwnd).unwrap_or(0)
}

pub fn aberto() -> bool {
    janela(false) != 0
}

/// Passa um pouquinho do lugar e volta (entrada do aviso).
fn mola(k: f32) -> f32 {
    let t = k.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.4 * t * t * t + 1.4 * t * t
}

/// Força do brilho de um aviso que chegou há `s` segundos: dois pulsos que vão sumindo.
fn pulso(s: f32) -> f32 {
    if s >= BRILHO { 0.0 } else { (s / BRILHO * std::f32::consts::TAU).sin().abs() * (1.0 - s / BRILHO * 0.5) }
}

fn suave(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

/// Quebra o texto em linhas que cabem na largura; o que passar do limite termina em "…".
fn quebrar(s: &str, larg: i32, max: usize, medir: &dyn Fn(&str) -> i32) -> Vec<String> {
    let espaco = medir("a a") - medir("aa");
    let mut v: Vec<String> = vec![];
    for par in s.lines() {
        let (mut linha, mut usado) = (String::new(), 0);
        for p in par.split_whitespace() {
            let l = medir(p);
            if !linha.is_empty() && usado + espaco + l > larg {
                v.push(std::mem::take(&mut linha));
                usado = 0;
            }
            if !linha.is_empty() {
                linha.push(' ');
                usado += espaco;
            }
            linha.push_str(p);
            usado += l;
        }
        if !linha.is_empty() {
            v.push(linha);
        }
    }
    if v.len() > max {
        v.truncate(max);
        if let Some(u) = v.last_mut() {
            while !u.is_empty() && medir(&format!("{u}…")) > larg {
                u.pop();
            }
            *u = format!("{}…", u.trim_end());
        }
    }
    v
}

/// Canto da janela: centrada no ícone, sem sair do monitor.
fn posicionar(b: &RECT, lado: u8, mon: &RECT, (l, a): (i32, i32), vao: i32, margem: i32) -> (i32, i32) {
    let (cx, cy) = ((b.left + b.right) / 2, (b.top + b.bottom) / 2);
    let (x, y) = match lado {
        1 => (b.right + vao, cy - a / 2),
        2 => (b.left - vao - l, cy - a / 2),
        3 => (cx - l / 2, b.bottom + vao),
        _ => (cx - l / 2, b.top - vao - a),
    };
    let preso = |v: i32, min: i32, max: i32| v.min(max).max(min);
    (preso(x, mon.left + margem, mon.right - margem - l), preso(y, mon.top + margem, mon.bottom - margem - a))
}

/// Clique no ícone: abre o menu (ou fecha).
pub fn alternar(a: Ancora) {
    let h = janela(false);
    if h != 0 {
        unsafe { DestroyWindow(h) };
        return;
    }
    if FECHOU.with(|f| f.borrow().map(|t| t.elapsed().as_millis() < 250).unwrap_or(false)) {
        return;
    }
    esconder_avisos();
    notif::marcar_vistas();
    criar(false, a);
    com(false, |j| j.recarregar());
    let h = janela(false);
    if h != 0 {
        unsafe {
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
        }
        animar(false);
    }
}

/// A lista mudou: atualiza o menu se ele estiver aberto.
pub fn atualizar() {
    com(false, |j| j.recarregar());
}

/// Avisos novos junto do ícone.
pub fn avisar(a: Ancora, novas: Vec<Nota>) {
    if novas.is_empty() || aberto() {
        return;
    }
    if com(true, |j| j.saindo.is_some()).unwrap_or(false) {
        esconder_avisos();
    }
    let nova_janela = janela(true) == 0;
    if nova_janela {
        criar(true, a);
    }
    com(true, |j| {
        for n in novas {
            j.cartoes.push(Cartao { nota: n, linhas: vec![], y: 0, alt: 0, nasceu: Instant::now(), chegou: Instant::now() });
        }
        j.cartoes.sort_by_key(|c| c.nasceu);
        let sobra = j.cartoes.len().saturating_sub(MAX_AVISOS);
        j.cartoes.drain(..sobra);
        j.arrumar();
        j.desenhar();
    });
    if nova_janela {
        let h = janela(true);
        unsafe {
            ShowWindow(h, SW_SHOWNOACTIVATE);
            SetTimer(h, T_VENCE, 300, None);
        }
    }
    animar(true);
}

/// Some com os avisos na hora (tela cheia, menu aberto).
pub fn esconder_avisos() {
    let h = janela(true);
    if h != 0 {
        unsafe { DestroyWindow(h) };
    }
}

fn criar(aviso: bool, a: Ancora) {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let classe = w(if aviso { "OrionAviso" } else { "OrionNotificacoes" });
        let wc = WNDCLASSW {
            style: 0, lpfnWndProc: if aviso { Some(proc_aviso) } else { Some(proc_menu) }, cbClsExtra: 0, cbWndExtra: 0, hInstance: inst,
            hIcon: 0, hCursor: LoadCursorW(0, IDC_ARROW), hbrBackground: 0, lpszMenuName: std::ptr::null(), lpszClassName: classe.as_ptr(),
        };
        RegisterClassW(&wc);
        // o aviso nunca rouba o foco de quem está digitando
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | if aviso { WS_EX_NOACTIVATE } else { 0 };
        let hwnd = CreateWindowExW(ex, classe.as_ptr(), w("Notificações").as_ptr(), WS_POPUP, 0, 0, 10, 10, 0, 0, inst, std::ptr::null());
        if hwnd == 0 {
            return;
        }
        let ui = w(&crate::desenho::fonte_ui());
        let face = w(&a.face_icones);
        let f = |tam: f32, peso: i32, nome: &Vec<u16>| CreateFontW(-((tam * a.esc) as i32), 0, 0, 0, peso, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, nome.as_ptr());
        let j = Jan {
            hwnd, aviso,
            fonte: f(if aviso { 15.0 } else { 12.5 }, 400, &ui), fonte_neg: f(if aviso { 16.5 } else { 12.5 }, 600, &ui),
            fonte_peq: f(if aviso { 12.5 } else { 11.0 }, 400, &ui), fonte_titulo: f(14.0, 600, &ui),
            icones: f(if aviso { 24.0 } else { 15.0 }, 400, &face), icones_peq: f(10.0, 400, &face),
            a, cartoes: vec![], titulos: vec![], acesso: Acesso::Ok, conteudo: 0, rol: 0.0, rol_alvo: 0.0, pos: (0, 0), tam: (0, 0),
            hover: None, dentro: false, areas: vec![], base: vec![], tela: None, vidro: Default::default(), abriu: Instant::now(),
            saindo: None, animando: false,
        };
        JANS.with(|c| c.borrow_mut()[aviso as usize] = Some(j));
    }
}

impl Jan {
    fn px(&self, v: f32) -> i32 {
        (v * self.a.esc).round() as i32
    }

    fn cabecalho(&self) -> i32 {
        if self.aviso { 0 } else { self.px(52.0) }
    }

    fn janela_animada(&self) -> ((i32, i32), u8) {
        let s = self.abriu.elapsed().as_secs_f32();
        // (opacidade, quanto já chegou no lugar)
        let (k, lugar) = match self.saindo {
            Some(t) => { let k = 1.0 - (t.elapsed().as_secs_f32() / 0.14).min(1.0); (k, k) }
            None if self.aviso => (suave(s / 0.16), mola(s / ENTRADA)),
            None => (suave(s / 0.18), suave(s / 0.18)),
        };
        let d = ((1.0 - lugar) * self.px(if self.aviso { 46.0 } else { 14.0 }) as f32) as i32;
        (match self.a.lado { 1 => (-d, 0), 2 => (d, 0), 3 => (0, -d), _ => (0, d) }, (k * 255.0) as u8)
    }

    fn recarregar(&mut self) {
        let (notas, acesso) = notif::lista();
        self.acesso = acesso;
        self.cartoes.clear();
        self.titulos.clear();
        for (_, g) in notif::agrupar(&notas) {
            self.titulos.push(Titulo { nome: g[0].app.clone(), icone: g[0].icone, ids: g.iter().map(|n| n.id).collect(), y: 0 });
            for n in g {
                self.cartoes.push(Cartao { nota: n, linhas: vec![], y: 0, alt: 0, nasceu: Instant::now(), chegou: Instant::now() });
            }
        }
        self.arrumar();
        self.desenhar();
    }

    /// Calcula as linhas, as alturas, o tamanho e o lugar da janela.
    fn arrumar(&mut self) {
        let larg = self.px(if self.aviso { 440.0 } else { 380.0 });
        let m = self.px(12.0);
        let gap = self.px(if self.aviso { 8.0 } else { 6.0 });
        let dentro = if self.aviso { larg - self.px(AV_M + AV_ICONE + AV_VAO + AV_M) } else { larg - 4 * m };
        let (lt, lp, lg) = (self.px(19.0), self.px(17.0), self.px(30.0));
        let (av_m, av_app, av_tit, av_lin) = (self.px(AV_M), self.px(AV_APP), self.px(AV_TITULO), self.px(AV_LINHA));
        let (fonte, aviso) = (self.fonte, self.aviso);
        let mut y = 0;
        let mut grupo = 0;
        if aviso && self.a.lado == 3 {
            // barra em cima: o mais novo fica perto do ícone
            self.cartoes.sort_by_key(|c| std::cmp::Reverse(c.nasceu));
        }
        for c in self.cartoes.iter_mut() {
            if !aviso && self.titulos.get(grupo).map(|t| t.ids[0] == c.nota.id).unwrap_or(false) {
                self.titulos[grupo].y = y;
                y += lg;
                grupo += 1;
            }
            c.linhas = quebrar(&c.nota.texto, dentro, if aviso { 3 } else { 4 }, &|s| tela::medir(s, fonte).0);
            let n = c.linhas.len() as i32;
            c.alt = if aviso { 2 * av_m + av_app + av_tit + av_lin * n } else { 2 * m - m / 2 + lt + lp * n };
            c.y = y;
            y += c.alt + gap;
        }
        self.conteudo = (y - gap).max(0);
        let alt = if aviso { self.conteudo } else {
            self.cabecalho() + self.conteudo.clamp(self.px(110.0), self.px(500.0)) + m
        };
        let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        unsafe { GetMonitorInfoW(MonitorFromRect(&self.a.botao, MONITOR_DEFAULTTONEAREST), &mut mi) };
        let (vao, margem) = (self.px(10.0), self.px(8.0));
        let alt = alt.min(mi.rcMonitor.bottom - mi.rcMonitor.top - self.px(90.0));
        let (x, y) = posicionar(&self.a.botao, self.a.lado, &mi.rcMonitor, (larg, alt), vao, margem);
        let tam = (larg + 2 * SOMBRA, alt + 2 * SOMBRA);
        if tam != self.tam {
            self.base.clear();
            self.tela = None;
        }
        self.tam = tam;
        self.pos = (x - SOMBRA, y - SOMBRA);
        let max = self.max_rol();
        self.rol_alvo = self.rol_alvo.clamp(0.0, max);
        self.rol = self.rol.clamp(0.0, max);
    }

    fn max_rol(&self) -> f32 {
        if self.aviso {
            return 0.0;
        }
        (self.conteudo - (self.tam.1 - 2 * SOMBRA - self.cabecalho() - self.px(12.0))).max(0) as f32
    }

    fn fundo_janela(&self, t: &mut Tela, r: RECT, fundo: u32) {
        let raio = self.px(10.0) as f32;
        let (x0, y0, x1, y1) = (r.left as f32, r.top as f32, r.right as f32, r.bottom as f32);
        for s in (1..=SOMBRA).rev() {
            let a = 0.1 * (1.0 - s as f32 / SOMBRA as f32).powi(2);
            t.caixa(x0 - s as f32 * 0.5, y0 - s as f32 * 0.2, x1 + s as f32 * 0.5, y1 + s as f32 * 0.8, raio + s as f32, 0, a);
        }
        t.caixa(x0, y0, x1, y1, raio, fundo, crate::desenho::opac_paineis());
        t.contorno(x0, y0, x1, y1, raio, misturar(fundo, 0xffffff, 0.13), 1.0);
    }

    fn botao_x(&mut self, t: &mut Tela, item: Item, x1: i32, cy: i32, fundo: u32) {
        let l = self.px(22.0);
        let r = RECT { left: x1 - l, top: cy - l / 2, right: x1, bottom: cy - l / 2 + l };
        if self.hover == Some(item) {
            t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(5.0) as f32, misturar(fundo, 0xffffff, 0.16), 1.0);
        }
        t.texto("\u{E711}", self.icones_peq, r, 1, self.a.texto, if self.hover == Some(item) { 1.0 } else { 0.6 });
        self.areas.push((item, r));
    }

    fn desenhar(&mut self) {
        let (larg, alt) = self.tam;
        if larg == 0 {
            return;
        }
        let mut t = self.tela.take().unwrap_or_else(|| Tela::nova(larg, alt));
        let fundo = misturar(self.a.fundo, 0x202020, 0.6);
        let txt = self.a.texto;
        let apagado = misturar(txt, fundo, 0.4);
        let m = self.px(12.0);
        let b = RECT { left: SOMBRA, top: SOMBRA, right: larg - SOMBRA, bottom: alt - SOMBRA };
        self.areas.clear();
        if self.aviso {
            t.limpar();
        } else if self.base.is_empty() {
            t.limpar();
            self.fundo_janela(&mut t, b, fundo);
            self.base = t.pixels().to_vec();
        } else {
            t.copiar_de(&self.base);
        }
        let topo = b.top + self.cabecalho();
        let fim = if self.aviso { alt } else { b.bottom - m };
        let y0 = topo - self.rol.round() as i32;
        let agora = notif::agora();
        // nome de cada app
        for i in 0..self.titulos.len() {
            let y = y0 + self.titulos[i].y;
            let h = self.px(30.0);
            if y + h < topo || y > fim {
                continue;
            }
            let s = self.px(16.0);
            let mut x = b.left + m + self.px(2.0);
            if let Some(img) = tela::icone(self.titulos[i].icone, s) {
                t.imagem(&img, s, s, x, y + (h - s) / 2, 1.0);
                x += s + self.px(8.0);
            }
            let nome = self.titulos[i].nome.clone();
            t.texto(&nome, self.fonte_peq, RECT { left: x, top: y, right: b.right - m - self.px(34.0), bottom: y + h }, 0, misturar(txt, fundo, 0.2), 1.0);
            self.botao_x(&mut t, Item::Grupo(i), b.right - m - self.px(8.0), y + h / 2, fundo);
        }
        let cartoes = std::mem::take(&mut self.cartoes);
        for c in &cartoes {
            let y = y0 + c.y;
            if y + c.alt < topo || y > fim {
                continue;
            }
            let em_cima = matches!(self.hover, Some(Item::Nota(i)) | Some(Item::Fechar(i)) if i == c.nota.id);
            if self.aviso {
                self.cartao_aviso(&mut t, c, RECT { left: b.left, top: y, right: b.right, bottom: y + c.alt }, fundo, em_cima, agora);
                continue;
            }
            let r = RECT { left: b.left + m, top: y, right: b.right - m, bottom: y + c.alt };
            let raio = self.px(8.0) as f32;
            t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, raio, misturar(fundo, 0xffffff, if em_cima { 0.10 } else { 0.055 }), 1.0);
            t.contorno(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, raio, 0xffffff, 0.05);
            self.areas.push((Item::Nota(c.nota.id), r));
            let (x0, x1) = (r.left + m, r.right - m);
            let (lt, lp) = (self.px(19.0), self.px(17.0));
            let mut ly = r.top + m - m / 4;
            let xis = x1 + self.px(4.0);
            let x_hora = xis - self.px(26.0);
            let hora = notif::ha_quanto(c.nota.quando, agora);
            let lh = tela::medir(&hora, self.fonte_peq).0;
            t.texto(&hora, self.fonte_peq, RECT { left: x0, top: ly, right: x_hora, bottom: ly + lt }, 2, apagado, 1.0);
            self.botao_x(&mut t, Item::Fechar(c.nota.id), xis, ly + lt / 2, fundo);
            let dir = x_hora - lh - self.px(8.0);
            t.texto(&c.nota.titulo, self.fonte_neg, RECT { left: x0, top: ly, right: dir, bottom: ly + lt }, 0, txt, 1.0);
            ly += lt;
            for l in &c.linhas {
                t.texto(l, self.fonte, RECT { left: x0, top: ly, right: x1, bottom: ly + lp }, 0, misturar(txt, fundo, 0.22), 1.0);
                ly += lp;
            }
        }
        self.cartoes = cartoes;
        if !self.aviso {
            self.moldura(&mut t, b, topo, fim, fundo, txt, apagado);
        }
        let (d, alfa) = self.janela_animada();
        if !self.aviso {
            self.vidro.painel(self.hwnd, self.pos.0 + d.0 + SOMBRA, self.pos.1 + d.1 + SOMBRA, larg - 2 * SOMBRA, alt - 2 * SOMBRA, self.px(10.0));
        }
        t.mostrar(self.hwnd, self.pos.0 + d.0, self.pos.1 + d.1, alfa);
        self.tela = Some(t);
    }

    /// Um aviso novo: ícone grande, texto maior e brilho na cor de destaque enquanto acabou de chegar.
    fn cartao_aviso(&mut self, t: &mut Tela, c: &Cartao, r: RECT, fundo: u32, em_cima: bool, agora: i64) {
        let (destaque, txt) = (self.a.destaque, self.a.texto);
        let p = pulso(c.chegou.elapsed().as_secs_f32());
        let fundo = misturar(misturar(fundo, destaque, 0.08 + 0.10 * p), 0xffffff, if em_cima { 0.05 } else { 0.0 });
        self.fundo_janela(t, r, fundo);
        let (x0, y0, x1, y1) = (r.left as f32, r.top as f32, r.right as f32, r.bottom as f32);
        let raio = self.px(10.0) as f32;
        if p > 0.0 {
            for s in 1..=(SOMBRA / 2) {
                let s = s as f32;
                t.contorno(x0 - s, y0 - s, x1 + s, y1 + s, raio + s, destaque, p * 0.55 * (1.0 - s / (SOMBRA / 2 + 1) as f32));
            }
        }
        t.contorno(x0, y0, x1, y1, raio, destaque, 0.55 + 0.45 * p);
        // filete na cor de destaque do tema
        let (x, f) = (x0 + self.px(5.0) as f32, self.px(AV_M) as f32);
        t.caixa(x, y0 + f, x + self.px(4.0) as f32, y1 - f, self.px(2.0) as f32, destaque, 1.0);
        self.areas.push((Item::Nota(c.nota.id), r));
        let s = self.px(AV_ICONE);
        let (ix, iy) = (r.left + self.px(AV_M), (r.top + r.bottom - s) / 2);
        let dentro = self.px(34.0);
        t.caixa(ix as f32, iy as f32, (ix + s) as f32, (iy + s) as f32, self.px(10.0) as f32, misturar(fundo, txt, 0.09), 1.0);
        match tela::icone(c.nota.icone, dentro) {
            Some(img) => t.imagem(&img, dentro, dentro, ix + (s - dentro) / 2, iy + (s - dentro) / 2, 1.0),
            None => { t.texto("\u{EA8F}", self.icones, RECT { left: ix, top: iy, right: ix + s, bottom: iy + s }, 1, destaque, 1.0); }
        }
        let (tx, dir) = (ix + s + self.px(AV_VAO), r.right - self.px(AV_M));
        let apagado = misturar(txt, fundo, 0.32);
        let mut y = r.top + self.px(AV_M);
        let alt = self.px(AV_APP);
        let hora = notif::ha_quanto(c.nota.quando, agora);
        let lh = tela::medir(&hora, self.fonte_peq).0;
        let fim_hora = dir - self.px(26.0);
        t.texto(&hora, self.fonte_peq, RECT { left: tx, top: y, right: fim_hora, bottom: y + alt }, 2, apagado, 1.0);
        self.botao_x(t, Item::Fechar(c.nota.id), dir + self.px(4.0), y + alt / 2, fundo);
        t.texto(&c.nota.app, self.fonte_peq, RECT { left: tx, top: y, right: fim_hora - lh - self.px(8.0), bottom: y + alt }, 0, apagado, 1.0);
        y += alt;
        t.texto(&c.nota.titulo, self.fonte_neg, RECT { left: tx, top: y, right: dir, bottom: y + self.px(AV_TITULO) }, 0, txt, 1.0);
        y += self.px(AV_TITULO);
        for l in &c.linhas {
            t.texto(l, self.fonte, RECT { left: tx, top: y, right: dir, bottom: y + self.px(AV_LINHA) }, 0, misturar(txt, fundo, 0.12), 1.0);
            y += self.px(AV_LINHA);
        }
    }

    /// Menu: tampa o que rolou para fora da lista e desenha o cabeçalho por cima.
    #[allow(clippy::too_many_arguments)]
    fn moldura(&mut self, t: &mut Tela, b: RECT, topo: i32, fim: i32, fundo: u32, txt: u32, apagado: u32) {
        let larg = self.tam.0 as usize;
        let (cima, baixo) = (topo as usize * larg, fim as usize * larg);
        let px = t.pixels();
        px[..cima].copy_from_slice(&self.base[..cima]);
        px[baixo..].copy_from_slice(&self.base[baixo..]);
        // o que está tampado não recebe clique
        self.areas.retain_mut(|(_, r)| {
            r.top = r.top.max(topo);
            r.bottom = r.bottom.min(fim);
            r.bottom > r.top
        });
        let m = self.px(14.0);
        let linha = RECT { left: b.left + m, top: b.top + self.px(10.0), right: b.right - m, bottom: b.top + self.px(40.0) };
        t.texto("Notificações", self.fonte_titulo, linha, 0, txt, 1.0);
        let h = self.px(30.0);
        let r = RECT { left: linha.right - h, ..linha };
        if self.hover == Some(Item::Config) {
            t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(6.0) as f32, misturar(fundo, 0xffffff, 0.09), 1.0);
        }
        t.texto("\u{E713}", self.icones, r, 1, txt, 1.0);
        self.areas.push((Item::Config, r));
        if !self.cartoes.is_empty() {
            let l = tela::medir("Limpar tudo", self.fonte).0 + self.px(20.0);
            let r = RECT { left: r.left - self.px(4.0) - l, right: r.left - self.px(4.0), ..linha };
            let k = if self.hover == Some(Item::Limpar) { 0.14 } else { 0.07 };
            t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(6.0) as f32, misturar(fundo, 0xffffff, k), 1.0);
            t.texto("Limpar tudo", self.fonte, r, 1, txt, 1.0);
            self.areas.push((Item::Limpar, r));
            let max = self.max_rol();
            if max > 0.0 {
                let vis = (fim - topo) as f32;
                let tam = (vis * vis / self.conteudo as f32).max(self.px(24.0) as f32);
                let y = topo as f32 + (vis - tam) * self.rol / max;
                let x = (b.right - self.px(7.0)) as f32;
                t.caixa(x, y, x + self.px(3.0) as f32, y + tam, self.px(1.5) as f32, txt, 0.35);
            }
            return;
        }
        let meio = (topo + fim) / 2;
        let (e34, e24, e4, e2, e28, e20) = (self.px(34.0), self.px(24.0), self.px(4.0), self.px(2.0), self.px(28.0), self.px(20.0));
        let faixa = |dy: i32| RECT { left: b.left + m, top: meio + dy, right: b.right - m, bottom: meio + dy + e20 };
        if self.acesso == Acesso::Negado {
            t.texto("O Windows não deixa a barra ler as notificações.", self.fonte, faixa(-e34), 1, apagado, 1.0);
            let l = tela::medir("Abrir a permissão do Windows", self.fonte).0 + e28;
            let cx = (b.left + b.right) / 2;
            let r = RECT { left: cx - l / 2, top: meio - e4, right: cx + l / 2, bottom: meio + e28 };
            let c = if self.hover == Some(Item::Permissao) { 0.18 } else { 0.10 };
            t.caixa(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32, self.px(6.0) as f32, misturar(fundo, 0xffffff, c), 1.0);
            t.texto("Abrir a permissão do Windows", self.fonte, r, 1, txt, 1.0);
            self.areas.push((Item::Permissao, r));
        } else {
            t.texto("\u{EA8F}", self.icones, faixa(-e24), 1, apagado, 1.0);
            t.texto("Nenhuma notificação", self.fonte, faixa(e2), 1, apagado, 1.0);
        }
    }

    fn item_em(&self, x: i32, y: i32) -> Option<Item> {
        // o ✕ entra na lista depois do cartão dele: vale o último
        self.areas.iter().rev().find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(i, _)| *i)
    }
}

fn animar(aviso: bool) {
    let h = com(aviso, |p| (!std::mem::replace(&mut p.animando, true)).then_some(p.hwnd)).flatten();
    if let Some(h) = h {
        tela::quadros_ligar(h);
    }
}

unsafe extern "system" fn proc_menu(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    protegido(false, hwnd, msg, wp, lp)
}

unsafe extern "system" fn proc_aviso(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    protegido(true, hwnd, msg, wp, lp)
}

unsafe fn protegido(aviso: bool, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| proc_dentro(aviso, hwnd, msg, wp, lp))) {
        Ok(r) => r,
        Err(_) => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Um passo da animação. Devolve (continua, acabou de sair).
fn quadro(p: &mut Jan) -> (bool, bool) {
    if let Some(s) = p.saindo {
        let (d, a) = p.janela_animada();
        Tela::mover(p.hwnd, p.pos.0 + d.0, p.pos.1 + d.1, a);
        let fim = s.elapsed().as_secs_f32() > 0.14;
        return (!fim, fim);
    }
    if p.aviso {
        // redesenha enquanto entra ou brilha; depois a janela fica parada, sem gastar nada
        p.desenhar();
        return (p.abriu.elapsed().as_secs_f32() < ENTRADA || p.cartoes.iter().any(|c| c.chegou.elapsed().as_secs_f32() < BRILHO), false);
    }
    let entrando = p.abriu.elapsed().as_secs_f32() < 0.2;
    let falta = p.rol_alvo - p.rol;
    if falta != 0.0 {
        p.rol = if falta.abs() < 0.6 { p.rol_alvo } else { p.rol + falta * 0.28 };
        p.desenhar();
    } else {
        let (d, a) = p.janela_animada();
        Tela::mover(p.hwnd, p.pos.0 + d.0, p.pos.1 + d.1, a);
    }
    (entrando || p.rol != p.rol_alvo, false)
}

/// Tira um cartão dos avisos (o último vai embora com a janela, clareando).
fn tirar_cartao(p: &mut Jan, id: u32) {
    if p.cartoes.len() == 1 && p.cartoes[0].nota.id == id {
        p.saindo = Some(Instant::now());
    } else {
        p.cartoes.retain(|c| c.nota.id != id);
        p.hover = None;
        p.arrumar();
        p.desenhar();
    }
}

unsafe fn proc_dentro(aviso: bool, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == tela::WM_QUADRO {
        tela::quadro_recebido(hwnd);
        let (seguir, saiu) = com(aviso, |p| {
            let r = quadro(p);
            p.animando = r.0;
            r
        }).unwrap_or((false, false));
        if !seguir {
            tela::quadros_desligar(hwnd);
        }
        if saiu {
            DestroyWindow(hwnd);
        }
        return 0;
    }
    let xy = || ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match msg {
        WM_MOUSEACTIVATE if aviso => MA_NOACTIVATE as LRESULT,
        WM_TIMER if wp == T_VENCE => {
            // com o mouse em cima, espera
            let venceu = com(aviso, |p| {
                if p.dentro || p.saindo.is_some() {
                    return false;
                }
                let v: Vec<u32> = p.cartoes.iter().filter(|c| c.nasceu.elapsed().as_secs_f32() > DURA).map(|c| c.nota.id).collect();
                for id in v {
                    tirar_cartao(p, id);
                }
                p.saindo.is_some()
            }).unwrap_or(false);
            if venceu {
                animar(aviso);
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy();
            com(aviso, |p| {
                if !p.dentro {
                    p.dentro = true;
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                }
                let novo = p.item_em(x, y);
                if novo != p.hover {
                    p.hover = novo;
                    p.desenhar();
                }
            });
            0
        }
        0x02A3 => {
            com(aviso, |p| {
                p.dentro = false;
                p.hover = None;
                for c in p.cartoes.iter_mut() {
                    c.nasceu = Instant::now(); // saiu de cima: conta o tempo de novo
                }
                p.desenhar();
            });
            0
        }
        WM_MOUSEWHEEL if !aviso => {
            let delta = ((wp >> 16) & 0xffff) as i16 as f32;
            com(aviso, |p| p.rol_alvo = (p.rol_alvo - delta * p.px(100.0) as f32 / 120.0).clamp(0.0, p.max_rol()));
            animar(aviso);
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = xy();
            if let Some(i) = com(aviso, |p| p.item_em(x, y)).flatten() {
                clicar(aviso, hwnd, i);
            }
            0
        }
        WM_KEYDOWN if wp as u16 == VK_ESCAPE => {
            DestroyWindow(hwnd);
            0
        }
        WM_ACTIVATE if !aviso => {
            if (wp & 0xffff) == 0 {
                DestroyWindow(hwnd); // clicou fora: fecha
            }
            0
        }
        WM_DESTROY => {
            tela::quadros_desligar(hwnd);
            KillTimer(hwnd, T_VENCE);
            let j = JANS.with(|c| c.try_borrow_mut().ok().and_then(|mut g| g[aviso as usize].take()));
            if let Some(p) = j {
                for f in [p.fonte, p.fonte_neg, p.fonte_peq, p.fonte_titulo, p.icones, p.icones_peq] {
                    DeleteObject(f);
                }
            }
            // os textos desenhados ficam num cache por fonte: limpa, para não sobrar conteúdo da pessoa nele
            tela::limpar_textos();
            if !aviso {
                FECHOU.with(|f| *f.borrow_mut() = Some(Instant::now()));
                crate::redesenhar_barra();
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn clicar(aviso: bool, hwnd: HWND, item: Item) {
    match item {
        Item::Nota(id) => {
            let aumid = com(aviso, |p| p.cartoes.iter().find(|c| c.nota.id == id).map(|c| c.nota.aumid.clone())).flatten().unwrap_or_default();
            if !aumid.is_empty() && !notif::exemplo() {
                abrir(&format!("shell:AppsFolder\\{aumid}"));
            }
            notif::tirar(&[id]);
            if aviso {
                sair_cartao(id);
            } else {
                unsafe { DestroyWindow(hwnd) };
            }
        }
        Item::Fechar(id) => {
            notif::tirar(&[id]);
            if aviso {
                sair_cartao(id);
            } else {
                atualizar();
            }
        }
        Item::Grupo(i) => {
            let ids = com(aviso, |p| p.titulos.get(i).map(|t| t.ids.clone())).flatten().unwrap_or_default();
            notif::tirar(&ids);
            atualizar();
        }
        Item::Limpar => {
            notif::limpar();
            atualizar();
        }
        Item::Config => {
            unsafe { DestroyWindow(hwnd) };
            crate::pedir_ao_orion("barra/notificacoes");
        }
        Item::Permissao => {
            unsafe { DestroyWindow(hwnd) };
            abrir("ms-settings:privacy-notifications");
        }
    }
    crate::redesenhar_barra();
}

fn sair_cartao(id: u32) {
    let acabou = com(true, |p| {
        tirar_cartao(p, id);
        p.saindo.is_some()
    });
    if acabou.unwrap_or(false) {
        animar(true);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn quebra_de_linha() {
        let m = |s: &str| s.chars().count() as i32;
        assert_eq!(quebrar("um dois tres", 7, 5, &m), ["um dois", "tres"]);
        assert_eq!(quebrar("um\ndois", 20, 5, &m), ["um", "dois"]);
        assert_eq!(quebrar("aaa bbb ccc ddd", 3, 2, &m), ["aaa", "bb…"]);
        assert!(quebrar("", 10, 3, &m).is_empty());
    }

    #[test]
    fn entrada_e_brilho_terminam_parados() {
        assert!(mola(0.0).abs() < 1e-5 && (mola(1.0) - 1.0).abs() < 1e-5);
        assert!((0..100).any(|i| mola(i as f32 / 100.0) > 1.01)); // passa um pouco e volta
        assert_eq!(pulso(BRILHO), 0.0);
        assert!((0..100).all(|i| (0.0..=1.0).contains(&pulso(i as f32 * BRILHO / 100.0))));
    }

    #[test]
    fn sai_do_lado_certo() {
        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let t = (300, 200);
        // barra embaixo: acima do ícone, centrado nele
        assert_eq!(posicionar(&RECT { left: 900, top: 1040, right: 940, bottom: 1080 }, 0, &mon, t, 10, 8), (770, 830));
        // barra em cima: embaixo do ícone, sem sair pela direita
        assert_eq!(posicionar(&RECT { left: 1880, top: 0, right: 1920, bottom: 28 }, 3, &mon, t, 10, 8), (1612, 38));
        // dock na esquerda: à direita do ícone
        assert_eq!(posicionar(&RECT { left: 6, top: 500, right: 60, bottom: 540 }, 1, &mon, t, 10, 8), (70, 420));
    }
}
