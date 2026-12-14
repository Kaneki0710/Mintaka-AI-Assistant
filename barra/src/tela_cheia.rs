//! Tela cheia: detectar app em tela cheia no monitor da barra e sumir/voltar.
use super::*;

impl App {
    /// Some quando um app entra em tela cheia e volta quando sai (igual à barra do Windows).
    pub(crate) fn conferir_tela_cheia(&mut self) {
        let cheia = self.cfg.ocultar_tela_cheia && tela_cheia_na_frente(self.hwnd);
        // compara com o estado DE VERDADE da janela (reposicionar ou abrir a barra pode ter mostrado ela de novo)
        let visivel = unsafe { IsWindowVisible(self.hwnd) != 0 };
        if cheia != self.escondida_tela_cheia || cheia == visivel {
            self.escondida_tela_cheia = cheia;
            if cheia {
                notif_painel::esconder_avisos();
            }
            unsafe {
                if cheia {
                    ShowWindow(self.hwnd, SW_HIDE);
                    self.vidro_dock(None);
                } else {
                    ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    self.renderizar();
                }
            }
        }
    }
}

/// Última janela anotada como tela cheia (para não escrever a mesma linha no log a cada segundo).
pub(crate) static ULTIMA_CHEIA: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub(crate) fn anotar_cheia(fg: HWND, linha: &str) {
    if ULTIMA_CHEIA.swap(fg, Ordering::Relaxed) != fg {
        anotar(linha);
    }
}

pub(crate) fn anotar(linha: &str) {
    let arq = std::env::current_exe().unwrap_or_default().with_file_name("barra_info.log");
    if std::fs::metadata(&arq).map(|m| m.len() < 30_000).unwrap_or(true) {
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(arq)
            .and_then(|mut f| std::io::Write::write_all(&mut f, linha.as_bytes()));
    }
}

/// Tem um app em tela cheia (jogo, vídeo, apresentação) no monitor da barra?
pub(crate) fn tela_cheia_na_frente(barra: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg == 0 || fg == barra {
            return false;
        }
        let classe = classe_janela(fg);
        if matches!(classe.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "OrionMenu" | "OrionPainel" | "OrionBandeja") {
            return false;
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(fg, &mut r);
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let m = mi.rcMonitor;
        let da_barra = MonitorFromWindow(barra, MONITOR_DEFAULTTONEAREST) == mon;
        if !da_barra || IsWindowVisible(fg) == 0 {
            return false;
        }
        // (não dá para descartar janela "maximizada": o vídeo em tela cheia do Chrome/Edge continua marcado
        // como maximizado. Uma maximizada normal tem barra de título e não cobre o espaço da barra, então
        // a checagem de "cobre o monitor inteiro sem título" lá embaixo já separa as duas.)
        // o próprio Windows sabe quando tem jogo/vídeo/apresentação em tela cheia (é o que esconde a barra dele)
        let mut estado = 0i32;
        // 3 = jogo em tela cheia (Direct3D), 4 = modo apresentação. (O 2, "ocupado", aparece em casos normais: não serve.)
        // ...mas só vale se a janela em foco cobre o monitor inteiro (jogo em janela também usa Direct3D)
        let cobre = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
        if SHQueryUserNotificationState(&mut estado) == 0 && matches!(estado, 3 | 4) && cobre {
            anotar_cheia(fg, &format!("tela cheia (Windows {estado}): {} | janela {},{},{},{}\n", exe_da_janela(fg), r.left, r.top, r.right, r.bottom));
            return true;
        }
        // janelas "fantasma" que cobrem a tela (sobreposições de lançadores, papéis de parede, gravadores...) não contam
        let ex = GetWindowLongPtrW(fg, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) != 0 {
            return false;
        }
        let mut cloaked: u32 = 0;
        DwmGetWindowAttribute(fg, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut c_void, 4);
        if cloaked != 0 {
            return false;
        }
        // e a janela cobre o monitor INTEIRO, sem barra de título (uma maximizada normal nunca cobre a parte da
        // barra, porque esse espaço fica reservado para ela)
        let estilo = GetWindowLongW(fg, GWL_STYLE) as u32;
        let cheia = estilo & WS_CAPTION != WS_CAPTION
            && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
        if cheia {
            // anota quem foi (para conferir se aparecer algum caso estranho)
            let w = mi.rcWork;
            let linha = format!("tela cheia: {} | classe {} | janela {},{},{},{} | monitor {},{},{},{} | livre {},{},{},{}\n",
                                exe_da_janela(fg), classe, r.left, r.top, r.right, r.bottom, m.left, m.top, m.right, m.bottom,
                                w.left, w.top, w.right, w.bottom);
            anotar_cheia(fg, &linha);
        }
        cheia
    }
}
