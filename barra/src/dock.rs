//! Estilo Dock: dock (barra de baixo) e a barra de cima (--topo).
use super::*;

impl App {
    pub(crate) fn estilo_dock(&self) -> bool {
        estilo_e_dock(&self.cfg.estilo)
    }

    /// Estilo GNOME: barra de cima (Atividades, relógio no meio, bandeja) + dock embaixo.
    pub(crate) fn gnome(&self) -> bool {
        self.cfg.estilo == "gnome"
    }

    /// Dock do estilo Dock (a barra de baixo, só com os apps).
    pub(crate) fn dock(&self) -> bool {
        self.estilo_dock() && !topo()
    }

    /// Estilo Dock: cada metade (dock embaixo e barra em cima) fica só com o que é dela.
    /// Isso vale só na memória: no arquivo continua o que você escolheu (ver `salvar_config`).
    pub(crate) fn ajustar_modo(&mut self) {
        let c = &mut self.cfg;
        if topo() {
            c.posicao = "cima".into(); c.flutuante = false; c.altura = c.topo_altura.clamp(24, 40);
            c.orion_na_barra = false; c.botao_iniciar = true; c.alinhamento = "esquerda".into();
            c.mostrar_rotulos = false; c.substituir_barra_windows = false; c.mostrar_area_de_trabalho = false;
            c.menu_tecla_windows = false; // a tecla Windows fica com o dock (ele mostra o dock junto com a pesquisa)
            c.menu_posicao = "barra".into();
        } else if estilo_e_dock(&c.estilo) {
            c.posicao = "baixo".into(); c.flutuante = true; c.alinhamento = "centro".into(); c.mostrar_rotulos = false;
            c.mostrar_relogio = false; c.mostrar_bandeja = false; c.mostrar_setinha = false;
            c.mostrar_area_de_trabalho = false;
            c.menu_posicao = "centro".into();
        }
    }

    /// Volta para o que está no arquivo e aplica o modo de novo (depois de salvar uma mudança).
    pub(crate) fn recarregar_memoria(&mut self) {
        self.cfg = self.cru.clone();
        self.aplicar_preset();
        self.ajustar_modo();
    }

    /// Este dock tem a barra de cima junto? (Minimal é só o dock)
    pub(crate) fn quer_topo(&self) -> bool {
        self.estilo_dock() && self.cfg.estilo != "minimal" && !self.cfg.dock_sem_topo && match self.cfg.topo_monitores.as_str() {
            "nenhum" => false,
            "todos" => true,
            _ => !extra(),
        }
    }

    /// Estilo Dock: o dock abre a barra de cima (o mesmo programa com --topo) e fecha ela quando o estilo muda.
    pub(crate) fn cuidar_topo(&mut self) {
        if topo() {
            return;
        }
        let quer = self.quer_topo();
        if let Some(f) = self.filho.as_mut() {
            let morreu = !matches!(f.try_wait(), Ok(None));
            if !quer || morreu {
                fechar_filho(f);
                self.filho = None;
            }
        }
        // o limite é só contra a barra de cima caindo em loop: trocar de estilo (fechar de propósito) zera a conta
        if !quer {
            self.filho_vezes = 0;
        }
        if quer && self.filho.is_none() && self.filho_vezes < 5 {
            use std::os::windows::process::CommandExt;
            if let Ok(exe) = std::env::current_exe() {
                let pid = unsafe { GetCurrentProcessId() };
                let mut cmd = std::process::Command::new(exe);
                cmd.arg(&self.cfg_caminho).arg("--topo").arg("--pai").arg(pid.to_string());
                if let Some(t) = TELA_EXTRA.get() {
                    cmd.arg("--tela").arg(format!("{},{},{},{}", t.left, t.top, t.right, t.bottom));
                }
                let r = cmd.creation_flags(0x0800_0000).spawn();
                if let Ok(f) = r {
                    self.filho = Some(f);
                    self.filho_vezes += 1;
                }
            }
        }
    }

}

impl App {
    /// "Todos os monitores": a barra principal abre uma barra (o mesmo programa com --tela) em cada outro
    /// monitor e fecha as que sobram (opção desligada ou monitor desconectado).
    pub(crate) fn cuidar_monitores(&mut self) {
        if topo() || extra() {
            return;
        }
        thread_local!(static FILHAS: RefCell<Vec<((i32, i32, i32, i32), std::process::Child)>> = RefCell::default());
        let quer: Vec<(i32, i32, i32, i32)> = if self.cfg.monitores == "todos" {
            outros_monitores().iter().map(|r| (r.left, r.top, r.right, r.bottom)).collect()
        } else {
            vec![]
        };
        FILHAS.with(|f| {
            let mut f = f.borrow_mut();
            f.retain_mut(|(r, c)| {
                let viva = matches!(c.try_wait(), Ok(None));
                if !viva || !quer.contains(r) {
                    fechar_filho(c);
                    return false;
                }
                true
            });
            for r in quer {
                if f.iter().any(|(q, _)| *q == r) {
                    continue;
                }
                use std::os::windows::process::CommandExt;
                let Ok(exe) = std::env::current_exe() else { return };
                let pid = unsafe { GetCurrentProcessId() };
                if let Ok(c) = std::process::Command::new(exe).arg(&self.cfg_caminho).arg("--pai").arg(pid.to_string())
                    .arg("--tela").arg(format!("{},{},{},{}", r.0, r.1, r.2, r.3)).creation_flags(0x0800_0000).spawn() {
                    f.push((r, c));
                }
            }
        });
    }

    /// Com a barra em todos os monitores, cada uma mostra só as janelas do seu monitor.
    pub(crate) fn janela_e_daqui(&self, h: HWND) -> bool {
        if self.cfg.monitores != "todos" || !self.cfg.apps_por_monitor || topo() {
            return true;
        }
        unsafe {
            let t = tela_rect();
            MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) == MonitorFromRect(&t, MONITOR_DEFAULTTOPRIMARY)
        }
    }

    /// Dock com "ocultar": confere se alguma janela aberta cobre o lugar dele (área de trabalho limpa = dock à vista).
    pub(crate) fn conferir_dock_livre(&mut self) {
        if !(self.dock() && self.cfg.dock_ocultar) {
            return;
        }
        let lay = self.layout_dock();
        let (Some(a), Some(b)) = (lay.first(), lay.last()) else { return };
        let (ox, oy) = self.pos_janela;
        let alt = self.altura();
        let e = self.tam_logico().1 as f32;
        let (x0, y0, x1, y1) = mapear(self.lado_dock(), e, a.0, self.extra as f32, b.1, (self.extra + alt + self.margem_dock) as f32);
        let area = RECT { left: ox + x0 as i32, top: oy + y0 as i32, right: ox + x1 as i32, bottom: oy + y1 as i32 };
        let livre = !self.janelas.iter().any(|j| unsafe {
            let mut r: RECT = std::mem::zeroed();
            IsIconic(j.hwnd) == 0 && IsWindowVisible(j.hwnd) != 0 && GetWindowRect(j.hwnd, &mut r) != 0
                && r.left < area.right && r.right > area.left && r.top < area.bottom && r.bottom > area.top
        });
        if livre != self.dock_livre {
            self.dock_livre = livre;
            self.pedir_animacao();
        }
    }

    /// Lado do dock: 0 embaixo, 1 na esquerda, 2 na direita (só no dock do estilo Dock).
    pub(crate) fn lado_dock(&self) -> u8 {
        if !self.dock() {
            return 0;
        }
        match self.cfg.dock_lado.as_str() { "esquerda" => 1, "direita" => 2, _ => 0 }
    }

    /// Tamanho da janela "deitada": comprimento (ao longo do dock) e espessura (da beirada da tela para dentro).
    /// O dock é todo pensado deitado embaixo; nas laterais só as coordenadas giram (os ícones não).
    pub(crate) fn tam_logico(&self) -> (i32, i32) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(self.hwnd, &mut rc) };
        if self.lado_dock() == 0 { (rc.right, rc.bottom) } else { (rc.bottom, rc.right) }
    }

    /// Ponto da janela (mouse) para as coordenadas do dock deitado.
    pub(crate) fn para_logico(&self, x: i32, y: i32) -> (i32, i32) {
        let (_, e) = self.tam_logico();
        match self.lado_dock() { 1 => (y, e - x), 2 => (y, x), _ => (x, y) }
    }

    /// Dock: onde cada ícone está agora (centralizado; os vizinhos abrem espaço para quem cresceu).
    pub(crate) fn layout_dock(&self) -> Vec<(f32, f32, f32)> {
        let mut v: Vec<(f32, f32, f32)> = Vec::with_capacity(self.botoes.len());
        let mut total = 0.0;
        for b in &self.botoes {
            let (larg, z) = self.anim.get(&b.chave).map(|a| (a.larg, a.zoom)).unwrap_or(((b.rc.right - b.rc.left) as f32, 1.0));
            v.push((total, total + larg * z, z));
            total += larg * z;
        }
        let ini = ((self.tam_logico().0 as f32 - total) / 2.0).round();
        for p in v.iter_mut() {
            p.0 += ini;
            p.1 += ini;
        }
        v
    }
}

impl App {
    /// Dock do estilo Dock: só os ícones num "pílula" centralizada; quem está perto do mouse cresce para cima.
    pub(crate) fn renderizar_dock(&mut self) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(self.hwnd, &mut rc) };
        let (fw, fh) = (rc.right.max(1), rc.bottom.max(1));
        let mut t = match self.tela.take() {
            Some(t) if t.w == fw && t.h == fh => t,
            _ => tela::Tela::nova(fw, fh),
        };
        let lado = self.lado_dock();
        let (larg, alt_j) = { let (a, b) = self.tam_logico(); (a.max(1), b.max(1)) };
        let ee = alt_j as f32;
        t.limpar();
        let fundo = cor(&self.cfg.cor_fundo, 0x101010);
        let destaque = self.destaque();
        let texto = cor(&self.cfg.cor_texto, 0xffffff);
        let opac = (self.cfg.opacidade as f32 / 255.0).max(0.004);
        let alt = self.altura() as f32;
        let ext = self.extra as f32;
        let desce = self.descida * (alt + self.margem_dock as f32 + self.px(4) as f32);
        let base = self.px(self.cfg.tamanho_icone.clamp(16, 48)) as f32;
        let amp = if self.cfg.mac_ampliar { self.cfg.mac_ampliacao.clamp(1.0, 2.2) } else { 1.0 };
        let lay = self.layout_dock();
        let pad = self.px(6) as f32;
        let meio = larg as f32 / 2.0;
        let (px0, px1) = match (lay.first(), lay.last()) {
            (Some(a), Some(b)) => (a.0 - pad, b.1 + pad),
            _ => (meio - pad, meio + pad),
        };
        // "tela toda": o fundo do dock vai de uma ponta à outra (os ícones continuam no meio)
        let (px0, px1) = if self.cfg.dock_tela_toda { (0.0, larg as f32) } else { (px0, px1) };
        let (y0, y1) = (ext + desce, ext + alt + desce);
        let raio = (self.px(self.cfg.cantos_barra.clamp(0, 24)) as f32).min(alt / 2.0);
        if self.descida < 0.999 {
            // sombra macia embaixo da pílula (poucas camadas bem transparentes)
            let s = self.px(10) as f32;
            for k in 1..=5 {
                let f = k as f32 / 5.0;
                caixa_m(&mut t, lado, ee, px0 - s * f * 0.5, y0 + s * f * 0.2, px1 + s * f * 0.5, y1 + s * f * 0.6, raio + s * f, 0x000000, 0.05 * (1.0 - f) * opac.max(0.5));
            }
            caixa_m(&mut t, lado, ee, px0, y0, px1, y1, raio, fundo, opac);
            // vidro: a metade de cima um pouco mais clara e um brilho fino na borda de cima
            caixa_m(&mut t, lado, ee, px0, y0, px1, (y0 + y1) / 2.0, raio, 0xffffff, 0.035);
            if self.cfg.linha_topo {
                contorno_m(&mut t, lado, ee, px0, y0, px1, y1, raio, misturar(fundo, 0xffffff, 0.22), 0.7);
                caixa_m(&mut t, lado, ee, px0 + raio, y0 + 1.0, px1 - raio, y0 + 2.0, 0.0, 0xffffff, 0.10);
            }
            if self.mouse_x.is_some() && ext > 0.0 {
                // quase invisível: segura o mouse entre os ícones crescidos (senão ele "cai" no vão e o dock encolhe)
                caixa_m(&mut t, lado, ee, px0, 0.0, px1, y0, 0.0, fundo, 0.004);
            }
        } else {
            // escondido: uma faixa quase invisível na beirada da tela chama o dock de volta
            caixa_m(&mut t, lado, ee, px0, alt_j as f32 - self.px(2) as f32, px1, alt_j as f32, 0.0, fundo, 0.004);
        }
        // vidro (desfoque) só atrás do fundo do dock, não na janela inteira (que é larga e quase toda transparente)
        let area_vidro = if self.cfg.efeito_vidro && self.descida < 0.999 && !self.escondida_tela_cheia && !menu::aberto() {
            let (a, b, c, d) = mapear(lado, ee, px0, y0, px1, y1);
            let (ox, oy) = self.pos_janela;
            Some((RECT { left: ox + a as i32, top: oy + b as i32, right: ox + c as i32, bottom: oy + d as i32 }, raio as i32))
        } else {
            None
        };
        self.vidro_dock(area_vidro);
        let arrastado = self.arrasto.as_ref().filter(|a| a.ativo).map(|a| (a.chave.clone(), (a.x - a.ofs) as f32));
        let mut orb = None;
        let maior = (base * amp).round() as i32;
        for (i, b) in self.botoes.iter().enumerate() {
            let Some(&(lx0, lx1, z)) = lay.get(i) else { break };
            let a = self.anim.get(&b.chave).copied().unwrap_or(Anim { x: lx0, larg: lx1 - lx0, hover: 0.0, ativo: 0.0, aparecer: 1.0, press: 0.0, zoom: 1.0 });
            let (x0, x1) = match &arrastado {
                Some((k, x)) if *k == b.chave => (*x, *x + (lx1 - lx0)),
                _ => (lx0, lx1),
            };
            let cx = (x0 + x1) / 2.0;
            let some = a.aparecer.clamp(0.0, 1.0);
            let tam = base * z * (1.0 - 0.12 * a.press);
            // a base dos ícones fica parada: eles crescem para cima
            let chao = y0 + (alt + base) / 2.0 + (1.0 - some) * alt * 0.6;
            let cy = chao - tam / 2.0;
            match b.alvo {
                Alvo::Iniciar if self.gnome() => {
                    // GNOME: "mostrar aplicativos" = grade de 3x3 pontinhos
                    let c = misturar(texto, destaque, a.hover.max(if b.ativo { 1.0 } else { 0.0 }));
                    let r = (tam * 0.075).max(1.5);
                    let passo = tam * 0.3;
                    for k in 0..9 {
                        let (qx, qy) = (cx + ((k % 3) as f32 - 1.0) * passo, cy + ((k / 3) as f32 - 1.0) * passo);
                        caixa_m(&mut t, lado, ee, qx - r, qy - r, qx + r, qy + r, r, c, 1.0);
                    }
                }
                Alvo::Iniciar => {
                    let q = tam * 0.27;
                    let gap = (tam * 0.06).max(1.0);
                    let c = misturar(texto, destaque, a.hover.max(if b.ativo { 1.0 } else { 0.0 }));
                    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                        let qx = cx - q - gap / 2.0 + dx * (q + gap);
                        let qy = cy - q - gap / 2.0 + dy * (q + gap);
                        caixa_m(&mut t, lado, ee, qx, qy, qx + q, qy + q, q * 0.22, misturar(c, destaque, dy * 0.4), 1.0);
                    }
                }
                Alvo::Orion => {
                    // fundo redondo, para a bolinha ter o mesmo peso dos ícones dos apps
                    let rf = tam * 0.48;
                    caixa_m(&mut t, lado, ee, cx - rf, cy - rf, cx + rf, cy + rf, rf, misturar(fundo, 0x000000, 0.45), 0.95);
                    contorno_m(&mut t, lado, ee, cx - rf, cy - rf, cx + rf, cy + rf, rf, destaque, 0.18 + 0.25 * a.hover);
                    let tam_orb = rf * 2.0;
                    let lado_q = (tam_orb * 1.08) as i32 + self.px(6);
                    let (ox, oy, _, _) = mapear(lado, ee, cx, cy, cx, cy);
                    let r = RECT { left: ox as i32 - lado_q / 2, top: oy as i32 - lado_q / 2, right: ox as i32 + lado_q / 2, bottom: oy as i32 + lado_q / 2 };
                    orb = Some((r, copiar_area(&mut t, &r), oy, tam_orb));
                    self.pintar_orb_tam(&mut t, ox, oy, tam_orb * (1.0 + 0.08 * a.hover));
                }
                Alvo::Janela(_) | Alvo::Fixado(_) => {
                    // parado: ícone no tamanho exato; crescendo: o maior, reduzido (sem gerar um ícone por tamanho)
                    let exato = (tam - base).abs() < 0.5;
                    let pedido = if exato { base as i32 } else { maior };
                    match tela::icone(b.icone, pedido) {
                        Some(img) if exato => {
                            let (ix, iy, _, _) = mapear(lado, ee, cx - base / 2.0, cy - base / 2.0, cx + base / 2.0, cy + base / 2.0);
                            t.imagem(&img, pedido, pedido, ix.round() as i32, iy.round() as i32, some)
                        }
                        Some(img) => {
                            let (ix, iy, _, _) = mapear(lado, ee, cx - tam / 2.0, cy - tam / 2.0, cx + tam / 2.0, cy + tam / 2.0);
                            t.imagem_escalada(&img, pedido, ix, iy, tam, some)
                        }
                        None => caixa_m(&mut t, lado, ee, cx - tam / 2.0, cy - tam / 2.0, cx + tam / 2.0, cy + tam / 2.0, tam * 0.22, misturar(fundo, texto, 0.25), some),
                    }
                    if b.aberto && arrastado.as_ref().map(|(k, _)| *k != b.chave).unwrap_or(true) {
                        // pontinho de app aberto; em foco vira um tracinho da cor de destaque
                        let r = self.px(2) as f32;
                        let meia = r + self.px(5) as f32 * a.ativo;
                        let py = y1 - self.px(4) as f32;
                        let c = misturar(misturar(texto, fundo, 0.35), destaque, a.ativo);
                        caixa_m(&mut t, lado, ee, cx - meia, py - r, cx + meia, py + r, r, c, some);
                        if b.grupo.len() > 1 {
                            caixa_m(&mut t, lado, ee, cx + meia + r, py - r, cx + meia + r * 3.0, py + r, r, c, some);
                        }
                    }
                    // nome do app acima do ícone, quando o mouse para em cima (como nos docks)
                    if a.hover > 0.05 && !b.rotulo.is_empty() && arrastado.is_none() {
                        let (tw, th) = tela::medir(&b.rotulo, self.fonte);
                        let (pw, ph) = (tw as f32 + self.px(20) as f32, th as f32 + self.px(10) as f32);
                        let sobe = (1.0 - a.hover) * self.px(4) as f32;
                        let (bx, by) = if lado == 0 {
                            ((cx - pw / 2.0).clamp(0.0, larg as f32 - pw), (cy - tam / 2.0 - self.px(8) as f32 - ph + sobe).max(0.0))
                        } else {
                            // nas laterais o nome fica ao lado do ícone, virado para o meio da tela
                            let (qx, qy, _, _) = mapear(lado, ee, cx, cy, cx, cy);
                            let d = tam / 2.0 + self.px(8) as f32 + sobe;
                            let bx = if lado == 1 { qx + d } else { qx - d - pw };
                            (bx.clamp(0.0, (fw as f32 - pw).max(0.0)), (qy - ph / 2.0).clamp(0.0, (fh as f32 - ph).max(0.0)))
                        };
                        t.caixa(bx, by, bx + pw, by + ph, ph / 2.0, misturar(fundo, 0x000000, 0.25), 0.92 * a.hover);
                        t.contorno(bx, by, bx + pw, by + ph, ph / 2.0, misturar(fundo, 0xffffff, 0.2), 0.8 * a.hover);
                        let rr = RECT { left: bx as i32, top: by as i32, right: (bx + pw) as i32, bottom: (by + ph) as i32 };
                        t.texto(&b.rotulo, self.fonte, rr, 1, texto, a.hover);
                    }
                }
                Alvo::Musica(qual) => {
                    let (a0, b0, a1, b1) = mapear(lado, ee, lx0, y0, lx1, y1);
                    self.pintar_musica(&mut t, qual, RECT { left: a0 as i32, top: b0 as i32, right: a1 as i32, bottom: b1 as i32 }, a.hover, a.press, texto, fundo);
                }
                Alvo::Notif => {
                    // fundo redondo, como o da bolinha, para ter o mesmo peso dos ícones
                    let rf = tam * 0.48;
                    caixa_m(&mut t, lado, ee, cx - rf, cy - rf, cx + rf, cy + rf, rf, misturar(misturar(fundo, 0x000000, 0.45), texto, 0.08 * a.hover), 0.95);
                    let (ox, oy, _, _) = mapear(lado, ee, cx, cy, cx, cy);
                    self.pintar_sino(&mut t, ox, oy, rf * 0.75, texto);
                }
                _ => {}
            }
        }
        self.orb_fundo = orb;
        t.mostrar(self.hwnd, self.pos_janela.0, self.pos_janela.1, 255);
        self.tela = Some(t);
    }
}

thread_local!(static VIDRO_DOCK: RefCell<Vidro> = RefCell::default());

impl App {
    /// Janela de vidro atrás do dock: desfoca só a área do fundo dele. `None` esconde.
    pub(crate) fn vidro_dock(&self, area: Option<(RECT, i32)>) {
        VIDRO_DOCK.with(|v| match area {
            Some((r, raio)) => v.borrow_mut().mostrar(self.hwnd, r, raio),
            None => v.borrow_mut().esconder(),
        });
    }
}

/// Estilos que usam o dock embaixo: Dock, GNOME (dock + barra de cima) e Minimal (só o dock).
pub(crate) fn estilo_e_dock(estilo: &str) -> bool {
    matches!(estilo, "dock" | "gnome" | "minimal")
}

/// Fecha uma barra filha pedindo com jeito (ela tira a reserva de espaço da tela ao sair; matar direto deixava
/// um vão onde ela estava). Se não fechar em ~1 s, aí sim mata.
pub(crate) fn fechar_filho(f: &mut std::process::Child) {
    unsafe extern "system" fn achar(h: HWND, pid: LPARAM) -> BOOL {
        let mut p = 0u32;
        GetWindowThreadProcessId(h, &mut p);
        if p as LPARAM == pid {
            PostMessageW(h, WM_ORION_FECHAR, 0, 0);
        }
        1
    }
    if matches!(f.try_wait(), Ok(None)) {
        unsafe { EnumWindows(Some(achar), f.id() as LPARAM) };
        for _ in 0..20 {
            if !matches!(f.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    let _ = f.kill();
    let _ = f.wait();
}

/// Retângulos dos monitores que não são o principal.
pub(crate) fn outros_monitores() -> Vec<RECT> {
    unsafe extern "system" fn junta(m: HMONITOR, _: HDC, _: *mut RECT, dados: LPARAM) -> BOOL {
        let v = &mut *(dados as *mut Vec<RECT>);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(m, &mut mi) != 0 && mi.dwFlags & MONITORINFOF_PRIMARY == 0 {
            v.push(mi.rcMonitor);
        }
        1
    }
    let mut v: Vec<RECT> = vec![];
    unsafe { EnumDisplayMonitors(0, std::ptr::null(), Some(junta), &mut v as *mut _ as LPARAM) };
    v
}

/// Retângulo do dock deitado (embaixo) para a janela de verdade: nas laterais x e y trocam e a beirada da
/// tela (embaixo, na espessura `e`) vira a esquerda ou a direita.
pub(crate) fn mapear(lado: u8, e: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> (f32, f32, f32, f32) {
    match lado { 1 => (e - y1, x0, e - y0, x1), 2 => (y0, x0, y1, x1), _ => (x0, y0, x1, y1) }
}

#[allow(clippy::too_many_arguments)]
fn caixa_m(t: &mut tela::Tela, lado: u8, e: f32, x0: f32, y0: f32, x1: f32, y1: f32, raio: f32, c: u32, a: f32) {
    let (x0, y0, x1, y1) = mapear(lado, e, x0, y0, x1, y1);
    t.caixa(x0, y0, x1, y1, raio, c, a);
}

#[allow(clippy::too_many_arguments)]
fn contorno_m(t: &mut tela::Tela, lado: u8, e: f32, x0: f32, y0: f32, x1: f32, y1: f32, raio: f32, c: u32, a: f32) {
    let (x0, y0, x1, y1) = mapear(lado, e, x0, y0, x1, y1);
    t.contorno(x0, y0, x1, y1, raio, c, a);
}

#[cfg(test)]
mod testes {
    use super::mapear;
    #[test]
    fn dock_lateral_gira_as_coordenadas() {
        assert_eq!(mapear(0, 80.0, 1.0, 2.0, 3.0, 4.0), (1.0, 2.0, 3.0, 4.0));
        // esquerda: a beirada de baixo (y = 80) vira x = 0
        assert_eq!(mapear(1, 80.0, 10.0, 70.0, 20.0, 80.0), (0.0, 10.0, 10.0, 20.0));
        // direita: a beirada de baixo vira x = 80 (lado direito da janela)
        assert_eq!(mapear(2, 80.0, 10.0, 70.0, 20.0, 80.0), (70.0, 10.0, 80.0, 20.0));
    }
}
