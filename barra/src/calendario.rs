//! Calendário que abre ao clicar no relógio (igual ao do Windows 11), feito aqui mesmo:
//! hora grande, mês com setas, "Hoje", e os compromissos da agenda e os lembretes do Orion
//! (dados/agenda.json e dados/lembretes.json) marcados nos dias.

use crate::tela::Tela;
use crate::{abrir, apertar, misturar, w};
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const SOMBRA: i32 = 16;
const T_ANIM: usize = 1;
const T_RELOGIO: usize = 2;
const MESES: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro",
                           "outubro", "novembro", "dezembro"];
const SEMANA: [&str; 7] = ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"];
const SEMANA_CURTA: [&str; 7] = ["D", "S", "T", "Q", "Q", "S", "S"];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Item {
    Anterior,
    Proximo,
    Hoje,
    Dia(i32),
    Notificacoes,
    Ajustar,
}

pub struct Cores {
    pub fundo: u32,
    pub destaque: u32,
    pub texto: u32,
}

/// Um compromisso ou lembrete de um dia.
#[derive(Clone)]
struct Evento {
    ano: i32,
    mes: i32,
    dia: i32,
    hora: String,
    texto: String,
}

struct Cal {
    hwnd: HWND,
    esc: f32,
    cores: Cores,
    ano: i32,       // mês que está aparecendo
    mes: i32,       // 1..=12
    sel: (i32, i32, i32), // dia escolhido
    eventos: Vec<Evento>,
    hover: Option<Item>,
    areas: Vec<(Item, RECT)>,
    fonte: HFONT,
    fonte_peq: HFONT,
    fonte_hora: HFONT,
    fonte_titulo: HFONT,
    icones: HFONT,
    abriu: Instant,
    pos: (i32, i32),
    tam: (i32, i32),
    em_cima: bool,
    base: Vec<u32>,
    tela: Option<Tela>,
    vidro: crate::desenho::Vidro,
    animando: bool,
}

thread_local! {
    static CAL: RefCell<Option<Cal>> = const { RefCell::new(None) };
    static FECHOU: RefCell<Option<Instant>> = const { RefCell::new(None) };
}

fn com<R>(f: impl FnOnce(&mut Cal) -> R) -> Option<R> {
    CAL.with(|p| p.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

pub fn aberto() -> bool {
    CAL.with(|p| p.try_borrow().map(|g| g.is_some()).unwrap_or(true))
}

fn hoje() -> (i32, i32, i32) {
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    (st.wYear as i32, st.wMonth as i32, st.wDay as i32)
}

/// 0 = domingo (algoritmo de Sakamoto).
pub fn dia_da_semana(ano: i32, mes: i32, dia: i32) -> i32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let a = if mes < 3 { ano - 1 } else { ano };
    (a + a / 4 - a / 100 + a / 400 + T[(mes - 1) as usize] + dia).rem_euclid(7)
}

pub fn dias_no_mes(ano: i32, mes: i32) -> i32 {
    match mes {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (ano % 4 == 0 && ano % 100 != 0) || ano % 400 == 0 => 29,
        _ => 28,
    }
}

/// "2026-12-08" ou "2026-12-08T14:30:00" -> (ano, mês, dia, "14:30")
fn ler_data(s: &str) -> Option<(i32, i32, i32, String)> {
    let (d, h) = s.split_once('T').unwrap_or((s, ""));
    let mut p = d.split('-').map(|x| x.trim().parse::<i32>());
    let (a, m, dd) = (p.next()?.ok()?, p.next()?.ok()?, p.next()?.ok()?);
    Some((a, m, dd, h.chars().take(5).collect()))
}

/// Junta a agenda e os lembretes do Orion (os dois ficam na pasta dados, ao lado do barra.json).
fn ler_eventos(dados: &std::path::Path) -> Vec<Evento> {
    let ler = |n: &str| -> Vec<serde_json::Value> {
        std::fs::read_to_string(dados.join(n)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    };
    let mut v = vec![];
    for x in ler("agenda.json") {
        let dia = x.get("dia").and_then(|d| d.as_str()).unwrap_or("");
        if let Some((ano, mes, d, _)) = ler_data(dia) {
            v.push(Evento { ano, mes, dia: d, hora: x.get("hora").and_then(|h| h.as_str()).unwrap_or("").to_string(),
                            texto: x.get("titulo").and_then(|t| t.as_str()).unwrap_or("Compromisso").to_string() });
        }
    }
    for x in ler("lembretes.json") {
        let q = x.get("quando").and_then(|d| d.as_str()).unwrap_or("");
        if let Some((ano, mes, d, hora)) = ler_data(q) {
            v.push(Evento { ano, mes, dia: d, hora,
                            texto: format!("Lembrete: {}", x.get("texto").and_then(|t| t.as_str()).unwrap_or("")) });
        }
    }
    v.sort_by(|a, b| (a.ano, a.mes, a.dia, &a.hora).cmp(&(b.ano, b.mes, b.dia, &b.hora)));
    v
}

fn suave(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

/// Abre o calendário encostado na barra, do lado do relógio (ou fecha, se já estiver aberto).
pub fn alternar(barra: &RECT, direita: i32, esc: f32, cores: Cores, face_icones: &str, dados: PathBuf) {
    if aberto() {
        if let Some(h) = com(|p| p.hwnd) {
            unsafe { DestroyWindow(h) };
        }
        return;
    }
    // o clique que fechou (perdeu o foco) chega antes deste: não reabre na hora
    if FECHOU.with(|f| f.borrow().map(|t| t.elapsed().as_millis() < 250).unwrap_or(false)) {
        return;
    }
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let classe = w("OrionCalendario");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(proc_cal),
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
        let larg = (336.0 * esc) as i32 + 2 * SOMBRA;
        let alt = (540.0 * esc) as i32 + 2 * SOMBRA;
        let margem = (10.0 * esc) as i32;
        let x = (direita - larg + SOMBRA).max(barra.left - SOMBRA + margem);
        let em_cima = barra.top <= 0 && barra.bottom < 200;
        let y = if em_cima { barra.bottom + margem - SOMBRA } else { barra.top - alt - margem + SOMBRA };
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED, classe.as_ptr(), w("Calendário").as_ptr(),
                                   WS_POPUP, x, y, larg, alt, 0, 0, inst, std::ptr::null());
        if hwnd == 0 {
            return;
        }
        let face = w(face_icones);
        let ui = w(&crate::desenho::fonte_ui());
        let semi = w(&crate::desenho::fonte_ui());
        let leve = w(&crate::desenho::fonte_ui());
        let q = ANTIALIASED_QUALITY as u32;
        let px = |v: f32| (v * esc) as i32;
        let (a, m, d) = hoje();
        let c = Cal {
            hwnd,
            esc,
            cores,
            ano: a,
            mes: m,
            sel: (a, m, d),
            eventos: ler_eventos(&dados),
            hover: None,
            areas: vec![],
            fonte: CreateFontW(-px(12.5), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, ui.as_ptr()),
            fonte_peq: CreateFontW(-px(11.0), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, ui.as_ptr()),
            fonte_hora: CreateFontW(-px(38.0), 0, 0, 0, 300, 0, 0, 0, 1, 0, 0, q, 0, leve.as_ptr()),
            fonte_titulo: CreateFontW(-px(13.5), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, q, 0, semi.as_ptr()),
            icones: CreateFontW(-px(12.0), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, q, 0, face.as_ptr()),
            abriu: Instant::now(),
            pos: (x, y),
            tam: (larg, alt),
            em_cima,
            base: vec![],
            tela: None,
            vidro: Default::default(),
            animando: false,
        };
        CAL.with(|p| *p.borrow_mut() = Some(c));
        com(|p| p.desenhar());
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        animar(hwnd);
        SetTimer(hwnd, T_RELOGIO, 1000, None);
    }
}

impl Cal {
    fn px(&self, v: f32) -> i32 {
        (v * self.esc).round() as i32
    }

    fn janela_animada(&self) -> (i32, u8) {
        let k = suave(self.abriu.elapsed().as_secs_f32() / 0.18);
        (((1.0 - k) * self.px(14.0) as f32) as i32 * if self.em_cima { -1 } else { 1 }, (k * 255.0) as u8)
    }

    fn mudar_mes(&mut self, delta: i32) {
        let total = self.ano * 12 + (self.mes - 1) + delta;
        self.ano = total.div_euclid(12);
        self.mes = total.rem_euclid(12) + 1;
    }

    fn tem_evento(&self, a: i32, m: i32, d: i32) -> bool {
        self.eventos.iter().any(|e| e.ano == a && e.mes == m && e.dia == d)
    }

    fn desenhar(&mut self) {
        let (larg, alt) = self.tam;
        let mut t = match self.tela.take() {
            Some(t) if t.w == larg && t.h == alt => t,
            _ => Tela::nova(larg, alt),
        };
        let (desloc, alfa) = self.janela_animada();
        let fundo = misturar(self.cores.fundo, 0x202020, 0.6);
        let raio = self.px(10.0) as f32;
        let (x0, y0, x1, y1) = (SOMBRA as f32, SOMBRA as f32, (larg - SOMBRA) as f32, (alt - SOMBRA) as f32);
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
        let texto = self.cores.texto;
        let apagado = misturar(texto, fundo, 0.45);
        let m = self.px(18.0);
        let (l, r) = (SOMBRA + m, larg - SOMBRA - m);
        let mut y = SOMBRA + self.px(14.0);

        // hora grande + data por extenso
        let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut st) };
        let hora = format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond);
        t.texto(&hora, self.fonte_hora, RECT { left: l, top: y, right: r, bottom: y + self.px(48.0) }, 0, texto, 1.0);
        y += self.px(48.0);
        let (ha, hm, hd) = (st.wYear as i32, st.wMonth as i32, st.wDay as i32);
        let data = format!("{}, {} de {} de {}", SEMANA[dia_da_semana(ha, hm, hd) as usize], hd, MESES[(hm - 1) as usize], ha);
        t.texto(&data, self.fonte, RECT { left: l, top: y, right: r, bottom: y + self.px(20.0) }, 0, self.cores.destaque, 1.0);
        y += self.px(30.0);
        t.caixa(l as f32, y as f32, r as f32, y as f32 + 1.0, 0.0, 0xffffff, 0.08);
        y += self.px(12.0);

        // título do mês + "Hoje" + setas
        let titulo = format!("{} de {}", MESES[(self.mes - 1) as usize], self.ano);
        let mut titulo_cap = titulo.clone();
        if let Some(c) = titulo_cap.get_mut(0..1) {
            c.make_ascii_uppercase();
        }
        t.texto(&titulo_cap, self.fonte_titulo, RECT { left: l, top: y, right: r - self.px(110.0), bottom: y + self.px(28.0) }, 0, texto, 1.0);
        let bt = self.px(28.0);
        let botoes = [(Item::Hoje, "Hoje", self.px(48.0)), (Item::Anterior, "\u{E70E}", bt), (Item::Proximo, "\u{E70D}", bt)];
        let mut bx = r - botoes.iter().map(|b| b.2).sum::<i32>() - self.px(8.0);
        for (it, rot, bw) in botoes {
            let rc = RECT { left: bx, top: y, right: bx + bw, bottom: y + bt };
            if self.hover == Some(it) {
                t.caixa(rc.left as f32, rc.top as f32, rc.right as f32, rc.bottom as f32, self.px(5.0) as f32, 0xffffff, 0.09);
            }
            let fonte = if it == Item::Hoje { self.fonte_peq } else { self.icones };
            t.texto(rot, fonte, rc, 1, texto, 1.0);
            self.areas.push((it, rc));
            bx += bw + self.px(4.0);
        }
        y += bt + self.px(10.0);

        // grade do mês (sempre 6 semanas, para o painel não mudar de tamanho)
        let cel = (r - l) / 7;
        let ch = self.px(36.0);
        for (i, s) in SEMANA_CURTA.iter().enumerate() {
            let x = l + i as i32 * cel;
            t.texto(s, self.fonte_peq, RECT { left: x, top: y, right: x + cel, bottom: y + self.px(22.0) }, 1, apagado, 1.0);
        }
        y += self.px(24.0);
        let primeiro = dia_da_semana(self.ano, self.mes, 1);
        let n = dias_no_mes(self.ano, self.mes);
        let (pa, pm) = if self.mes == 1 { (self.ano - 1, 12) } else { (self.ano, self.mes - 1) };
        let n_ant = dias_no_mes(pa, pm);
        for k in 0..42 {
            let d = k - primeiro + 1;
            let x = l + (k % 7) * cel;
            let yy = y + (k / 7) * ch;
            let rc = RECT { left: x, top: yy, right: x + cel, bottom: yy + ch };
            let (dia_txt, deste_mes) = if d < 1 { (n_ant + d, false) } else if d > n { (d - n, false) } else { (d, true) };
            let raio_c = (cel.min(ch) as f32) / 2.0 - self.px(3.0) as f32;
            let (cx, cy) = ((rc.left + rc.right) as f32 / 2.0, (rc.top + rc.bottom) as f32 / 2.0);
            let e_hoje = deste_mes && (self.ano, self.mes, d) == (ha, hm, hd);
            let escolhido = deste_mes && (self.ano, self.mes, d) == self.sel;
            if e_hoje {
                t.caixa(cx - raio_c, cy - raio_c, cx + raio_c, cy + raio_c, raio_c, self.cores.destaque, 1.0);
            } else if escolhido {
                t.contorno(cx - raio_c, cy - raio_c, cx + raio_c, cy + raio_c, raio_c, self.cores.destaque, 1.0);
            } else if deste_mes && self.hover == Some(Item::Dia(d)) {
                t.caixa(cx - raio_c, cy - raio_c, cx + raio_c, cy + raio_c, raio_c, 0xffffff, 0.09);
            }
            let cor = if e_hoje { 0x000000 } else if deste_mes { texto } else { misturar(texto, fundo, 0.65) };
            t.texto(&dia_txt.to_string(), self.fonte, rc, 1, cor, 1.0);
            if deste_mes {
                if self.tem_evento(self.ano, self.mes, d) {
                    let py = cy + raio_c - self.px(4.0) as f32;
                    let pr = self.px(2.0) as f32;
                    t.caixa(cx - pr, py - pr, cx + pr, py + pr, pr, if e_hoje { 0x000000 } else { self.cores.destaque }, 1.0);
                }
                self.areas.push((Item::Dia(d), rc));
            }
        }
        y += 6 * ch + self.px(8.0);
        t.caixa(l as f32, y as f32, r as f32, y as f32 + 1.0, 0.0, 0xffffff, 0.08);
        y += self.px(10.0);

        // compromissos do dia escolhido
        let (sa, sm, sd) = self.sel;
        let rot = if (sa, sm, sd) == (ha, hm, hd) { "Hoje".to_string() } else { format!("{} de {}", sd, MESES[(sm - 1) as usize]) };
        t.texto(&rot, self.fonte_titulo, RECT { left: l, top: y, right: r, bottom: y + self.px(22.0) }, 0, texto, 1.0);
        y += self.px(26.0);
        let do_dia: Vec<&Evento> = self.eventos.iter().filter(|e| (e.ano, e.mes, e.dia) == self.sel).collect();
        let rodape = alt - SOMBRA - self.px(48.0);
        if do_dia.is_empty() {
            t.texto("Nada marcado. Diga \"Mintaka, me lembra de...\" para marcar.", self.fonte_peq,
                    RECT { left: l, top: y, right: r, bottom: y + self.px(20.0) }, 0, apagado, 1.0);
        } else {
            let lh = self.px(22.0);
            let cabe = ((rodape - y) / lh).max(1) as usize;
            for (i, e) in do_dia.iter().enumerate().take(cabe) {
                let yy = y + i as i32 * lh;
                if i + 1 == cabe && do_dia.len() > cabe {
                    t.texto(&format!("+ {} outros", do_dia.len() - cabe + 1), self.fonte_peq,
                            RECT { left: l, top: yy, right: r, bottom: yy + lh }, 0, apagado, 1.0);
                    break;
                }
                t.caixa(l as f32, yy as f32 + self.px(5.0) as f32, l as f32 + self.px(3.0) as f32, (yy + lh) as f32 - self.px(5.0) as f32,
                        1.5, self.cores.destaque, 1.0);
                let hora = if e.hora.is_empty() { "Dia todo".to_string() } else { e.hora.clone() };
                t.texto(&hora, self.fonte_peq, RECT { left: l + self.px(10.0), top: yy, right: l + self.px(64.0), bottom: yy + lh }, 0, apagado, 1.0);
                t.texto(&e.texto, self.fonte, RECT { left: l + self.px(66.0), top: yy, right: r, bottom: yy + lh }, 0, texto, 1.0);
            }
        }

        // rodapé: notificações do Windows e ajustar data/hora
        let fy = rodape + self.px(8.0);
        t.caixa(SOMBRA as f32, rodape as f32, (larg - SOMBRA) as f32, rodape as f32 + 1.0, 0.0, 0xffffff, 0.08);
        let meio = (l + r) / 2;
        for (it, ic, rot, x0b, x1b) in [(Item::Notificacoes, "\u{E7E7}", "Notificações", l, meio - self.px(4.0)),
                                         (Item::Ajustar, "\u{E823}", "Data e hora", meio + self.px(4.0), r)] {
            let rc = RECT { left: x0b, top: fy, right: x1b, bottom: fy + self.px(32.0) };
            if self.hover == Some(it) {
                t.caixa(rc.left as f32, rc.top as f32, rc.right as f32, rc.bottom as f32, self.px(5.0) as f32, 0xffffff, 0.09);
            }
            t.texto(ic, self.icones, RECT { left: rc.left + self.px(8.0), top: rc.top, right: rc.left + self.px(28.0), bottom: rc.bottom }, 1, texto, 1.0);
            t.texto(rot, self.fonte_peq, RECT { left: rc.left + self.px(32.0), ..rc }, 0, texto, 1.0);
            self.areas.push((it, rc));
        }
        t.contorno(x0, y0, x1, y1, raio, misturar(fundo, 0xffffff, 0.13), 1.0);
        self.vidro.painel(self.hwnd, self.pos.0 + SOMBRA, self.pos.1 + desloc + SOMBRA, self.tam.0 - 2 * SOMBRA,
                          self.tam.1 - 2 * SOMBRA, raio as i32);
        t.mostrar(self.hwnd, self.pos.0, self.pos.1 + desloc, alfa);
        self.tela = Some(t);
    }

    fn item_em(&self, x: i32, y: i32) -> Option<Item> {
        self.areas.iter().find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(i, _)| *i)
    }
}

fn animar(hwnd: HWND) {
    let novo = com(|p| {
        let n = !p.animando;
        p.animando = true;
        n
    }).unwrap_or(false);
    if novo {
        crate::tela::quadros_ligar(hwnd);
    }
}

unsafe extern "system" fn proc_cal(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| proc_dentro(hwnd, msg, wp, lp))) {
        Ok(r) => r,
        Err(_) => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn proc_dentro(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == crate::tela::WM_QUADRO {
        crate::tela::quadro_recebido(hwnd);
        return proc_dentro(hwnd, WM_TIMER, T_ANIM, 0);
    }
    let xy = || ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    match msg {
        WM_TIMER if wp == T_ANIM => {
            // só a entrada (deslizar + aparecer) anima; depois para de pedir quadros
            let seguir = com(|p| {
                let falta = p.abriu.elapsed().as_secs_f32() < 0.2;
                let (d, a) = p.janela_animada();
                Tela::mover(p.hwnd, p.pos.0, p.pos.1 + d, a);
                if !falta {
                    p.animando = false;
                }
                falta
            }).unwrap_or(false);
            if !seguir {
                crate::tela::quadros_desligar(hwnd);
            }
            0
        }
        WM_TIMER if wp == T_RELOGIO => {
            com(|p| p.desenhar());
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy();
            com(|p| {
                let novo = p.item_em(x, y);
                if novo != p.hover {
                    p.hover = novo;
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                    p.desenhar();
                }
            });
            0
        }
        0x02A3 => {
            com(|p| {
                p.hover = None;
                p.desenhar();
            });
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) & 0xffff) as i16 as i32;
            com(|p| {
                p.mudar_mes(if delta > 0 { -1 } else { 1 });
                p.desenhar();
            });
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = xy();
            let item = com(|p| p.item_em(x, y)).flatten();
            match item {
                Some(Item::Anterior) => { com(|p| { p.mudar_mes(-1); p.desenhar(); }); }
                Some(Item::Proximo) => { com(|p| { p.mudar_mes(1); p.desenhar(); }); }
                Some(Item::Hoje) => {
                    com(|p| {
                        let (a, m, d) = hoje();
                        p.ano = a;
                        p.mes = m;
                        p.sel = (a, m, d);
                        p.desenhar();
                    });
                }
                Some(Item::Dia(d)) => { com(|p| { p.sel = (p.ano, p.mes, d); p.desenhar(); }); }
                Some(Item::Notificacoes) => {
                    DestroyWindow(hwnd);
                    apertar(&[VK_LWIN, b'N' as u16]);
                }
                Some(Item::Ajustar) => {
                    DestroyWindow(hwnd);
                    abrir("ms-settings:dateandtime");
                }
                None => {}
            }
            0
        }
        WM_KEYDOWN => {
            match wp as u16 {
                VK_ESCAPE => { DestroyWindow(hwnd); }
                VK_LEFT | VK_PRIOR => { com(|p| { p.mudar_mes(-1); p.desenhar(); }); }
                VK_RIGHT | VK_NEXT => { com(|p| { p.mudar_mes(1); p.desenhar(); }); }
                _ => {}
            }
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xffff) == 0 {
                DestroyWindow(hwnd); // clicou fora: fecha, igual ao Windows
            }
            0
        }
        WM_DESTROY => {
            crate::tela::quadros_desligar(hwnd);
            CAL.with(|c| {
                let Ok(mut g) = c.try_borrow_mut() else { return };
                if let Some(p) = g.take() {
                    for f in [p.fonte, p.fonte_peq, p.fonte_hora, p.fonte_titulo, p.icones] {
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

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn semana_e_meses() {
        assert_eq!(dia_da_semana(2026, 12, 8), 2); // terça
        assert_eq!(dia_da_semana(2024, 2, 29), 4); // quinta
        assert_eq!(dias_no_mes(2024, 2), 29);
        assert_eq!(dias_no_mes(2026, 2), 28);
        assert_eq!(dias_no_mes(2000, 2), 29);
        assert_eq!(dias_no_mes(1900, 2), 28);
    }

    #[test]
    fn le_datas_da_agenda() {
        assert_eq!(ler_data("2026-12-07"), Some((2026, 12, 7, String::new())));
        assert_eq!(ler_data("2026-12-08T14:30:00"), Some((2026, 12, 8, "14:30".into())));
        assert_eq!(ler_data("bobagem"), None);
    }
}
