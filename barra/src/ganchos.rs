//! Ganchos do Windows: teclado (tecla Win) e eventos de janelas.
use super::*;

pub(crate) static TECLA_WIN_ATIVA: AtomicBool = AtomicBool::new(false);
pub(crate) static WIN_SOZINHA: AtomicBool = AtomicBool::new(false);
pub(crate) static WIN_APERTADA: AtomicBool = AtomicBool::new(false);
pub(crate) static BARRA_HWND: AtomicIsize = AtomicIsize::new(0);
pub(crate) static GANCHO: AtomicIsize = AtomicIsize::new(0);
pub(crate) static ALT_TAB: AtomicBool = AtomicBool::new(false);
pub(crate) static WIN_TAB: AtomicBool = AtomicBool::new(false);
static TAB_PRESO: AtomicBool = AtomicBool::new(false);
pub(crate) static PAI: AtomicIsize = AtomicIsize::new(0);

/// O Orion (que abriu a barra) ainda está aberto?
pub(crate) fn orion_vivo() -> bool {
    let pid = PAI.load(Ordering::Relaxed) as u32;
    if pid == 0 {
        return true;
    }
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h == 0 {
            return false;
        }
        let vivo = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
        CloseHandle(h);
        vivo
    }
}

pub(crate) unsafe extern "system" fn gancho_teclado(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(|| gancho_dentro(code, wp, lp)) {
        Ok(r) => r,
        Err(_) => CallNextHookEx(0, code, wp, lp),
    }
}

/// O que fazer com uma tecla no Alt+Tab e no Win+Tab.
#[derive(Debug, PartialEq, Clone, Copy)]
enum Troca {
    Nada,                    // não é com a gente
    Engole,                  // o programa em foco não recebe
    Manda(usize, isize),     // avisa a barra e engole
    MandaEPassa(usize),      // avisa a barra e deixa a tecla seguir
}

struct Teclas {
    vk: u16,
    desce: bool,
    alt: bool,
    ctrl: bool,
    shift: bool,
    win: bool,
    trocando: bool,
}

fn decidir(t: &Teclas, alt_tab: bool, win_tab: bool) -> Troca {
    if t.trocando {
        return match t.vk {
            VK_MENU | VK_LMENU | VK_RMENU if !t.desce => Troca::MandaEPassa(2),
            VK_TAB if t.desce => Troca::Manda(1, t.shift as isize),
            VK_ESCAPE if t.desce => Troca::Manda(3, 0),
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_DELETE | VK_RETURN if t.desce => Troca::Manda(4, t.vk as isize),
            VK_TAB | VK_ESCAPE | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_DELETE | VK_RETURN => Troca::Engole,
            _ => Troca::Nada,
        };
    }
    match t.vk {
        VK_TAB if t.desce && t.win && !t.alt && !t.ctrl && win_tab => Troca::Manda(5, 0),
        VK_TAB if t.desce && t.alt && !t.win && !t.ctrl && alt_tab => Troca::Manda(1, t.shift as isize), // (Ctrl+Alt+Tab continua do Windows)
        _ => Troca::Nada,
    }
}

pub(crate) unsafe fn gancho_dentro(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(0, code, wp, lp);
    }
    let k = &*(lp as *const KBDLLHOOKSTRUCT);
    if k.flags & LLKHF_INJECTED != 0 {
        return CallNextHookEx(0, code, wp, lp);
    }
    let vk = k.vkCode as u16;
    let msg = wp as u32;
    let desce = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let apertada = |v: u16| GetAsyncKeyState(v as i32) < 0;
    let barra = BARRA_HWND.load(Ordering::Relaxed);
    let trocando = alternador::TROCANDO.load(Ordering::Relaxed);
    if trocando || vk == VK_TAB {
        let t = Teclas { vk, desce, alt: k.flags & LLKHF_ALTDOWN != 0, ctrl: apertada(VK_CONTROL), shift: apertada(VK_SHIFT),
                         win: apertada(VK_LWIN) || apertada(VK_RWIN), trocando };
        // barra travada: o Alt+Tab do Windows continua funcionando
        let quer = if !trocando && IsHungAppWindow(barra) != 0 { Troca::Nada } else { decidir(&t, ALT_TAB.load(Ordering::Relaxed), WIN_TAB.load(Ordering::Relaxed)) };
        match quer {
            Troca::Nada => {}
            Troca::Engole => return 1,
            Troca::Manda(q, l) => {
                if q == 5 && TAB_PRESO.swap(true, Ordering::Relaxed) {
                    return 1; // segurou o Tab: não fica abrindo e fechando
                }
                if !trocando {
                    // tecla-fantasma: sem ela, soltar o Alt abre o menu do programa e soltar o Win abre o Iniciar
                    WIN_SOZINHA.store(false, Ordering::Relaxed);
                    let seq = [tecla(0xE8, false), tecla(0xE8, true)];
                    SendInput(2, seq.as_ptr(), std::mem::size_of::<INPUT>() as i32);
                }
                match q {
                    1 => alternador::TROCANDO.store(true, Ordering::Relaxed),
                    3 => alternador::TROCANDO.store(false, Ordering::Relaxed),
                    _ => {}
                }
                PostMessageW(barra, alternador::WM_ALTERNAR, q, l);
                return 1;
            }
            Troca::MandaEPassa(q) => {
                alternador::TROCANDO.store(false, Ordering::Relaxed);
                PostMessageW(barra, alternador::WM_ALTERNAR, q, 0);
            }
        }
        if vk == VK_TAB && !desce {
            TAB_PRESO.store(false, Ordering::Relaxed);
        }
    }
    if TECLA_WIN_ATIVA.load(Ordering::Relaxed) {
        if vk == VK_LWIN || vk == VK_RWIN {
            if desce {
                // (depois do Win+L o "soltar" não chega aqui: quem sabe se já estava apertada é o Windows)
                if !WIN_APERTADA.swap(true, Ordering::Relaxed) || !apertada(vk) {
                    WIN_SOZINHA.store(true, Ordering::Relaxed);
                }
            } else {
                WIN_APERTADA.store(false, Ordering::Relaxed);
                if WIN_SOZINHA.swap(false, Ordering::Relaxed) {
                    // segura o "soltar" do Win e manda: tecla-fantasma + soltar Win.
                    // Assim o Windows acha que foi um atalho e não abre o Iniciar dele.
                    let seq = [tecla(0xE8, false), tecla(0xE8, true), tecla(vk, true)];
                    SendInput(3, seq.as_ptr(), std::mem::size_of::<INPUT>() as i32);
                    PostMessageW(barra, WM_ABRIR_MENU, 0, 0);
                    return 1;
                }
            }
        } else if desce && WIN_APERTADA.load(Ordering::Relaxed) {
            WIN_SOZINHA.store(false, Ordering::Relaxed); // Win+tecla é atalho do Windows: deixa passar
        }
    }
    CallNextHookEx(0, code, wp, lp)
}

impl App {
    /// Tecla Windows, Alt+Tab e Win+Tab: só a barra do monitor principal cuida (no estilo Dock, o dock).
    pub(crate) fn ligar_gancho(&self) {
        let c = &self.cfg;
        atualizar_gancho(c.menu_ativo && c.menu_tecla_windows, c.alt_tab && !topo(), c.win_tab && !topo());
    }
}

/// Liga o gancho do teclado só quando a opção está ativa (sem custo nenhum quando desligada).
/// Ele roda numa thread só dele: o teclado do PC nunca espera a barra desenhar.
pub(crate) fn atualizar_gancho(win: bool, alt_tab: bool, win_tab: bool) {
    let ativo = win || alt_tab || win_tab;
    unsafe {
        let t = GANCHO.load(Ordering::SeqCst);
        if ativo && t == 0 {
            GANCHO.store(-1, Ordering::SeqCst);
            std::thread::spawn(|| {
                GANCHO.store(GetCurrentThreadId() as isize, Ordering::SeqCst);
                let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho_teclado), GetModuleHandleW(std::ptr::null()), 0);
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                    DispatchMessageW(&msg);
                }
                if h != 0 {
                    UnhookWindowsHookEx(h);
                }
                GANCHO.store(0, Ordering::SeqCst);
            });
        } else if !ativo && t > 0 {
            PostThreadMessageW(t as u32, WM_QUIT, 0, 0);
        }
        TECLA_WIN_ATIVA.store(win, Ordering::SeqCst);
        ALT_TAB.store(alt_tab, Ordering::SeqCst);
        WIN_TAB.store(win_tab, Ordering::SeqCst);
    }
}

pub(crate) unsafe extern "system" fn evento_janelas(h: HWINEVENTHOOK, evento: u32, hwnd: HWND, id_obj: i32, id_filho: i32, t: u32, tempo: u32) {
    let _ = std::panic::catch_unwind(|| evento_dentro(h, evento, hwnd, id_obj, id_filho, t, tempo));
}

pub(crate) unsafe fn evento_dentro(_h: HWINEVENTHOOK, evento: u32, hwnd: HWND, id_obj: i32, _id_filho: i32, _t: u32, _tempo: u32) {
    if id_obj != OBJID_WINDOW || hwnd == 0 {
        return;
    }
    let barra = BARRA_HWND.load(Ordering::Relaxed);
    if barra == 0 || hwnd == barra {
        return;
    }
    // janelas de dentro de outras (botões, abas...) disparam muitos avisos: só as de cima importam
    if GetAncestor(hwnd, GA_ROOT) != hwnd {
        return;
    }
    // título mudou numa janela que nem está na barra (acontece o tempo todo): ignora
    if evento == EVENT_OBJECT_NAMECHANGE {
        let conhecida = com_app(|a| a.janelas.iter().any(|j| j.hwnd == hwnd)).unwrap_or(true);
        if !conhecida && !aparece_na_barra(hwnd, barra) {
            return; // (se ganhou título agora e passou a contar, segue)
        }
    }
    if evento == EVENT_OBJECT_LOCATIONCHANGE {
        // só interessa se a janela em foco mudou de tamanho (pode ter entrado em tela cheia)
        if hwnd == GetForegroundWindow() {
            SetTimer(barra, T_TELA, 120, None);
        }
        return;
    }
    // junta vários eventos seguidos num só redesenho (timer curto)
    SetTimer(barra, T_JANELAS, 60, None);
    SetTimer(barra, T_TELA, 120, None);
}

/// O Explorer caiu (wParam 0) ou voltou (1).
pub(crate) const WM_EXPLORER: u32 = WM_APP + 9;
pub(crate) static SEM_EXPLORER: AtomicBool = AtomicBool::new(false);

/// Espera o Explorer cair, sem gastar nada. Enquanto ele abre de novo, a bandeja falsa da barra sai da frente:
/// com ela lá o Explorer pode voltar pela metade (sem o controle de mídia, o Win+Tab dele...).
pub(crate) fn vigiar_explorer(barra: HWND) {
    std::thread::spawn(move || unsafe {
        let ms = |n| std::thread::sleep(std::time::Duration::from_millis(n));
        loop {
            let mut pid = 0;
            GetWindowThreadProcessId(GetShellWindow(), &mut pid);
            let p = if pid == 0 { 0 } else { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
            if p == 0 {
                ms(3000);
                continue;
            }
            WaitForSingleObject(p, INFINITE);
            CloseHandle(p);
            SEM_EXPLORER.store(true, Ordering::SeqCst);
            PostMessageW(barra, WM_EXPLORER, 0, 0);
            while GetShellWindow() == 0 || barras_windows().is_empty() {
                ms(500);
            }
            ms(5000); // o resto dele termina de abrir
            SEM_EXPLORER.store(false, Ordering::SeqCst);
            PostMessageW(barra, WM_EXPLORER, 1, 0);
        }
    });
}

impl App {
    /// Tudo o que o Explorer sabia da barra se perdeu quando ele caiu: conta de novo.
    pub(crate) fn explorer_voltou(&mut self) {
        self.appbar = false;
        self.ultimo_appbar = None;
        if self.cfg.substituir_barra_windows && !extra() {
            self.escondeu_windows = false;
            self.esconder_windows();
        }
        self.posicionar();
        self.montar();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn t(vk: u16, desce: bool, mods: &str, trocando: bool) -> Teclas {
        Teclas { vk, desce, alt: mods.contains('a'), ctrl: mods.contains('c'), shift: mods.contains('s'), win: mods.contains('w'), trocando }
    }

    #[test]
    fn alt_tab_e_win_tab() {
        let d = |x: Teclas| decidir(&x, true, true);
        assert_eq!(d(t(VK_TAB, true, "a", false)), Troca::Manda(1, 0));
        assert_eq!(d(t(VK_TAB, true, "as", false)), Troca::Manda(1, 1));
        assert_eq!(d(t(VK_TAB, true, "w", false)), Troca::Manda(5, 0));
        assert_eq!(d(t(VK_TAB, true, "", false)), Troca::Nada); // Tab normal
        assert_eq!(d(t(VK_TAB, true, "ac", false)), Troca::Nada);
        assert_eq!(d(t(VK_ESCAPE, true, "a", false)), Troca::Nada); // Alt+Esc é do Windows
        assert_eq!(decidir(&t(VK_TAB, true, "a", false), false, true), Troca::Nada); // desligado nas Configurações
        assert_eq!(decidir(&t(VK_TAB, true, "w", false), true, false), Troca::Nada);
        // com o painel aberto
        assert_eq!(d(t(VK_TAB, false, "a", true)), Troca::Engole);
        assert_eq!(d(t(VK_LMENU, false, "", true)), Troca::MandaEPassa(2));
        assert_eq!(d(t(VK_ESCAPE, true, "a", true)), Troca::Manda(3, 0));
        assert_eq!(d(t(b'A' as u16, true, "a", true)), Troca::Nada);
    }
}
