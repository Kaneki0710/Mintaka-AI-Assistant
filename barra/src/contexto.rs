//! Menu de contexto próprio (botão direito), no estilo do Windows 11: cantos arredondados, sombra,
//! ícones, marcadores, submenus e animação de abrir. Funciona como o TrackPopupMenu: espera a escolha
//! e devolve o número do item (0 = nada).

use crate::tela::{self, Tela};
use crate::w;
use std::cell::RefCell;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone)]
pub struct Item {
    pub id: usize,
    pub texto: String,
    pub glifo: &'static str,
    pub marcado: Option<bool>, // Some(true) = ✓ ligado
    pub ativo: bool,
    pub sub: Vec<Item>,
    pub perigo: bool,          // vermelho (fechar, apagar...)
    pub detalhe: String,       // cabeçalho: linha de baixo, menor
    pub foto: Option<(std::rc::Rc<Vec<u32>>, i32)>, // cabeçalho: foto redonda (pixels, lado)
}

impl Item {
    pub fn novo(id: usize, texto: &str, glifo: &'static str) -> Item {
        Item { id, texto: texto.into(), glifo, marcado: None, ativo: true, sub: vec![], perigo: false, detalhe: String::new(), foto: None }
    }
    pub fn marca(id: usize, texto: &str, ligado: bool) -> Item {
        Item { marcado: Some(ligado), ..Item::novo(id, texto, "") }
    }
    pub fn sub(texto: &str, glifo: &'static str, itens: Vec<Item>) -> Item {
        Item { sub: itens, ..Item::novo(0, texto, glifo) }
    }
    /// Cartão no topo do menu (foto, nome e uma linha menor). Não é clicável.
    pub fn cabecalho(texto: &str, detalhe: &str, foto: Option<(std::rc::Rc<Vec<u32>>, i32)>) -> Item {
        Item { detalhe: detalhe.into(), foto, ..Item::novo(usize::MAX - 1, texto, "") }
    }
    /// Cabeçalho de aviso: ícone na bolinha em vez da foto.
    pub fn aviso(texto: &str, detalhe: &str, glifo: &'static str) -> Item {
        Item { glifo, ..Item::cabecalho(texto, detalhe, None) }
    }
    pub fn separador() -> Item {
        Item::novo(usize::MAX, "", "")
    }
    pub fn perigoso(mut self) -> Item {
        self.perigo = true;
        self
    }
    #[allow(dead_code)]
    pub fn desligado(mut self) -> Item {
        self.ativo = false;
        self
    }
    fn e_sep(&self) -> bool {
        self.id == usize::MAX
    }
    fn e_cab(&self) -> bool {
        self.id == usize::MAX - 1
    }
}

#[derive(Clone, Copy)]
pub struct Estilo {
    pub fundo: u32,
    pub destaque: u32,
    pub texto: u32,
    pub esc: f32,
}

struct Menu {
    hwnd: HWND,
    itens: Vec<Item>,
    areas: Vec<RECT>,
    hover: Option<usize>,
    hover_anim: Vec<f32>,
    abriu: Instant,
    pos: (i32, i32),
    tam: (i32, i32),
    filho: Option<usize>, // índice do submenu aberto
    nivel: usize,
    base: Vec<u32>,
    ultimo_quadro: Instant,
    vidro: crate::desenho::Vidro,
}

thread_local! {
    static PILHA: RefCell<Vec<Menu>> = const { RefCell::new(Vec::new()) };
    static ESTILO: RefCell<Option<Estilo>> = const { RefCell::new(None) };
    static ESCOLHA: RefCell<Option<usize>> = const { RefCell::new(None) };
    static FIM: RefCell<bool> = const { RefCell::new(false) };
    static FONTES: RefCell<(HFONT, HFONT, HFONT)> = const { RefCell::new((0, 0, 0)) };
    // menu "ao vivo": a cada 1 s pede os textos novos (id, texto) e redesenha (ex.: uso da CPU)
    static VIVO: RefCell<Option<Box<dyn Fn() -> Vec<(usize, String)>>>> = const { RefCell::new(None) };
}

const SOMBRA: i32 = 14; // espaço em volta para a sombra suave

fn px(v: f32) -> i32 {
    let e = ESTILO.with(|e| e.borrow().map(|s| s.esc).unwrap_or(1.0));
    (v * e).round() as i32
}

fn medidas(itens: &[Item]) -> (i32, i32, Vec<RECT>) {
    let (fonte, _, _) = FONTES.with(|f| *f.borrow());
    let mut larg = px(200.0);
    for it in itens {
        let (tw, _) = tela::medir(&it.texto, fonte);
        let (dw, _) = tela::medir(&it.detalhe, fonte);
        larg = larg.max(tw.max(dw) + px(96.0));
    }
    let larg = larg.min(px(420.0));
    let mut y = px(4.0) + SOMBRA;
    let mut areas = vec![];
    for it in itens {
        let h = if it.e_sep() { px(9.0) } else if it.e_cab() { px(62.0) } else { px(34.0) };
        areas.push(RECT { left: SOMBRA + px(4.0), top: y, right: SOMBRA + larg - px(4.0), bottom: y + h });
        y += h;
    }
    (larg + 2 * SOMBRA, y + px(4.0) + SOMBRA, areas)
}

/// Igual ao `mostrar`, mas os textos dos itens se atualizam a cada 1 s com o que `textos` devolver.
pub fn mostrar_vivo(dono: HWND, itens: Vec<Item>, x: i32, y: i32, estilo: Estilo, textos: impl Fn() -> Vec<(usize, String)> + 'static) -> usize {
    VIVO.with(|v| *v.borrow_mut() = Some(Box::new(textos)));
    let r = mostrar(dono, itens, x, y, estilo);
    VIVO.with(|v| *v.borrow_mut() = None);
    r
}

fn atualizar_vivo() {
    let Some(novos) = VIVO.with(|v| v.borrow().as_ref().map(|f| f())) else { return };
    let hs: Vec<HWND> = PILHA.with(|p| {
        let mut p = p.borrow_mut();
        for m in p.iter_mut() {
            for it in m.itens.iter_mut() {
                if let Some((_, t)) = novos.iter().find(|(id, _)| *id == it.id) {
                    it.texto = t.clone();
                }
            }
        }
        p.iter().map(|m| m.hwnd).collect()
    });
    for h in hs {
        desenhar(h);
    }
}

/// Mostra o menu no ponto (x, y da tela) e espera a escolha. Devolve 0 se fechou sem escolher.
pub fn mostrar(dono: HWND, itens: Vec<Item>, x: i32, y: i32, estilo: Estilo) -> usize {
    if itens.is_empty() || acabou_de_fechar_aqui() {
        return 0;
    }
    ESTILO.with(|e| *e.borrow_mut() = Some(estilo));
    ESCOLHA.with(|e| *e.borrow_mut() = None);
    FIM.with(|f| *f.borrow_mut() = false);
    unsafe {
        let ui = w(&crate::desenho::fonte_ui());
        let mut face = w("Segoe Fluent Icons");
        // sem a fonte do Windows 11, usa a do Windows 10
        {
            let dc = GetDC(0);
            let f = CreateFontW(-16, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, face.as_ptr());
            let ant = SelectObject(dc, f);
            let mut buf = [0u16; 64];
            let n = GetTextFaceW(dc, 64, buf.as_mut_ptr());
            SelectObject(dc, ant);
            DeleteObject(f);
            ReleaseDC(0, dc);
            if !String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]).eq_ignore_ascii_case("Segoe Fluent Icons") {
                face = w("Segoe MDL2 Assets");
            }
        }
        let q = ANTIALIASED_QUALITY as u32;
        FONTES.with(|f| {
            *f.borrow_mut() = (
                CreateFontW(-px(12.5), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, ui.as_ptr()),
                CreateFontW(-px(14.0), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, face.as_ptr()),
                CreateFontW(-px(10.0), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, face.as_ptr()),
            )
        });
        let inst = GetModuleHandleW(std::ptr::null());
        let classe = w("OrionContexto");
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
        abrir_nivel(itens, x, y, 0, None);
        // espera a escolha (como um menu normal do Windows)
        let mut msg: MSG = std::mem::zeroed();
        let mut saiu = false;
        while !FIM.with(|f| *f.borrow()) {
            let r = GetMessageW(&mut msg, 0, 0, 0);
            if r <= 0 {
                saiu = true; // pediram para fechar o programa no meio do menu
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let escolha = ESCOLHA.with(|e| e.borrow_mut().take());
        fechar_tudo();
        if saiu {
            PostQuitMessage(msg.wParam as i32); // devolve o "fechar" para o laço principal
        }
        ESCOLHA.with(|e| *e.borrow_mut() = escolha);
        FONTES.with(|f| {
            let (a, b, c) = *f.borrow();
            DeleteObject(a);
            DeleteObject(b);
            DeleteObject(c);
        });
        let _ = dono;
    }
    ESCOLHA.with(|e| e.borrow_mut().take()).unwrap_or(0)
}

fn abrir_nivel(itens: Vec<Item>, x: i32, y: i32, nivel: usize, lado: Option<RECT>) {
    let (larg, alt, areas) = medidas(&itens);
    unsafe {
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let t = mi.rcWork;
        let (mut px0, mut py0) = (x - SOMBRA, y - SOMBRA);
        if let Some(r) = lado {
            // submenu: ao lado do item (ou do outro lado, se não couber)
            px0 = r.right - SOMBRA + 2;
            py0 = r.top - SOMBRA - px(4.0);
            if px0 + larg > t.right {
                px0 = r.left - larg + SOMBRA - 2;
            }
        } else {
            if px0 + larg > t.right {
                px0 = x - larg + SOMBRA;
            }
            if py0 + alt > t.bottom {
                py0 = y - alt + SOMBRA; // abre para cima (barra embaixo)
            }
        }
        px0 = px0.clamp(t.left - SOMBRA, t.right - larg + SOMBRA);
        py0 = py0.clamp(t.top - SOMBRA, t.bottom - alt + SOMBRA);
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED, w("OrionContexto").as_ptr(),
                                   w("Menu").as_ptr(), WS_POPUP, px0, py0, larg, alt, 0, 0,
                                   GetModuleHandleW(std::ptr::null()), std::ptr::null());
        if hwnd == 0 {
            return;
        }
        let n = itens.len();
        PILHA.with(|p| p.borrow_mut().push(Menu { hwnd, itens, areas, hover: None, hover_anim: vec![0.0; n], abriu: Instant::now(),
                                                pos: (px0, py0), tam: (larg, alt), filho: None, nivel, base: vec![],
                                                ultimo_quadro: Instant::now(), vidro: Default::default() }));
        desenhar(hwnd);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if nivel == 0 {
            SetForegroundWindow(hwnd);
            SetTimer(hwnd, 2, 20, None); // clique fora do menu fecha (mesmo se o Windows não deixar pegar o foco)
            if VIVO.with(|v| v.borrow().is_some()) {
                SetTimer(hwnd, 3, 1000, None);
            }
        }
        tela::quadros_ligar(hwnd);
    }
}

fn fechar_tudo() {
    let hs: Vec<HWND> = PILHA.with(|p| p.borrow_mut().drain(..).map(|m| m.hwnd).collect());
    for h in hs {
        unsafe { DestroyWindow(h) };
    }
}

fn fechar_acima(nivel: usize) {
    let hs: Vec<HWND> = PILHA.with(|p| {
        let mut p = p.borrow_mut();
        let mut v = vec![];
        while p.len() > nivel + 1 {
            v.push(p.pop().unwrap().hwnd);
        }
        if let Some(m) = p.get_mut(nivel) {
            m.filho = None;
        }
        v
    });
    for h in hs {
        unsafe { DestroyWindow(h) };
    }
}

fn terminar(escolha: Option<usize>) {
    // a primeira decisão vale: ao fechar, o menu perde o foco e isso não pode apagar o que você clicou
    if FIM.with(|f| *f.borrow()) {
        return;
    }
    ESCOLHA.with(|e| *e.borrow_mut() = escolha);
    FIM.with(|f| *f.borrow_mut() = true);
    unsafe { PostMessageW(0, WM_NULL, 0, 0) };
}

fn indice(hwnd: HWND) -> Option<usize> {
    PILHA.with(|p| p.borrow().iter().position(|m| m.hwnd == hwnd))
}

fn desenhar(hwnd: HWND) {
    let Some(i) = indice(hwnd) else { return };
    let Some(est) = ESTILO.with(|e| *e.borrow()) else { return };
    let (fonte, fonte_ic, fonte_peq) = FONTES.with(|f| *f.borrow());
    // desenha com a lista emprestada, mas entrega para a janela DEPOIS de devolver
    // (entregar mexe na janela, e o Windows chama o proc_menu na hora, que também olha a lista)
    let pronto = PILHA.with(|p| {
        let mut p = p.borrow_mut();
        let m = &mut p[i];
        let (larg, alt) = m.tam;
        let mut t = Tela::nova(larg, alt);
        let k = (m.abriu.elapsed().as_secs_f32() / 0.14).min(1.0);
        let suave = 1.0 - (1.0 - k).powi(3);
        let desce_janela = ((1.0 - suave) * px(8.0) as f32) as i32; // entra deslizando um pouquinho
        let desce = 0;
        let fundo = crate::misturar(est.fundo, 0x2b2b2b, 0.55);
        let raio = px(8.0) as f32;
        let (x0, y0, x1, y1) = (SOMBRA as f32, (SOMBRA + desce) as f32, (larg - SOMBRA) as f32, (alt - SOMBRA + desce) as f32);
        if m.base.is_empty() {
            // sombra suave (várias camadas bem transparentes): desenhada uma vez só
            for s in (1..=SOMBRA).rev() {
                let a = 0.035 * (1.0 - s as f32 / SOMBRA as f32).powi(2) * 3.0;
                t.caixa(x0 - s as f32 * 0.6, y0 - s as f32 * 0.3, x1 + s as f32 * 0.6, y1 + s as f32 * 0.9, raio + s as f32, 0, a);
            }
            t.caixa(x0, y0, x1, y1, raio, fundo, crate::desenho::opac_paineis());
            t.contorno(x0, y0, x1, y1, raio, crate::misturar(fundo, 0xffffff, 0.14), 1.0);
            m.base = t.pixels().to_vec();
        } else {
            t.copiar_de(&m.base);
        }
        for (j, it) in m.itens.iter().enumerate() {
            let mut r = m.areas[j];
            r.top += desce;
            r.bottom += desce;
            if it.e_sep() {
                let yy = ((r.top + r.bottom) / 2) as f32;
                t.caixa(r.left as f32 + px(8.0) as f32, yy, r.right as f32 - px(8.0) as f32, yy + 1.0, 0.0, crate::misturar(fundo, 0xffffff, 0.12), 1.0);
                continue;
            }
            if it.e_cab() {
                // cartão do perfil: fundo levemente mais claro, foto, nome e detalhe
                t.caixa(r.left as f32, r.top as f32 + 2.0, r.right as f32, r.bottom as f32 - 2.0, px(6.0) as f32,
                        crate::misturar(fundo, 0xffffff, 0.05), 1.0);
                let lado = px(40.0);
                let (fx, fy) = (r.left + px(10.0), (r.top + r.bottom - lado) / 2);
                match &it.foto {
                    Some((img, n)) => t.imagem(img, *n, *n, fx + (lado - *n) / 2, fy + (lado - *n) / 2, 1.0),
                    None => {
                        let rr = lado as f32 / 2.0;
                        let (cx, cy) = (fx as f32 + rr, fy as f32 + rr);
                        t.caixa(cx - rr, cy - rr, cx + rr, cy + rr, rr, crate::misturar(fundo, est.destaque, 0.55), 1.0);
                        let ini: String = if !it.glifo.is_empty() { it.glifo.into() } else { it.texto.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default() };
                        t.texto(&ini, if it.glifo.is_empty() { fonte } else { fonte_ic }, RECT { left: fx, top: fy, right: fx + lado, bottom: fy + lado }, 1, est.texto, 1.0);
                    }
                }
                let tx = fx + lado + px(12.0);
                let meio = (r.top + r.bottom) / 2;
                t.texto(&it.texto, fonte, RECT { left: tx, top: meio - px(19.0), right: r.right - px(8.0), bottom: meio + px(1.0) }, 0, est.texto, 1.0);
                t.texto(&it.detalhe, fonte, RECT { left: tx, top: meio + px(1.0), right: r.right - px(8.0), bottom: meio + px(18.0) }, 0,
                        crate::misturar(est.texto, fundo, 0.4), 1.0);
                continue;
            }
            let h = m.hover_anim[j];
            if h > 0.01 && it.ativo {
                t.caixa(r.left as f32, r.top as f32 + 1.0, r.right as f32, r.bottom as f32 - 1.0, px(4.0) as f32,
                        crate::misturar(fundo, 0xffffff, 0.09), h);
                // barrinha da cor de destaque à esquerda (igual ao Windows 11)
                let bh = (r.bottom - r.top) as f32 * 0.45 * h;
                let cy = (r.top + r.bottom) as f32 / 2.0;
                t.caixa(r.left as f32 + 1.0, cy - bh / 2.0, r.left as f32 + 1.0 + px(3.0) as f32, cy + bh / 2.0, px(2.0) as f32, est.destaque, h);
            }
            let cor = if !it.ativo { crate::misturar(est.texto, fundo, 0.55) } else if it.perigo { 0x6b6bff } else { est.texto };
            let ic = RECT { left: r.left + px(8.0), top: r.top, right: r.left + px(34.0), bottom: r.bottom };
            match it.marcado {
                Some(true) => { t.texto("\u{E73E}", fonte_ic, ic, 1, est.destaque, 1.0); }
                Some(false) => {}
                None => { if !it.glifo.is_empty() { t.texto(it.glifo, fonte_ic, ic, 1, cor, 1.0); } }
            }
            let rt = RECT { left: r.left + px(40.0), top: r.top, right: r.right - px(28.0), bottom: r.bottom };
            t.texto(&it.texto, fonte, rt, 0, cor, 1.0);
            if !it.sub.is_empty() {
                let rs = RECT { left: r.right - px(28.0), top: r.top, right: r.right - px(6.0), bottom: r.bottom };
                t.texto("\u{E76C}", fonte_peq, rs, 1, crate::misturar(cor, fundo, 0.3), 1.0);
            }
        }
        (t, m.pos.0, m.pos.1 + desce_janela, (suave * 255.0) as u8)
    });
    let (t, x, y, a) = pronto;
    t.mostrar(hwnd, x, y, a);
    // tema com vidro: desfoque atrás do fundo do menu (fora da lista emprestada, igual ao mostrar)
    let (larg, alt) = (t.w, t.h);
    PILHA.with(|p| {
        if let Some(m) = p.borrow_mut().get_mut(i) {
            m.vidro.painel(hwnd, x + SOMBRA, y + SOMBRA, larg - 2 * SOMBRA, alt - 2 * SOMBRA, px(8.0));
        }
    });
}

fn item_em(hwnd: HWND, x: i32, y: i32) -> Option<usize> {
    let i = indice(hwnd)?;
    PILHA.with(|p| {
        let p = p.borrow();
        p[i].areas.iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .filter(|&j| !p[i].itens[j].e_sep() && !p[i].itens[j].e_cab())
    })
}

fn abrir_sub(hwnd: HWND, j: usize) {
    let Some(i) = indice(hwnd) else { return };
    let dados = PILHA.with(|p| {
        let p = p.borrow();
        let m = &p[i];
        if m.filho == Some(j) || m.itens[j].sub.is_empty() || !m.itens[j].ativo {
            return None;
        }
        let r = m.areas[j];
        Some((m.itens[j].sub.clone(), RECT { left: m.pos.0 + r.left, top: m.pos.1 + r.top, right: m.pos.0 + r.right, bottom: m.pos.1 + r.bottom }, m.nivel))
    });
    if let Some((sub, r, nivel)) = dados {
        fechar_acima(nivel);
        PILHA.with(|p| {
            if let Some(m) = p.borrow_mut().get_mut(nivel) {
                m.filho = Some(j);
            }
        });
        abrir_nivel(sub, r.right, r.top, nivel + 1, Some(r));
    }
}

/// Se algo der errado aqui dentro, o erro é anotado e a barra continua viva (não fecha sozinha).
unsafe extern "system" fn proc_menu(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| proc_menu_dentro(hwnd, msg, wp, lp))) {
        Ok(r) => r,
        Err(_) => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn proc_menu_dentro(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == tela::WM_QUADRO {
        tela::quadro_recebido(hwnd);
        return proc_menu_dentro(hwnd, WM_TIMER, 1, 0);
    }
    let xy = || ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match msg {
        WM_TIMER if wp == 3 => {
            atualizar_vivo();
            0
        }
        WM_TIMER if wp == 2 => {
            let apertado = (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000 != 0)
                || (GetAsyncKeyState(VK_RBUTTON as i32) as u16 & 0x8000 != 0)
                || (GetAsyncKeyState(VK_MBUTTON as i32) as u16 & 0x8000 != 0);
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            if apertado {
                clique_fora(p.x, p.y);
            } else {
                fechar_sub_fora(p.x, p.y);
            }
            0
        }
        WM_TIMER => {
            // anima abrir e o hover (para quando tudo chegou)
            let continuar = indice(hwnd).map(|i| PILHA.with(|p| {
                let mut p = p.borrow_mut();
                let m = &mut p[i];
                let dt = m.ultimo_quadro.elapsed().as_secs_f32().clamp(0.001, 0.05);
                m.ultimo_quadro = Instant::now();
                let kk = 1.0 - (1.0f32 - 0.35).powf(dt / 0.0156);
                let mut falta = false;
                for (j, h) in m.hover_anim.iter_mut().enumerate() {
                    let alvo = if m.hover == Some(j) || m.filho == Some(j) { 1.0 } else { 0.0 };
                    if (alvo - *h).abs() > 0.02 {
                        *h += (alvo - *h) * kk;
                        falta = true;
                    } else {
                        *h = alvo;
                    }
                }
                falta
            })).unwrap_or(false);
            let abrindo = indice(hwnd).map(|i| PILHA.with(|p| p.borrow()[i].abriu.elapsed().as_secs_f32() < 0.16)).unwrap_or(false);
            if continuar {
                desenhar(hwnd);
            } else if abrindo {
                // abrindo: só move/clareia a janela, sem redesenhar
                if let Some(i) = indice(hwnd) {
                    let (x, y, a) = PILHA.with(|p| {
                        let p = p.borrow();
                        let m = &p[i];
                        let k = (m.abriu.elapsed().as_secs_f32() / 0.14).min(1.0);
                        let suave = 1.0 - (1.0 - k).powi(3);
                        (m.pos.0, m.pos.1 + ((1.0 - suave) * px(8.0) as f32) as i32, (suave * 255.0) as u8)
                    });
                    Tela::mover(hwnd, x, y, a);
                }
            }
            if !continuar && !abrindo {
                tela::quadros_desligar(hwnd);
                desenhar(hwnd); // quadro final certinho
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy();
            let novo = item_em(hwnd, x, y);
            let mudou = indice(hwnd).map(|i| PILHA.with(|p| {
                let mut p = p.borrow_mut();
                let m = &mut p[i];
                let mm = m.hover != novo;
                m.hover = novo;
                mm
            })).unwrap_or(false);
            if mudou {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
                tela::quadros_ligar(hwnd);
                if let Some(j) = novo {
                    abrir_sub(hwnd, j);
                }
            }
            0
        }
        0x02A3 => {
            if let Some(i) = indice(hwnd) {
                PILHA.with(|p| p.borrow_mut()[i].hover = None);
            }
            tela::quadros_ligar(hwnd);
            0
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = xy();
            if let Some(j) = item_em(hwnd, x, y) {
                let (id, ativo, tem_sub) = indice(hwnd).map(|i| PILHA.with(|p| {
                    let p = p.borrow();
                    let it = &p[i].itens[j];
                    (it.id, it.ativo, !it.sub.is_empty())
                })).unwrap_or((0, false, false));
                if tem_sub {
                    abrir_sub(hwnd, j);
                } else if ativo && id != 0 {
                    terminar(Some(id));
                }
            }
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_KEYDOWN => {
            if wp as u16 == VK_ESCAPE {
                terminar(None);
            }
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xffff) == 0 {
                // perdeu o foco: só fecha se não foi para um submenu nosso
                let outro = lp as HWND;
                if indice(outro).is_none() {
                    terminar(None);
                }
            }
            0
        }
        WM_ACTIVATEAPP => {
            if wp == 0 {
                terminar(None);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Submenu só fica aberto com o mouse em cima dele ou do item que o abriu.
/// Saiu dos dois (com uma folguinha para a diagonal), fecha só o submenu; o menu principal fica.
fn fechar_sub_fora(x: i32, y: i32) {
    thread_local! { static FORA_DESDE: RefCell<Option<Instant>> = const { RefCell::new(None) }; }
    let dentro = |pos: (i32, i32), r: RECT| x >= pos.0 + r.left && x < pos.0 + r.right && y >= pos.1 + r.top && y < pos.1 + r.bottom;
    // nível mais fundo cujo submenu tem o mouse em cima (dele ou do item pai)
    let fechar = PILHA.with(|p| {
        let p = p.borrow();
        if p.len() < 2 {
            return None;
        }
        let mut manter = 0;
        for k in 1..p.len() {
            let m = &p[k];
            let corpo = RECT { left: SOMBRA, top: SOMBRA, right: m.tam.0 - SOMBRA, bottom: m.tam.1 - SOMBRA };
            let pai = &p[k - 1];
            let no_item = pai.filho.map(|j| dentro(pai.pos, pai.areas[j])).unwrap_or(false);
            if dentro(m.pos, corpo) || no_item {
                manter = k;
            }
        }
        // mouse no corpo de um menu mais raso (fora do item): fecha o que está acima dele
        (manter + 1 < p.len()).then_some(manter)
    });
    FORA_DESDE.with(|f| {
        let mut f = f.borrow_mut();
        match fechar {
            None => *f = None,
            Some(nivel) => {
                let t = *f.get_or_insert_with(Instant::now);
                if t.elapsed().as_millis() >= 250 {
                    *f = None;
                    fechar_acima(nivel);
                    PILHA.with(|p| if let Some(m) = p.borrow().get(nivel) { tela::quadros_ligar(m.hwnd) });
                }
            }
        }
    });
}

/// Clique fora do menu fecha (o menu não pega o mouse do resto da tela).
pub fn clique_fora(x: i32, y: i32) {
    // só o corpo do menu conta (a sombra em volta é transparente: o clique ali vai para o botão embaixo)
    let dentro = PILHA.with(|p| p.borrow().iter().any(|m| x >= m.pos.0 + SOMBRA && x < m.pos.0 + m.tam.0 - SOMBRA
                                                         && y >= m.pos.1 + SOMBRA && y < m.pos.1 + m.tam.1 - SOMBRA));
    if !dentro {
        FECHOU_FORA.with(|f| *f.borrow_mut() = Some((Instant::now(), x, y)));
        terminar(None);
    }
}

thread_local! {
    // último clique fora que fechou o menu: se esse clique foi no botão que abre o menu, ele não reabre
    static FECHOU_FORA: RefCell<Option<(Instant, i32, i32)>> = const { RefCell::new(None) };
}

/// O menu acabou de ser fechado por um clique neste mesmo lugar (= clicar de novo no botão fecha).
fn acabou_de_fechar_aqui() -> bool {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    FECHOU_FORA.with(|f| f.borrow_mut().take())
        .is_some_and(|(t, x, y)| t.elapsed().as_millis() < 600 && (p.x - x).abs() < 12 && (p.y - y).abs() < 12)
}
