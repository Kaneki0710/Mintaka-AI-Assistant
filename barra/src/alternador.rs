//! Alt+Tab, Win+Tab (visão de tarefas) e as janelas de um app agrupado na barra: miniaturas ao vivo no tema da barra.
//! As miniaturas são do próprio Windows (DWM): quem desenha é a placa de vídeo, a barra só diz onde ficam.
use super::*;
use std::rc::Rc;

/// wParam: 1 = próxima (lParam 1 = anterior), 2 = soltou o Alt, 3 = desistiu, 4 = outra tecla (lParam), 5 = Win+Tab.
pub(crate) const WM_ALTERNAR: u32 = WM_APP + 8;
/// O Alt+Tab está em andamento (o gancho do teclado precisa saber).
pub(crate) static TROCANDO: AtomicBool = AtomicBool::new(false);

const T_MOSTRAR: usize = 1;
const T_CONFERIR: usize = 2;

#[derive(Clone, Copy, PartialEq)]
enum Modo {
    Troca,
    Visao,
    Grupo,
}

struct Item {
    hwnd: HWND,
    titulo: String,
    chave: String, // título e programa sem acento, para a pesquisa
    peq: Option<Rc<Vec<u32>>>,
    grande: Option<Rc<Vec<u32>>>,
    prop: f32,
    minimizada: bool,
    mini: isize, // miniatura do DWM (0 = nenhuma)
}

struct Painel {
    hwnd: HWND,
    modo: Modo,
    itens: Vec<Item>,
    vis: Vec<usize>,
    rects: Vec<RECT>,
    sel: usize,
    hover: Option<(usize, bool)>, // (qual, em cima do X)
    filtro: String,
    area: RECT,  // onde pode ficar
    ancora: Option<RECT>, // botão da barra (só no grupo)
    esc: f32,
    fundo: u32,
    destaque: u32,
    texto: u32,
    fonte: HFONT,
    fonte_busca: HFONT,
    glifos: HFONT,
    tela: Option<tela::Tela>,
    aberto_em: Option<Instant>,
    mouse: (i32, i32),
}

impl Drop for Painel {
    fn drop(&mut self) {
        unsafe {
            for i in &self.itens {
                if i.mini != 0 {
                    DwmUnregisterThumbnail(i.mini);
                }
            }
            for f in [self.fonte, self.fonte_busca, self.glifos] {
                DeleteObject(f);
            }
        }
    }
}

thread_local! {
    static PAINEL: RefCell<Option<Painel>> = const { RefCell::new(None) };
}

fn com<R>(f: impl FnOnce(&mut Painel) -> R) -> Option<R> {
    PAINEL.with(|p| p.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

/// Coloca os cartões em linhas centralizadas, do maior tamanho que couber. Devolve (cartões, largura, altura).
fn distribuir(props: &[f32], larg: i32, alt: i32, maior: i32, vao: i32, cab: i32, borda: i32) -> (Vec<RECT>, i32, i32) {
    let mut h = maior.max(24);
    loop {
        let mut linhas: Vec<(i32, Vec<i32>)> = vec![];
        for p in props {
            let l = ((h as f32 * p) as i32 + 2 * borda).min(larg);
            match linhas.last_mut() {
                Some((usado, v)) if *usado + vao + l <= larg => {
                    *usado += vao + l;
                    v.push(l);
                }
                _ => linhas.push((l, vec![l])),
            }
        }
        let ch = h + cab + borda;
        let total = linhas.len() as i32 * (ch + vao) - vao;
        if total <= alt || h <= 24 {
            let maxima = linhas.iter().map(|l| l.0).max().unwrap_or(0);
            let mut v = vec![];
            for (n, (usado, ls)) in linhas.iter().enumerate() {
                let (mut x, y) = ((maxima - usado) / 2, n as i32 * (ch + vao));
                for l in ls {
                    v.push(RECT { left: x, top: y, right: x + l, bottom: y + ch });
                    x += l + vao;
                }
            }
            return (v, maxima, total.max(0));
        }
        h = (h * 9 / 10).max(24);
    }
}

/// Cartão acima (ou abaixo) do atual: o mais perto na linha vizinha.
fn vizinho(rects: &[RECT], atual: usize, desce: bool) -> usize {
    let Some(a) = rects.get(atual) else { return 0 };
    let centro = |r: &RECT| (r.left + r.right) / 2;
    let linha = if desce { rects.iter().map(|r| r.top).filter(|t| *t > a.top).min() } else { rects.iter().map(|r| r.top).filter(|t| *t < a.top).max() };
    linha.and_then(|t| (0..rects.len()).filter(|&i| rects[i].top == t).min_by_key(|&i| (centro(&rects[i]) - centro(a)).abs())).unwrap_or(atual)
}

/// Janelas abertas, a usada por último na frente.
fn janelas_por_uso() -> Vec<Janela> {
    let mut v = listar_janelas(0);
    v.reverse();
    let ocultos: Vec<String> = com_app(|a| a.cfg.ocultos.iter().map(|o| o.to_lowercase()).collect()).unwrap_or_default();
    v.retain(|j| !ocultos.contains(&j.exe));
    v
}

fn proporcao(h: HWND) -> f32 {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        if IsIconic(h) != 0 {
            let mut p: WINDOWPLACEMENT = std::mem::zeroed();
            p.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            GetWindowPlacement(h, &mut p);
            r = p.rcNormalPosition;
        } else {
            GetWindowRect(h, &mut r);
        }
        ((r.right - r.left).max(1) as f32 / (r.bottom - r.top).max(1) as f32).clamp(0.8, 2.2)
    }
}

/// Traz a janela para a frente mesmo quando quem está em foco é outro programa.
fn trazer(h: HWND) {
    unsafe {
        if IsWindow(h) == 0 {
            return;
        }
        if IsIconic(h) != 0 {
            ShowWindowAsync(h, SW_RESTORE);
        }
        apertar(&[0xE8]); // tecla que não existe: o Windows só deixa trocar o foco quem mexeu no teclado por último
        SetForegroundWindow(h);
        if GetForegroundWindow() != h {
            SwitchToThisWindow(h, 1);
        }
    }
}

fn abrir(modo: Modo, so: Option<(Vec<HWND>, RECT)>, volta: bool) {
    let mut js = janelas_por_uso();
    if let Some((hs, _)) = &so {
        js.retain(|j| hs.contains(&j.hwnd));
    }
    if js.is_empty() && modo != Modo::Visao {
        TROCANDO.store(false, Ordering::SeqCst);
        return;
    }
    let ancora = so.map(|s| s.1);
    unsafe {
        let mut mouse: POINT = std::mem::zeroed();
        GetCursorPos(&mut mouse);
        let mon = match &ancora {
            Some(r) => MonitorFromRect(r, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromPoint(mouse, MONITOR_DEFAULTTOPRIMARY),
        };
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let Some((esc, fundo, destaque, texto, face)) = com_app(|a| (a.escala, cor(&a.cfg.cor_fundo, 0x101010), a.destaque(),
                                                                     cor(&a.cfg.cor_texto, 0xffffff), a.face_icones.clone())) else { return };
        let px = |v: f32| (v * esc) as i32;
        let itens: Vec<Item> = js.iter().map(|j| {
            let ic = com_app(|a| a.icone(j.hwnd, &j.exe, &j.app)).unwrap_or(0);
            Item { hwnd: j.hwnd, titulo: j.titulo.clone(), chave: busca::normalizar(&format!("{} {}", j.titulo, nome_do_exe(&j.exe))),
                   peq: tela::icone(ic, px(18.0)), grande: tela::icone(ic, px(48.0)), prop: proporcao(j.hwnd),
                   minimizada: IsIconic(j.hwnd) != 0, mini: 0 }
        }).collect();
        // Alt+Tab começa na janela anterior (a primeira é a que já está em foco)
        let n = itens.len();
        let sel = match modo {
            Modo::Troca if volta => n - 1,
            Modo::Troca if itens[0].hwnd == GetForegroundWindow() => 1 % n,
            _ => 0,
        };
        let inst = GetModuleHandleW(std::ptr::null());
        let classe = w("OrionAlternador");
        let wc = WNDCLASSW { style: CS_DROPSHADOW, lpfnWndProc: Some(proc_alternador), cbClsExtra: 0, cbWndExtra: 0, hInstance: inst, hIcon: 0,
                             hCursor: LoadCursorW(0, IDC_ARROW), hbrBackground: 0, lpszMenuName: std::ptr::null(), lpszClassName: classe.as_ptr() };
        RegisterClassW(&wc);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | if modo == Modo::Troca { WS_EX_NOACTIVATE } else { 0 };
        let hwnd = CreateWindowExW(ex, classe.as_ptr(), w("Janelas abertas").as_ptr(), WS_POPUP, 0, 0, 10, 10, 0, 0, inst, std::ptr::null());
        if hwnd == 0 {
            TROCANDO.store(false, Ordering::SeqCst);
            return;
        }
        let canto: u32 = 2; // Windows 11: cantos arredondados (o 10 ignora)
        DwmSetWindowAttribute(hwnd, 33, &canto as *const _ as *const c_void, 4);
        SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
        let (ui, face) = (w(&fonte_ui()), w(&face));
        let fonte = |tam: f32, peso: i32, f: &Vec<u16>| CreateFontW(-px(tam), 0, 0, 0, peso, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, f.as_ptr());
        let p = Painel { hwnd, modo, vis: (0..n).collect(), itens, rects: vec![], sel, hover: None, filtro: String::new(), area: mi.rcWork, ancora,
                         esc, fundo, destaque, texto, fonte: fonte(12.5, 400, &ui), fonte_busca: fonte(15.0, 400, &ui), glifos: fonte(11.0, 400, &face),
                         tela: None, aberto_em: None, mouse: (mouse.x, mouse.y) };
        PAINEL.with(|c| *c.borrow_mut() = Some(p));
        if modo == Modo::Troca {
            SetTimer(hwnd, T_MOSTRAR, 60, None); // toque rápido no Alt+Tab: só troca, sem piscar o painel
        } else {
            mostrar();
        }
        SetTimer(hwnd, T_CONFERIR, 250, None);
    }
}

fn mostrar() {
    let Some((h, foco)) = com(|p| {
        for i in p.itens.iter_mut().filter(|i| !i.minimizada) {
            unsafe {
                if DwmRegisterThumbnail(p.hwnd, i.hwnd, &mut i.mini) != 0 {
                    i.mini = 0;
                }
            }
        }
        p.aberto_em = Some(Instant::now());
        p.arrumar();
        p.desenhar();
        (p.hwnd, p.modo != Modo::Troca)
    }) else { return };
    unsafe {
        ShowWindow(h, SW_SHOWNOACTIVATE);
        if foco {
            trazer(h);
            SetFocus(h);
            menu::barras_na_frente();
        }
    }
    tela::quadros_ligar(h);
}

impl Painel {
    fn px(&self, v: f32) -> i32 {
        (v * self.esc) as i32
    }

    fn cab(&self) -> i32 {
        self.px(32.0)
    }

    /// Tamanho e lugar da janela, dos cartões e das miniaturas.
    fn arrumar(&mut self) {
        let props: Vec<f32> = self.vis.iter().map(|&i| self.itens[i].prop).collect();
        let (al, aa) = (self.area.right - self.area.left, self.area.bottom - self.area.top);
        let (vao, borda) = (self.px(10.0), self.px(8.0));
        let (x, y, l, a, ox, oy);
        if self.modo == Modo::Visao {
            let topo = self.px(84.0);
            let (v, cl, ca) = distribuir(&props, al - self.px(80.0), aa - topo - self.px(24.0), self.px(300.0), self.px(16.0), self.cab(), borda);
            self.rects = v;
            (x, y, l, a) = (self.area.left, self.area.top, al, aa);
            (ox, oy) = ((al - cl) / 2, topo + ((aa - topo - self.px(24.0) - ca) / 2).max(0));
        } else {
            let m = self.px(14.0);
            let maior = self.px(if self.modo == Modo::Troca { 150.0 } else { 120.0 });
            let (v, cl, ca) = distribuir(&props, al * 82 / 100, aa * 80 / 100, maior, vao, self.cab(), borda);
            self.rects = v;
            (l, a, ox, oy) = (cl + 2 * m, ca + 2 * m, m, m);
            match &self.ancora {
                Some(b) => {
                    // encostado no botão da barra: em cima dele, ou embaixo com a barra no topo
                    let folga = self.px(8.0);
                    let sobe = (b.top + b.bottom) / 2 > (self.area.top + self.area.bottom) / 2;
                    x = ((b.left + b.right - l) / 2).clamp(self.area.left + folga, (self.area.right - l - folga).max(self.area.left + folga));
                    y = (if sobe { b.top - a - folga } else { b.bottom + folga }).clamp(self.area.top + folga, (self.area.bottom - a - folga).max(self.area.top + folga));
                }
                None => (x, y) = (self.area.left + (al - l) / 2, self.area.top + (aa - a) / 2),
            }
        }
        for r in &mut self.rects {
            *r = RECT { left: r.left + ox, top: r.top + oy, right: r.right + ox, bottom: r.bottom + oy };
        }
        unsafe { SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, l, a, SWP_NOACTIVATE) };
        if self.tela.as_ref().map(|t| (t.w, t.h)) != Some((l, a)) {
            self.tela = Some(tela::Tela::nova(l, a));
        }
        for i in 0..self.itens.len() {
            let onde = self.vis.iter().position(|&v| v == i).map(|k| self.miolo(k));
            self.por_miniatura(i, onde);
        }
    }

    /// Parte do cartão onde fica a imagem da janela.
    fn miolo(&self, k: usize) -> RECT {
        let (r, b) = (self.rects[k], self.px(8.0));
        RECT { left: r.left + b, top: r.top + self.cab(), right: r.right - b, bottom: r.bottom - b }
    }

    fn por_miniatura(&self, i: usize, onde: Option<RECT>) {
        let it = &self.itens[i];
        if it.mini == 0 {
            return;
        }
        unsafe {
            let mut d: DWM_THUMBNAIL_PROPERTIES = std::mem::zeroed();
            d.dwFlags = DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY;
            d.opacity = 255;
            if let Some(m) = onde {
                let mut s: SIZE = std::mem::zeroed();
                DwmQueryThumbnailSourceSize(it.mini, &mut s);
                let (ml, ma) = (m.right - m.left, m.bottom - m.top);
                let k = (ml as f32 / s.cx.max(1) as f32).min(ma as f32 / s.cy.max(1) as f32);
                let (l, a) = ((s.cx as f32 * k) as i32, (s.cy as f32 * k) as i32);
                let (x, y) = (m.left + (ml - l) / 2, m.top + (ma - a) / 2);
                d.fVisible = 1;
                d.rcDestination = RECT { left: x, top: y, right: x + l, bottom: y + a };
            }
            DwmUpdateThumbnailProperties(it.mini, &d);
        }
    }

    fn desenhar(&mut self) {
        let Some(mut t) = self.tela.take() else { return };
        let (l, a) = (t.w as f32, t.h as f32);
        let fundo = misturar(self.fundo, 0x202020, 0.35);
        let apagado = misturar(self.texto, fundo, 0.42);
        t.caixa(0.0, 0.0, l, a, 0.0, fundo, 1.0);
        if self.modo == Modo::Visao {
            let (bl, ba) = (self.px(420.0), self.px(40.0));
            let (x, y) = ((t.w - bl) / 2, self.px(24.0));
            t.caixa(x as f32, y as f32, (x + bl) as f32, (y + ba) as f32, self.px(6.0) as f32, misturar(fundo, 0xffffff, 0.07), 1.0);
            t.contorno(x as f32, y as f32, (x + bl) as f32, (y + ba) as f32, self.px(6.0) as f32, if self.filtro.is_empty() { apagado } else { self.destaque }, 0.6);
            t.texto("\u{E721}", self.glifos, RECT { left: x, top: y, right: x + ba, bottom: y + ba }, 1, apagado, 1.0);
            let r = RECT { left: x + ba, top: y, right: x + bl - self.px(12.0), bottom: y + ba };
            if self.filtro.is_empty() {
                t.texto("Digite para achar uma janela", self.fonte_busca, r, 0, apagado, 1.0);
            } else {
                let fim = r.left + t.texto(&self.filtro, self.fonte_busca, r, 0, self.texto, 1.0) + self.px(2.0);
                t.caixa(fim as f32, (y + self.px(11.0)) as f32, (fim + 1) as f32, (y + ba - self.px(11.0)) as f32, 0.0, self.destaque, 1.0);
            }
            if self.vis.is_empty() {
                let s = if self.filtro.is_empty() { "Nenhuma janela aberta" } else { "Nenhuma janela com esse nome. Enter procura no menu Iniciar." };
                t.texto(s, self.fonte_busca, RECT { left: 0, top: self.px(84.0), right: t.w, bottom: t.h }, 1, apagado, 1.0);
            }
        } else {
            t.contorno(0.0, 0.0, l, a, 0.0, misturar(fundo, 0xffffff, 0.18), 1.0);
        }
        let raio = self.px(6.0) as f32;
        for (k, &i) in self.vis.iter().enumerate() {
            let (r, it) = (self.rects[k], &self.itens[i]);
            let (x0, y0, x1, y1) = (r.left as f32, r.top as f32, r.right as f32, r.bottom as f32);
            let (sel, em_cima) = (k == self.sel, self.hover.map(|h| h.0) == Some(k));
            let c = if sel { misturar(fundo, self.destaque, 0.20) } else { misturar(fundo, 0xffffff, if em_cima { 0.12 } else { 0.05 }) };
            t.caixa(x0, y0, x1, y1, raio, c, 1.0);
            if sel {
                t.contorno(x0, y0, x1, y1, raio, self.destaque, 1.0);
                t.contorno(x0 + 1.0, y0 + 1.0, x1 - 1.0, y1 - 1.0, raio - 1.0, self.destaque, 1.0);
            }
            let (cab, ic) = (self.cab(), self.px(18.0));
            if let Some(img) = &it.peq {
                t.imagem(img, ic, ic, r.left + self.px(9.0), r.top + (cab - ic) / 2, 1.0);
            }
            let dir = r.right - if em_cima { cab } else { self.px(8.0) };
            t.texto(&it.titulo, self.fonte, RECT { left: r.left + self.px(34.0), top: r.top, right: dir, bottom: r.top + cab }, 0, self.texto, 1.0);
            if em_cima {
                let b = self.fechar_de(k);
                let no_x = self.hover == Some((k, true));
                if no_x {
                    t.caixa(b.left as f32, b.top as f32, b.right as f32, b.bottom as f32, self.px(4.0) as f32, 0x2311e8, 1.0);
                }
                t.texto("\u{E8BB}", self.glifos, b, 1, if no_x { 0xffffff } else { self.texto }, 1.0);
            }
            if it.mini == 0 {
                // minimizada: o Windows não guarda a imagem dela, fica o ícone grande
                let (m, g) = (self.miolo(k), self.px(48.0));
                t.caixa(m.left as f32, m.top as f32, m.right as f32, m.bottom as f32, self.px(3.0) as f32, misturar(fundo, 0x000000, 0.25), 1.0);
                if let (Some(img), true) = (&it.grande, m.bottom - m.top > g) {
                    t.imagem(img, g, g, (m.left + m.right - g) / 2, (m.top + m.bottom - g) / 2, 1.0);
                }
            }
        }
        self.tela = Some(t);
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn fechar_de(&self, k: usize) -> RECT {
        let (r, l) = (self.rects[k], self.px(24.0));
        let m = (self.cab() - l) / 2;
        RECT { left: r.right - l - m, top: r.top + m, right: r.right - m, bottom: r.top + m + l }
    }

    fn em(&self, x: i32, y: i32) -> Option<(usize, bool)> {
        let dentro = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        self.rects.iter().take(self.vis.len()).position(dentro).map(|k| (k, dentro(&self.fechar_de(k))))
    }

    fn filtrar(&mut self) {
        let q = busca::normalizar(&self.filtro);
        self.vis = (0..self.itens.len()).filter(|&i| q.split_whitespace().all(|p| self.itens[i].chave.contains(p))).collect();
        self.sel = self.sel.min(self.vis.len().saturating_sub(1));
        self.hover = None;
        if self.aberto_em.is_some() {
            self.arrumar();
            self.desenhar();
        }
    }

    fn mover_para(&mut self, k: usize) {
        if k != self.sel && k < self.vis.len() {
            self.sel = k;
            if self.aberto_em.is_some() {
                self.desenhar();
            }
        }
    }

    fn andar(&mut self, passo: i32) {
        let n = self.vis.len() as i32;
        if n > 0 {
            self.mover_para((self.sel as i32 + passo).rem_euclid(n) as usize);
        }
    }

    /// Tira as janelas que fecharam. true = não sobrou nenhuma.
    fn conferir(&mut self) -> bool {
        let antes = self.itens.len();
        self.itens.retain(|i| {
            let viva = unsafe { IsWindow(i.hwnd) != 0 && IsWindowVisible(i.hwnd) != 0 };
            if !viva && i.mini != 0 {
                unsafe { DwmUnregisterThumbnail(i.mini) };
            }
            viva
        });
        if self.itens.len() != antes {
            self.filtrar();
        }
        self.itens.is_empty()
    }
}

/// Fecha o painel e, se pedido, vai para a janela escolhida.
fn terminar(ir: bool) {
    TROCANDO.store(false, Ordering::SeqCst);
    let Some(p) = PAINEL.with(|c| c.try_borrow_mut().ok().and_then(|mut g| g.take())) else { return };
    let alvo = p.vis.get(p.sel).map(|&i| p.itens[i].hwnd).filter(|_| ir);
    let h = p.hwnd;
    tela::quadros_desligar(h);
    if let Some(a) = alvo {
        trazer(a);
    }
    drop(p);
    unsafe { DestroyWindow(h) };
}

pub(crate) fn fechar() {
    terminar(false);
}

fn fechar_janela(k: usize) {
    if let Some(h) = com(|p| p.vis.get(k).map(|&i| p.itens[i].hwnd)).flatten() {
        unsafe { PostMessageW(h, WM_CLOSE, 0, 0) };
    }
}

fn tecla_apertada(vk: u16) {
    match vk {
        VK_ESCAPE => fechar(),
        VK_RETURN => {
            let nada = com(|p| (p.vis.is_empty() && !p.filtro.is_empty()).then(|| p.filtro.clone())).flatten();
            match nada {
                Some(q) => {
                    fechar();
                    abrir_menu_iniciar();
                    menu::pesquisar(&q);
                }
                None => terminar(true),
            }
        }
        VK_DELETE => {
            if let Some(k) = com(|p| p.sel) {
                fechar_janela(k);
            }
        }
        VK_LEFT => { com(|p| p.andar(-1)); }
        VK_RIGHT => { com(|p| p.andar(1)); }
        VK_TAB => { com(|p| p.andar(if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 { -1 } else { 1 })); }
        VK_UP | VK_DOWN => { com(|p| { let k = vizinho(&p.rects, p.sel, vk == VK_DOWN); p.mover_para(k) }); }
        _ => {}
    }
}

/// Pedido do gancho do teclado.
pub(crate) fn pedido(wp: WPARAM, lp: LPARAM) {
    let modo = com(|p| p.modo);
    match wp {
        1 if modo == Some(Modo::Troca) => { com(|p| p.andar(if lp != 0 { -1 } else { 1 })); }
        1 => {
            fechar();
            TROCANDO.store(true, Ordering::SeqCst);
            menu::fechar();
            abrir(Modo::Troca, None, lp != 0);
        }
        2 if modo == Some(Modo::Troca) => terminar(true),
        3 if modo == Some(Modo::Troca) => fechar(),
        4 if modo == Some(Modo::Troca) => tecla_apertada(lp as u16),
        5 => visao(),
        _ => {}
    }
}

/// Win+Tab ou "Visão de tarefas" no menu da barra: abre, e de novo fecha.
pub(crate) fn visao() {
    let aberta = com(|p| p.modo) == Some(Modo::Visao);
    fechar();
    if !aberta {
        menu::fechar();
        abrir(Modo::Visao, None, false);
    }
}

/// Clique num app com várias janelas na barra.
pub(crate) fn grupo(janelas: Vec<HWND>, botao: RECT) {
    let aberto = com(|p| p.modo == Modo::Grupo && p.itens.iter().any(|i| janelas.contains(&i.hwnd))).unwrap_or(false);
    fechar();
    if !aberto {
        abrir(Modo::Grupo, Some((janelas, botao)), false);
    }
}

unsafe extern "system" fn proc_alternador(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(|| dentro(hwnd, msg, wp, lp)) {
        Ok(r) => r,
        Err(_) => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn dentro(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            com(|p| if let Some(t) = &p.tela { t.copiar_para(dc) });
            EndPaint(hwnd, &ps);
            0
        }
        tela::WM_QUADRO => {
            tela::quadro_recebido(hwnd);
            // aparece em 90 ms, no ritmo do monitor
            let k = com(|p| p.aberto_em.map(|t| (t.elapsed().as_secs_f32() / 0.09).min(1.0))).flatten().unwrap_or(1.0);
            SetLayeredWindowAttributes(hwnd, 0, ((1.0 - (1.0 - k) * (1.0 - k)) * 255.0) as u8, LWA_ALPHA);
            if k >= 1.0 {
                tela::quadros_desligar(hwnd);
            }
            0
        }
        WM_TIMER if wp == T_MOSTRAR => {
            KillTimer(hwnd, T_MOSTRAR);
            mostrar();
            0
        }
        WM_TIMER => {
            // o Alt foi solto sem a barra saber (tela de senha, janela de administrador): não fica preso na tela
            let solto = GetAsyncKeyState(VK_MENU as i32) >= 0 && std::env::var_os("ORION_ALTERNAR_TESTE").is_none();
            if com(|p| p.modo) == Some(Modo::Troca) && solto {
                terminar(true);
            } else if com(|p| p.conferir() && p.modo != Modo::Visao).unwrap_or(false) {
                fechar();
            }
            0
        }
        WM_MOUSEMOVE => {
            let mut c: POINT = std::mem::zeroed();
            GetCursorPos(&mut c);
            com(|p| {
                if p.mouse == (c.x, c.y) {
                    return; // o painel abriu embaixo do mouse parado: não conta
                }
                p.mouse = (-1, -1);
                let h = p.em(x, y);
                if h != p.hover {
                    p.hover = h;
                    p.desenhar();
                }
            });
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            0
        }
        WM_SAIU_MOUSE => {
            com(|p| if p.hover.take().is_some() { p.desenhar() });
            0
        }
        WM_MOUSEACTIVATE if com(|p| p.modo) == Some(Modo::Troca) => MA_NOACTIVATE as LRESULT,
        WM_LBUTTONUP | WM_MBUTTONUP => {
            match com(|p| p.em(x, y)).flatten() {
                Some((k, no_x)) if no_x || msg == WM_MBUTTONUP => fechar_janela(k),
                Some((k, _)) => {
                    com(|p| p.sel = k);
                    terminar(true);
                }
                None if com(|p| p.modo) == Some(Modo::Visao) && msg == WM_LBUTTONUP => fechar(),
                None => {}
            }
            0
        }
        WM_KEYDOWN => {
            tecla_apertada(wp as u16);
            0
        }
        WM_CHAR => {
            com(|p| {
                if p.modo != Modo::Visao {
                    return;
                }
                match char::from_u32(wp as u32) {
                    Some('\u{8}') => { p.filtro.pop(); }
                    Some(c) if !c.is_control() && p.filtro.chars().count() < 60 => p.filtro.push(c),
                    _ => return,
                }
                p.sel = 0;
                p.filtrar();
            });
            0
        }
        WM_ACTIVATE if wp & 0xffff == 0 => {
            // clicou fora: fecha
            if com(|p| p.modo != Modo::Troca).unwrap_or(false) {
                fechar();
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cartoes_cabem_na_tela() {
        for n in [1usize, 2, 7, 25, 60] {
            let (v, l, a) = distribuir(&vec![1.78; n], 1500, 800, 150, 10, 32, 8);
            assert_eq!(v.len(), n);
            assert!(l <= 1500 && a <= 800, "{n} janelas: {l}x{a}");
            assert!(v.iter().all(|r| r.left >= 0 && r.right <= l && r.bottom <= a));
            assert!(v.windows(2).all(|p| p[0].top < p[1].top || p[0].right < p[1].left)); // ninguém em cima de ninguém
        }
        assert_eq!(distribuir(&[], 1500, 800, 150, 10, 32, 8).0.len(), 0);
    }

    #[test]
    fn setas_para_cima_e_para_baixo() {
        let (v, _, _) = distribuir(&[1.5; 7], 1000, 900, 150, 10, 32, 8); // 4 por linha: 4 + 3
        assert_eq!(v.iter().filter(|r| r.top == v[0].top).count() + v.iter().filter(|r| r.top == v[6].top).count(), 7);
        let baixo = vizinho(&v, 0, true);
        assert!(v[baixo].top > v[0].top);
        assert_eq!(vizinho(&v, baixo, true), baixo); // não tem linha embaixo: fica
        assert_eq!(v[vizinho(&v, baixo, false)].top, v[0].top);
    }
}
