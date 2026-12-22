//! Ações: teclado, cliques (esquerdo/direito), menus, abrir apps e calendário.
use super::*;

// ---------------------------------------------------------------- teclado (Iniciar, Win+D, atalho do Orion)
pub(crate) fn tecla(vk: u16, soltar: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if soltar { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
        },
    }
}

pub(crate) fn apertar(teclas: &[u16]) {
    let mut v: Vec<INPUT> = teclas.iter().map(|&k| tecla(k, false)).collect();
    v.extend(teclas.iter().rev().map(|&k| tecla(k, true)));
    unsafe { SendInput(v.len() as u32, v.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

pub(crate) fn atalho(texto: &str) -> Vec<u16> {
    let mut v = vec![];
    for parte in texto.to_lowercase().split('+') {
        let p = parte.trim();
        let k = match p {
            "ctrl" | "control" => VK_CONTROL,
            "alt" => VK_MENU,
            "shift" => VK_SHIFT,
            "win" => VK_LWIN,
            "space" | "espaco" => VK_SPACE,
            s if s.len() == 1 => s.to_ascii_uppercase().as_bytes()[0] as u16,
            s if s.starts_with('f') && s[1..].parse::<u16>().is_ok() => VK_F1 + s[1..].parse::<u16>().unwrap() - 1,
            _ => continue,
        };
        v.push(k);
    }
    v
}

// ---------------------------------------------------------------- ações
pub(crate) fn ativar(hwnd: HWND) {
    unsafe {
        if GetForegroundWindow() == hwnd && IsIconic(hwnd) == 0 {
            ShowWindow(hwnd, SW_MINIMIZE);
        } else {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }
}

pub(crate) fn abrir(caminho: &str) {
    let op = w("open");
    let p = w(caminho);
    unsafe { ShellExecuteW(0, op.as_ptr(), p.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

#[allow(dead_code)]
pub(crate) fn menu_popup(hwnd: HWND, itens: &[(usize, &str)]) -> usize {
    let v: Vec<contexto::Item> = itens.iter().map(|(id, t)| if *id == 0 { contexto::Item::separador() } else { contexto::Item::novo(*id, t, "") }).collect();
    mostrar_menu(hwnd, v)
}

pub(crate) fn mostrar_menu(hwnd: HWND, itens: Vec<contexto::Item>) -> usize {
    let est = com_app(|a| a.estilo_menu()).unwrap_or(contexto::Estilo { fundo: 0x101010, destaque: 0xffcd60, texto: 0xffffff, esc: 1.0 });
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    contexto::mostrar(hwnd, itens, p.x, p.y, est)
}

/// Pede ao Orion para abrir uma página das Configurações dele ("barra", "geral"...) .
pub(crate) fn pedir_ao_orion(pagina: &str) {
    let arq = com_app(|a| a.cfg_caminho.with_file_name("abrir_config.pedido"));
    if let Some(arq) = arq {
        let _ = std::fs::write(arq, pagina);
    }
}

pub(crate) fn caminho_do_processo(hwnd: HWND) -> (String, u32) {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        (exe_da_janela(hwnd), pid)
    }
}

pub(crate) fn finalizar_processo(pid: u32) {
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if h != 0 {
            TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}

pub(crate) fn abrir_local(caminho: &str) {
    if caminho.is_empty() {
        return;
    }
    let arg = w(&format!("/select,\"{caminho}\""));
    let exp = w("explorer.exe");
    unsafe { ShellExecuteW(0, w("open").as_ptr(), exp.as_ptr(), arg.as_ptr(), std::ptr::null(), SW_SHOWNORMAL) };
}

pub(crate) fn com_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

pub(crate) fn redesenhar(hwnd: HWND) {
    if com_app(|a| a.renderizar()).is_none() {
        unsafe { PostMessageW(hwnd, WM_REDESENHAR, 0, 0) }; // estava ocupado: desenha logo em seguida
    }
}

/// Um ícone da setinha foi solto em (x, y): se for em cima da barra, ele fica nela.
pub(crate) fn soltar_na_barra(chave: String, x: i32, y: i32) -> bool {
    com_app(|a| {
        let r = a.rect_tela();
        let folga = a.px(10);
        if x >= r.left && x < r.right && y >= r.top - folga && y < r.bottom + folga {
            if !a.cfg.bandeja_fixos.contains(&chave) {
                a.cfg.bandeja_fixos.push(chave);
                a.salvar_config();
            }
            a.montar();
            a.renderizar();
            true
        } else {
            false
        }
    }).unwrap_or(false)
}

pub(crate) fn redesenhar_barra() {
    let h = BARRA_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe { PostMessageW(h, WM_REDESENHAR, 0, 0) };
    }
}

pub(crate) fn abrir_menu_iniciar() {
    if topo() {
        // barra de cima do estilo Dock: quem abre a pesquisa é o dock (assim ele aparece junto)
        let h = unsafe { FindWindowW(w(CLASSE).as_ptr(), std::ptr::null()) };
        if h != 0 {
            unsafe { PostMessageW(h, WM_ABRIR_MENU, 0, 0) };
            return;
        }
    }
    let dados = com_app(|a| {
        if !a.cfg.menu_ativo {
            return None;
        }
        // dock escondido: aparece junto com a pesquisa e some de novo quando ela fechar
        if a.dock() && a.cfg.dock_ocultar && !menu::aberto() {
            a.dock_mostrar = true;
            a.pedir_animacao();
            unsafe { SetTimer(a.hwnd, T_OCULTAR, 800, None) };
        }
        let r = a.rect_tela();
        let x = a.botoes.iter().find(|b| b.alvo == Alvo::Iniciar).map(|b| r.left + b.rc.left).unwrap_or(r.left);
        Some((r, x, a.escala, a.opcoes_menu(), a.face_icones.clone()))
    }).flatten();
    match dados {
        Some((r, x, esc, op, face)) => menu::alternar(&r, x, esc, op, &face),
        None => {
            apertar(&[VK_LWIN]); // injetada: o gancho deixa passar e abre o Iniciar do Windows
        }
    }
}

impl App {
    /// O sino aparece nesta barra? No estilo Dock ele fica na barra de cima; sem ela, no próprio dock.
    pub(crate) fn tem_sino(&self) -> bool {
        self.cfg.mostrar_notificacoes && !(self.dock() && self.quer_topo())
    }

    /// O widget de música segue a mesma regra de lugar do sino.
    pub(crate) fn tem_musica(&self) -> bool {
        self.cfg.musica && !(self.dock() && self.quer_topo())
    }

    /// Trocar os avisos só vale com o sino ligado (senão ninguém mostraria nada).
    pub(crate) fn ligar_notificacoes(&self) {
        let trocar = self.cfg.mostrar_notificacoes && self.cfg.notif_avisos && notif::avisos::DONO.load(Ordering::SeqCst);
        notif::ligar(self.hwnd, self.tem_sino(), trocar);
    }

    /// Janelas do app agrupado neste botão e o lugar dele na tela (None = uma janela só).
    pub(crate) fn grupo_do_botao(&self, h: HWND) -> Option<(Vec<HWND>, RECT)> {
        let i = self.botoes.iter().position(|b| b.alvo == Alvo::Janela(h) && b.grupo.len() > 1)?;
        Some((self.botoes[i].grupo.clone(), self.na_tela(i)?))
    }

    /// Onde o botão está na tela (no dock ele muda de tamanho e pode estar em pé).
    fn na_tela(&self, i: usize) -> Option<RECT> {
        if !self.dock() {
            let (r, b) = (self.rect_tela(), self.botoes[i].rc);
            return Some(RECT { left: r.left + b.left, top: r.top, right: r.left + b.right, bottom: r.bottom });
        }
        let (x0, x1, _) = *self.layout_dock().get(i)?;
        let e = self.tam_logico().1 as f32;
        let (a, b, c, d) = dock::mapear(self.lado_dock(), e, x0, self.extra as f32, x1, (self.extra + self.altura()) as f32);
        let (ox, oy) = self.pos_janela;
        Some(RECT { left: ox + a as i32, top: oy + b as i32, right: ox + c as i32, bottom: oy + d as i32 })
    }

    /// Onde o sino está na tela e para que lado as janelas dele abrem.
    pub(crate) fn ancora_sino(&self) -> Option<notif_painel::Ancora> {
        let i = self.botoes.iter().position(|b| b.alvo == Alvo::Notif)?;
        let botao = self.na_tela(i)?;
        let lado = if self.dock() { self.lado_dock() } else if self.cfg.posicao == "cima" { 3 } else { 0 };
        Some(notif_painel::Ancora { botao, lado, esc: self.escala, fundo: cor(&self.cfg.cor_fundo, 0x101010), destaque: self.destaque(),
                                    texto: cor(&self.cfg.cor_texto, 0xffffff), face_icones: self.face_icones.clone() })
    }
}

/// A lista de notificações mudou: contador, menu aberto e avisos (só a barra do monitor principal avisa).
pub(crate) fn chegou_notificacao(hwnd: HWND) {
    redesenhar_barra();
    notif_painel::atualizar();
    let mut novas = notif::pegar_novas();
    if notif_painel::aberto() && !novas.is_empty() {
        notif::marcar_vistas(); // chegou com o menu aberto: a pessoa já está vendo
        return;
    }
    let Some((ligado, ancora)) = com_app(|a| (a.tem_sino() && a.cfg.notif_avisos, a.ancora_sino())) else { return };
    if !ligado || novas.is_empty() || (extra() && !notif::exemplo()) || notif::nao_perturbe() || tela_cheia::tela_cheia_na_frente(hwnd) {
        return;
    }
    novas.retain(|n| !notif::avisos::silenciado(&n.aumid));
    if let (Some(a), false) = (ancora, novas.is_empty()) {
        if com_app(|a| a.cfg.notif_som).unwrap_or(false) {
            memoria::som_de_aviso();
        }
        notif_painel::avisar(a, novas);
    }
}

/// A limpeza de memória terminou: conta o resultado num aviso (no sino, ou no canto de cima se ele estiver em outra barra).
pub(crate) fn avisar_memoria() {
    let Some((titulo, texto)) = memoria::pegar_recado() else { return };
    let ancora = com_app(|a| a.ancora_sino().unwrap_or_else(|| {
        let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        unsafe { GetMonitorInfoW(MonitorFromWindow(a.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) };
        let m = mi.rcMonitor;
        notif_painel::Ancora { botao: RECT { left: m.right - a.px(60), top: m.top, right: m.right, bottom: m.top + a.px(a.cfg.topo_altura) }, lado: 3, esc: a.escala,
                               fundo: cor(&a.cfg.cor_fundo, 0x101010), destaque: a.destaque(), texto: cor(&a.cfg.cor_texto, 0xffffff), face_icones: a.face_icones.clone() }
    }));
    if let Some(a) = ancora {
        notif_painel::avisar(a, vec![notif::Nota { id: u32::MAX, app: "Memória".into(), aumid: String::new(), titulo, texto, quando: notif::agora(), icone: 0 }]);
    }
}

/// Submenu "Memória": limpar agora, limpar sozinho e os apps abertos sem janela (clicar fecha).
fn itens_memoria(parados: &[memoria::Parado]) -> contexto::Item {
    use contexto::Item as I;
    let (auto, limite) = com_app(|a| (a.cfg.memoria_auto, memoria::limite(&a.cfg))).unwrap_or((false, 80));
    let mut v = vec![I::novo(80, "Limpar agora", "\u{EA99}"), I::marca(81, &format!("Limpar sozinho acima de {limite}%"), auto), I::separador()];
    if parados.is_empty() {
        v.push(I::novo(0, "Nenhum app aberto sem janela", "").desligado());
    } else {
        v.push(I::novo(0, "Abertos sem janela (clique para fechar)", "").desligado());
        v.extend(parados.iter().enumerate().map(|(i, p)| I::novo(130 + i, &format!("{}   {} MB", p.nome, p.mb), "\u{E8BB}").perigoso()));
    }
    I::sub("Memória", "\u{E964}", v)
}

fn acao_memoria(hwnd: HWND, id: usize, parados: &[memoria::Parado]) {
    match id {
        80 => memoria::limpar(hwnd),
        81 => { com_app(|a| a.mudar(|c| c.memoria_auto = !c.memoria_auto)); }
        _ => if let Some(p) = id.checked_sub(130).and_then(|i| parados.get(i)) {
            memoria::fechar(hwnd, p.clone());
        }
    }
}

/// Calendário do relógio (abre encostado nele; clicar de novo fecha).
pub(crate) fn abrir_calendario() {
    if let Some((barra, dir, esc, cores, face, dados)) = com_app(|a| {
        let r = a.rect_tela();
        let dir = a.botoes.iter().find(|b| b.alvo == Alvo::Relogio).map(|b| r.left + b.rc.right).unwrap_or(r.right);
        let cores = calendario::Cores { fundo: cor(&a.cfg.cor_fundo, 0x101010), destaque: a.destaque(), texto: cor(&a.cfg.cor_texto, 0xffffff) };
        (r, dir, a.escala, cores, a.face_icones.clone(), a.cfg_caminho.parent().map(|p| p.to_path_buf()).unwrap_or_default())
    }) {
        calendario::alternar(&barra, dir, esc, cores, &face, dados);
    }
}

/// Canto de baixo do botão na tela (o menu abre encostado nele, não onde o mouse está).
fn ponto_do_botao(alvo: Alvo, direita: bool) -> (i32, i32) {
    com_app(|a| {
        let r = a.rect_tela();
        a.botoes.iter().find(|b| b.alvo == alvo).map(|b| {
            let x = if direita { r.left + b.rc.right } else { r.left + b.rc.left };
            if a.cfg.posicao == "cima" { (x, r.bottom) } else { (x, r.top) }
        }).unwrap_or((r.left, r.bottom))
    }).unwrap_or((0, 0))
}

fn mostrar_menu_em(hwnd: HWND, itens: Vec<contexto::Item>, (x, y): (i32, i32)) -> usize {
    let est = com_app(|a| a.estilo_menu()).unwrap_or(contexto::Estilo { fundo: 0x101010, destaque: 0xffcd60, texto: 0xffffff, esc: 1.0 });
    contexto::mostrar(hwnd, itens, x, y, est)
}

fn rodar_oculto(exe: &str, args: &str) {
    let (e, a) = (w(exe), w(args));
    unsafe { ShellExecuteW(0, w("open").as_ptr(), e.as_ptr(), a.as_ptr(), std::ptr::null(), SW_HIDE) };
}

/// Botão de perfil (canto esquerdo da barra de cima): foto, configurações e ligar/desligar.
pub(crate) fn menu_perfil(hwnd: HWND) {
    use contexto::Item as I;
    let esc = com_app(|a| a.escala).unwrap_or(1.0);
    let lado = (40.0 * esc).round() as i32;
    let foto = perfil::foto(lado).map(|f| (f, lado));
    let v = vec![
        I::cabecalho(&perfil::nome(), &perfil::ligado_ha(), foto),
        I::separador(),
        I::novo(1, "Configurações do Mintaka", "\u{E713}"),
        I::novo(2, "Plugins do Mintaka", "\u{EA86}"),
        I::novo(3, "Configurações do Windows", "\u{E770}"),
        I::novo(4, "Sua conta", "\u{E77B}"),
        I::separador(),
        I::novo(5, "Gerenciador de Tarefas", "\u{E9D9}"),
        I::novo(6, "Explorador de Arquivos", "\u{EC50}"),
        I::separador(),
        I::novo(7, "Bloquear", "\u{E72E}"),
        I::novo(8, "Sair da conta", "\u{F3B1}"),
        I::sub("Ligar/desligar", "\u{E7E8}", itens_energia()),
    ];
    match mostrar_menu_em(hwnd, v, ponto_do_botao(Alvo::Iniciar, false)) {
        1 => pedir_ao_orion("geral"),
        2 => pedir_ao_orion("plugins"),
        3 => abrir("ms-settings:"),
        4 => abrir("ms-settings:yourinfo"),
        5 => abrir("taskmgr.exe"),
        6 => abrir("explorer.exe"),
        id => energia(id),
    }
}

fn itens_energia() -> Vec<contexto::Item> {
    use contexto::Item as I;
    vec![I::novo(9, "Suspender", "\u{E708}"), I::novo(10, "Reiniciar", "\u{E777}"), I::novo(11, "Desligar", "\u{E7E8}").perigoso()]
}

/// Bloquear (7), sair (8), suspender (9), reiniciar (10), desligar (11).
fn energia(id: usize) {
    use windows_sys::Win32::System::Shutdown::{ExitWindowsEx, LockWorkStation, EWX_LOGOFF};
    match id {
        7 => unsafe { LockWorkStation(); },
        8 => unsafe { ExitWindowsEx(EWX_LOGOFF, 0); },
        9 => unsafe { windows_sys::Win32::System::Power::SetSuspendState(0, 0, 0); },
        10 => rodar_oculto("shutdown.exe", "/r /t 0"),
        11 => rodar_oculto("shutdown.exe", "/s /t 0"),
        _ => {}
    }
}

/// Botão de energia do painel rápido: abre no mouse.
pub(crate) fn menu_energia() {
    use contexto::Item as I;
    let mut v = vec![I::novo(7, "Bloquear", "\u{E72E}"), I::novo(8, "Sair da conta", "\u{F3B1}"), I::separador()];
    v.extend(itens_energia());
    energia(mostrar_menu(0, v));
}

/// Itens de ligar/desligar CPU, memória, GPU e disco na barra (ids 1 a 4), com o valor de agora.
fn itens_metricas() -> Vec<contexto::Item> {
    use contexto::Item as I;
    let lig = com_app(|a| a.cfg.topo_monitor.clone()).unwrap_or_default();
    let tem = |k: &str| lig.iter().any(|x| x == k);
    let u = monitor::uso();
    let pct = |v: Option<u8>| v.map(|v| format!("{v}%")).unwrap_or_else(|| "–".into());
    vec![
        I::marca(1, &format!("Processador (CPU)   {}", pct(u.cpu)), tem("cpu")),
        I::marca(2, &format!("Memória   {}", pct(u.memoria)), tem("memoria")),
        I::marca(3, &format!("Placa de vídeo (GPU)   {}", pct(u.gpu)), tem("gpu")),
        I::marca(4, &format!("Disco   {}", pct(u.disco)), tem("disco")),
    ]
}

/// Liga/desliga uma métrica na barra (pelo menos uma fica, senão o botão some).
fn alternar_metrica(id: usize) {
    let Some(k) = ["cpu", "memoria", "gpu", "disco"].get(id.wrapping_sub(1)).copied() else { return };
    com_app(|a| a.mudar(|c| {
        if let Some(i) = c.topo_monitor.iter().position(|x| x == k) {
            if c.topo_monitor.len() > 1 { c.topo_monitor.remove(i); }
        } else {
            c.topo_monitor.push(k.into());
            let ordem = ["cpu", "memoria", "gpu", "disco"];
            c.topo_monitor.sort_by_key(|x| ordem.iter().position(|o| o == x).unwrap_or(9));
        }
    }));
}

/// Clique no monitor: painel com gráficos (padrão) ou o menu simples, conforme a configuração.
pub(crate) fn abrir_monitor(hwnd: HWND) {
    let painel = com_app(|a| a.cfg.monitor_painel).unwrap_or(true);
    if !painel {
        return menu_monitor(hwnd);
    }
    if let Some((barra, dir, esc, cores, face)) = com_app(|a| {
        let r = a.rect_tela();
        let b = a.botoes.iter().find(|b| b.alvo == Alvo::Monitor).map(|b| (r.left + b.rc.left, r.left + b.rc.right)).unwrap_or((r.right, r.right));
        // alinhado à direita do botão, mas sem passar da tela
        let cores = monitor_painel::Cores { fundo: cor(&a.cfg.cor_fundo, 0x101010), destaque: a.destaque(), texto: cor(&a.cfg.cor_texto, 0xffffff) };
        (r, b.1, a.escala, cores, a.face_icones.clone())
    }) {
        monitor_painel::alternar(&barra, dir, esc, cores, &face);
    }
}

/// Menu simples do monitor: o que mostrar e atalhos para as ferramentas do Windows.
pub(crate) fn menu_monitor(hwnd: HWND) {
    use contexto::Item as I;
    let mut v = itens_metricas();
    let parados = memoria::parados();
    v.extend([I::separador(), itens_memoria(&parados), I::novo(5, "Gerenciador de Tarefas", "\u{E9D9}"), I::novo(6, "Monitor de Recursos", "\u{E9D2}"),
              I::novo(7, "Configurações do monitor", "\u{E713}")]);
    // os números se atualizam enquanto o menu está aberto (a leitura fica rápida, a cada 1 s)
    monitor::RAPIDO.store(true, std::sync::atomic::Ordering::SeqCst);
    let est = com_app(|a| a.estilo_menu()).unwrap_or(contexto::Estilo { fundo: 0x101010, destaque: 0xffcd60, texto: 0xffffff, esc: 1.0 });
    let (x, y) = ponto_do_botao(Alvo::Monitor, false);
    let textos = || itens_metricas().into_iter().map(|i| (i.id, i.texto)).collect();
    let id = contexto::mostrar_vivo(hwnd, v, x, y, est, textos);
    monitor::RAPIDO.store(false, std::sync::atomic::Ordering::SeqCst);
    match id {
        5 => abrir("taskmgr.exe"),
        6 => abrir("resmon.exe"),
        7 => menu_monitor_config(),
        80 | 81 | 130..=139 => acao_memoria(hwnd, id, &parados),
        id => alternar_metrica(id),
    }
}

/// Configurações do monitor (engrenagem do painel / item do menu): o que o clique abre e o que aparece na barra.
pub(crate) fn menu_monitor_config() {
    use contexto::Item as I;
    let painel = com_app(|a| a.cfg.monitor_painel).unwrap_or(true);
    let mut v = vec![I::marca(10, "Ao clicar: painel com gráficos", painel), I::marca(11, "Ao clicar: menu simples", !painel), I::separador()];
    v.extend(itens_metricas());
    v.extend([I::separador(), I::novo(12, "Mais opções nas Configurações do Mintaka", "\u{E713}")]);
    let hwnd = com_app(|a| a.hwnd).unwrap_or(0);
    match mostrar_menu_em(hwnd, v, ponto_do_botao(Alvo::Monitor, false)) {
        10 => { com_app(|a| a.mudar(|c| c.monitor_painel = true)); }
        11 => { com_app(|a| a.mudar(|c| c.monitor_painel = false)); }
        12 => pedir_ao_orion("plugins"),
        id => alternar_metrica(id),
    }
}
pub(crate) fn clique(hwnd: HWND, alvo: Alvo) {
    match alvo {
        // barra de cima: no GNOME é o "Atividades" (abre o Iniciar); no Dock é a foto da conta
        Alvo::Iniciar if topo() && !com_app(|a| a.gnome()).unwrap_or(false) => menu_perfil(hwnd),
        Alvo::Iniciar => abrir_menu_iniciar(),
        Alvo::Orion => {
            let teclas = com_app(|a| atalho(&a.cfg.atalho_orion)).unwrap_or_default();
            if !teclas.is_empty() {
                apertar(&teclas);
            }
        }
        Alvo::Janela(h) => match com_app(|a| a.grupo_do_botao(h)).flatten() {
            Some((hs, botao)) => alternador::grupo(hs, botao),
            None => ativar(h),
        },
        Alvo::Fixado(i) => {
            if let Some(c) = com_app(|a| a.cfg.fixados.get(i).cloned()).flatten() {
                abrir(&c);
            }
        }
        Alvo::Relogio => abrir_calendario(),
        Alvo::Bandeja => {
            if let Some((barra, dir, esc, cores, face, atalho_o)) = com_app(|a| {
                let r = a.rect_tela();
                let dir = a.botoes.iter().find(|b| b.alvo == Alvo::Bandeja).map(|b| r.left + b.rc.right).unwrap_or(r.right);
                (r, dir, a.escala, a.cores_painel(), a.face_icones.clone(), atalho(&a.cfg.atalho_orion))
            }) {
                painel::alternar(&barra, dir, esc, cores, &face, atalho_o);
            }
        }
        Alvo::AreaDeTrabalho => apertar(&[VK_LWIN, b'D' as u16]),
        Alvo::Titulo => {}
        Alvo::Monitor => abrir_monitor(hwnd),
        Alvo::Notif => {
            if let Some(a) = com_app(|a| a.ancora_sino()).flatten() {
                notif_painel::alternar(a);
                redesenhar_barra();
            }
        }
        // clicar na capa ou no título também toca/pausa
        Alvo::Musica(b) => {
            let b = b.unwrap_or(musica::Botao::Tocar);
            let pode = musica::agora().map(|m| match b { musica::Botao::Voltar => m.voltar, musica::Botao::Tocar => m.tocar, musica::Botao::Passar => m.passar });
            if pode == Some(true) {
                musica::apertar(b);
            }
        }
        Alvo::Tray(i) => {
            if let Some(k) = com_app(|a| a.cfg.bandeja_fixos.get(i).cloned()).flatten() {
                bandeja::clicar_chave(&k, false);
            }
        }
        Alvo::Setinha => {
            if let Some((barra, cx, esc, est)) = com_app(|a| {
                let r = a.rect_tela();
                let cx = a.botoes.iter().find(|b| b.alvo == Alvo::Setinha).map(|b| r.left + (b.rc.left + b.rc.right) / 2).unwrap_or(r.right);
                let est = bandeja::Estilo { fundo: cor(&a.cfg.cor_fundo, 0x101010), destaque: a.destaque(), texto: cor(&a.cfg.cor_texto, 0xffffff),
                                            win11: a.cfg.estilo == "win11", fixos: a.cfg.bandeja_fixos.clone() };
                (r, cx, a.escala, est)
            }) {
                bandeja::alternar(&barra, cx, esc, est);
            }
        }
    }
    redesenhar(hwnd);
}

pub(crate) fn clique_direito(hwnd: HWND, alvo: Option<Alvo>) {
    use contexto::Item as I;
    match alvo {
        Some(Alvo::Tray(i)) => {
            // o menu é o do próprio app (igual ao Windows); Shift + botão direito = menu da barra
            let k = com_app(|a| a.cfg.bandeja_fixos.get(i).cloned()).flatten().unwrap_or_default();
            let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
            if !shift {
                bandeja::clicar_chave(&k, true);
                return;
            }
            if mostrar_menu(hwnd, vec![I::novo(1, "Mover para a setinha", "\u{E70E}")]) == 1 {
                com_app(|a| a.mudar(|c| c.bandeja_fixos.retain(|x| *x != k)));
            }
        }
        Some(Alvo::Janela(h)) => {
            let (exe, pid) = caminho_do_processo(h);
            let (fixado, mesmas) = com_app(|a| (a.cfg.fixados.iter().any(|f| f.eq_ignore_ascii_case(&exe)),
                                                 a.janelas.iter().filter(|j| j.exe.eq_ignore_ascii_case(&exe)).count())).unwrap_or((false, 1));
            let (min, max) = unsafe { (IsIconic(h) != 0, IsZoomed(h) != 0) };
            let nome = nome_do_exe(&exe);
            let mut v = vec![
                I::novo(10, &format!("Abrir outra janela de {nome}"), "\u{E710}"),
                I::novo(1, if fixado { "Desafixar da barra" } else { "Fixar na barra" }, if fixado { "\u{E77A}" } else { "\u{E718}" }),
                I::novo(11, "Abrir o local do arquivo", "\u{E838}"),
                I::separador(),
            ];
            if min { v.push(I::novo(12, "Restaurar", "\u{E923}")); } else { v.push(I::novo(13, "Minimizar", "\u{E921}")); }
            v.push(I::novo(14, if max { "Restaurar tamanho" } else { "Maximizar" }, if max { "\u{E923}" } else { "\u{E922}" }));
            v.push(I::separador());
            v.push(I::novo(15, &format!("Não mostrar {nome} na barra"), "\u{ED1A}"));
            v.push(I::separador());
            v.push(I::novo(2, "Fechar janela", "\u{E8BB}"));
            if mesmas > 1 {
                v.push(I::novo(16, &format!("Fechar as {mesmas} janelas"), "\u{E8BB}"));
            }
            v.push(I::novo(17, "Finalizar tarefa", "\u{E711}").perigoso());
            match mostrar_menu(hwnd, v) {
                1 if !exe.is_empty() => {
                    com_app(|a| a.mudar(|c| if fixado { c.fixados.retain(|f| !f.eq_ignore_ascii_case(&exe)) } else { c.fixados.push(exe.clone()) }));
                }
                2 => unsafe { PostMessageW(h, WM_CLOSE, 0, 0); },
                10 => abrir(&exe),
                11 => abrir_local(&exe),
                12 => unsafe { ShowWindow(h, SW_RESTORE); SetForegroundWindow(h); },
                13 => unsafe { ShowWindow(h, SW_MINIMIZE); },
                14 => unsafe { ShowWindow(h, if max { SW_RESTORE } else { SW_MAXIMIZE }); },
                15 if !exe.is_empty() => { com_app(|a| a.mudar(|c| c.ocultos.push(exe.clone()))); }
                16 => {
                    let hs: Vec<HWND> = com_app(|a| a.janelas.iter().filter(|j| j.exe.eq_ignore_ascii_case(&exe)).map(|j| j.hwnd).collect()).unwrap_or_default();
                    for x in hs { unsafe { PostMessageW(x, WM_CLOSE, 0, 0) }; }
                }
                17 => finalizar_processo(pid),
                _ => {}
            }
        }
        Some(Alvo::Fixado(i)) => {
            let caminho = com_app(|a| a.cfg.fixados.get(i).cloned()).flatten().unwrap_or_default();
            let v = vec![I::novo(1, "Abrir", "\u{E8A7}"), I::novo(3, "Abrir o local do arquivo", "\u{E838}"), I::separador(),
                         I::novo(2, "Desafixar da barra", "\u{E77A}")];
            match mostrar_menu(hwnd, v) {
                1 => abrir(&caminho),
                3 => abrir_local(&caminho),
                2 => { com_app(|a| a.mudar(|c| { if i < c.fixados.len() { c.fixados.remove(i); } })); }
                _ => {}
            }
        }
        Some(Alvo::Orion) => {
            let v = vec![I::novo(1, "Chamar o Mintaka", "\u{E720}"),
                         I::novo(3, "Configurações do Mintaka", "\u{E713}"), I::novo(6, "Reiniciar o Mintaka", "\u{E72C}"), I::separador(),
                         I::marca(4, "Bolinha viva (anima mesmo quieto)", com_app(|a| a.cfg.orb_respirar).unwrap_or(true)),
                         I::novo(5, "Tirar a bolinha da barra", "\u{ED1A}")];
            match mostrar_menu(hwnd, v) {
                1 => clique(hwnd, Alvo::Orion),
                3 => pedir_ao_orion("geral"),
                4 => { com_app(|a| a.mudar(|c| c.orb_respirar = !c.orb_respirar)); }
                5 => { com_app(|a| a.mudar(|c| c.orion_na_barra = false)); }
                6 => pedir_ao_orion("reiniciar"),
                _ => {}
            }
        }
        Some(Alvo::Notif) => {
            let avisos = com_app(|a| a.cfg.notif_avisos).unwrap_or(false);
            let v = vec![I::novo(1, "Limpar todas as notificações", "\u{E74D}"), I::novo(2, "Configurações das notificações", "\u{E713}"), I::separador(),
                         I::marca(3, "Avisos no estilo do Mintaka", avisos), I::novo(4, "Tirar o sino da barra", "\u{ED1A}")];
            match mostrar_menu(hwnd, v) {
                1 => notif::limpar(),
                2 => pedir_ao_orion("barra/notificacoes"),
                3 => { com_app(|a| a.mudar(|c| c.notif_avisos = !avisos)); }
                4 => { com_app(|a| a.mudar(|c| c.mostrar_notificacoes = false)); }
                _ => {}
            }
            redesenhar_barra();
        }
        Some(Alvo::Relogio) => {
            let (seg, data) = com_app(|a| (a.cfg.mostrar_segundos, a.cfg.mostrar_data)).unwrap_or((false, true));
            let v = vec![I::marca(1, "Mostrar os segundos", seg), I::marca(2, "Mostrar a data", data), I::separador(),
                         I::novo(3, "Calendário", "\u{E787}"), I::novo(4, "Ajustar data e hora", "\u{E823}")];
            match mostrar_menu(hwnd, v) {
                1 => { com_app(|a| a.mudar(|c| c.mostrar_segundos = !seg)); }
                2 => { com_app(|a| a.mudar(|c| c.mostrar_data = !data)); }
                3 => abrir_calendario(),
                4 => abrir("ms-settings:dateandtime"),
                _ => {}
            }
        }
        Some(Alvo::Bandeja) | Some(Alvo::Setinha) => {
            let v = vec![I::novo(1, "Mixer de volume", "\u{E767}"), I::novo(2, "Dispositivos de som", "\u{E7F5}"),
                         I::novo(3, "Conexões de rede", "\u{E839}"), I::separador(),
                         I::marca(4, "Mostrar internet, som e bateria", true),
                         I::marca(5, "Mostrar a setinha dos apps em segundo plano", com_app(|a| a.cfg.mostrar_setinha).unwrap_or(true))];
            match mostrar_menu(hwnd, v) {
                1 => abrir("sndvol.exe"),
                2 => abrir("mmsys.cpl"),
                3 => abrir("ncpa.cpl"),
                4 => { com_app(|a| a.mudar(|c| c.mostrar_bandeja = false)); }
                5 => { com_app(|a| a.mudar(|c| c.mostrar_setinha = !c.mostrar_setinha)); }
                _ => {}
            }
        }
        Some(Alvo::Iniciar) => {
            // igual ao Win+X do Windows
            let v = vec![
                I::novo(1, "Aplicativos instalados", "\u{E71D}"), I::novo(2, "Gerenciador de Tarefas", "\u{E9D9}"),
                I::novo(3, "Gerenciador de dispositivos", "\u{E772}"), I::novo(4, "Terminal", "\u{E756}"),
                I::novo(5, "Explorador de Arquivos", "\u{EC50}"), I::novo(6, "Executar", "\u{E7C5}"),
                I::novo(7, "Pesquisar", "\u{E721}"), I::novo(9, "Visão de tarefas", "\u{E7C4}"), I::separador(),
                I::sub("Desligar ou sair", "\u{E7E8}", vec![I::novo(20, "Bloquear", "\u{E72E}"), I::novo(21, "Sair da conta", "\u{F3B1}"),
                       I::separador(), I::novo(22, "Suspender", "\u{E708}"), I::novo(23, "Reiniciar", "\u{E777}"), I::novo(24, "Desligar", "\u{E7E8}")]),
                I::novo(8, "Área de trabalho", "\u{E7F4}"),
            ];
            match mostrar_menu(hwnd, v) {
                1 => abrir("ms-settings:appsfeatures"),
                2 => abrir("taskmgr.exe"),
                3 => abrir("devmgmt.msc"),
                4 => abrir(if std::path::Path::new(&format!("{}\\Microsoft\\WindowsApps\\wt.exe", std::env::var("LOCALAPPDATA").unwrap_or_default())).exists() { "wt.exe" } else { "powershell.exe" }),
                5 => abrir("explorer.exe"),
                6 => apertar(&[VK_LWIN, b'R' as u16]),
                7 => apertar(&[VK_LWIN, b'S' as u16]),
                8 => apertar(&[VK_LWIN, b'D' as u16]),
                9 => alternador::visao(),
                20 => unsafe { windows_sys::Win32::System::Shutdown::LockWorkStation(); },
                21 => abrir_com("shutdown.exe", "/l"),
                22 => abrir_com("rundll32.exe", "powrprof.dll,SetSuspendState 0,1,0"),
                23 => abrir_com("shutdown.exe", "/r /t 0"),
                24 => abrir_com("shutdown.exe", "/s /t 0"),
                _ => {}
            }
        }
        _ => {
            let c = com_app(|a| a.cfg.clone()).unwrap_or_default();
            let ocultos = c.ocultos.clone();
            let parados = memoria::parados();
            let mut v = vec![
                I::sub("Estilo", "\u{E771}", vec![I::marca(30, "Windows 10", c.estilo == "win10" && !c.mostrar_rotulos && !c.flutuante),
                       I::marca(31, "Windows 11", c.estilo == "win11"), I::marca(32, "Clássico (com nomes)", c.estilo == "win10" && c.mostrar_rotulos),
                       I::marca(37, "Dock (com barra em cima)", c.estilo == "dock"), I::separador(),
                       I::marca(38, "GNOME", c.estilo == "gnome"),
                       I::marca(39, "KDE Plasma", c.estilo == "win10" && c.flutuante),
                       I::marca(47, "Minimal", c.estilo == "minimal")]),
                I::sub("Menu Iniciar", "\u{E8FC}", vec![I::marca(70, "Windows 11", c.menu_formato == "win11" || c.menu_formato.is_empty()),
                       I::marca(71, "Windows 10 (lista e blocos)", c.menu_formato == "win10"), I::marca(72, "Só pesquisa", c.menu_formato == "pesquisa"),
                       I::marca(73, "GNOME (tela cheia)", c.menu_formato == "gnome"), I::marca(74, "KDE (categorias)", c.menu_formato == "kde")]),
                I::sub("Posição", "\u{E8A0}", vec![I::marca(33, "Embaixo", c.posicao != "cima"), I::marca(34, "Em cima", c.posicao == "cima")]),
                I::sub("Ícones", "\u{E8A9}", vec![I::marca(35, "Na esquerda", c.alinhamento != "centro"), I::marca(36, "No centro", c.alinhamento == "centro")]),
                I::sub("Aparência", "\u{E790}", vec![
                    I::marca(40, "Barra flutuante", c.flutuante), I::marca(41, "Efeito vidro", c.efeito_vidro),
                    I::marca(42, "Cor de destaque do Windows", c.usar_destaque_windows), I::marca(43, "Mostrar o nome das janelas", c.mostrar_rotulos),
                    I::marca(44, "Animações", c.animacoes), I::marca(45, "Bolinha do Mintaka", c.orion_na_barra),
                    I::marca(46, "Borda fininha", c.linha_topo)]),
                I::separador(),
                I::sub("Organizar janelas", "\u{E8A9}", vec![I::novo(50, "Cascata", "\u{E8A1}"), I::novo(51, "Lado a lado", "\u{E8A0}"),
                       I::novo(52, "Uma embaixo da outra", "\u{E8A4}"), I::novo(53, "Minimizar todas", "\u{E921}")]),
                I::novo(57, "Visão de tarefas", "\u{E7C4}"),
                I::novo(1, "Gerenciador de Tarefas", "\u{E9D9}"),
                itens_memoria(&parados),
                I::novo(54, "Mostrar a área de trabalho", "\u{E7F4}"),
            ];
            if !ocultos.is_empty() {
                let mut sub = vec![];
                for (k, o) in ocultos.iter().enumerate().take(20) {
                    sub.push(I::novo(100 + k, &format!("Mostrar {} de novo", nome_do_exe(o)), "\u{E7B3}"));
                }
                v.push(I::sub("Apps escondidos da barra", "\u{ED1A}", sub));
            }
            v.push(I::separador());
            v.push(I::novo(55, "Todas as configurações da barra", "\u{E713}"));
            v.push(I::novo(56, "Reiniciar o Mintaka", "\u{E72C}"));
            v.push(I::novo(2, if c.substituir_barra_windows { "Mostrar a barra do Windows" } else { "Esconder a barra do Windows" }, "\u{E737}"));
            v.push(I::novo(3, "Fechar a barra do Mintaka", "\u{E8BB}").perigoso());
            let r = mostrar_menu(hwnd, v);
            match r {
                1 => abrir("taskmgr.exe"),
                2 => { com_app(|a| a.mudar(|c| c.substituir_barra_windows = !c.substituir_barra_windows)); }
                3 => {
                    // fechou de propósito: avisa o Orion para não ligar de novo sozinho
                    if let Some(c) = com_app(|a| a.cfg_caminho.with_file_name("barra_fechada.txt")) {
                        let _ = std::fs::write(c, "1");
                    }
                    unsafe { DestroyWindow(hwnd); }
                }
                70..=74 => {
                    let f = ["win11", "win10", "pesquisa", "gnome", "kde"][r - 70];
                    com_app(|a| a.mudar(|c| c.menu_formato = f.into()));
                }
                30 | 31 | 32 | 37 | 38 | 39 | 47 => {
                    let nome = match r { 31 => "win11", 32 => "classico", 37 => "dock", 38 => "gnome", 39 => "kde", 47 => "minimal", _ => "win10" };
                    com_app(|a| { a.usar_preset(nome); a.salvar_config(); a.recarregar_memoria(); a.aplicar_config(); });
                }
                33 => { com_app(|a| a.mudar(|c| c.posicao = "baixo".into())); }
                34 => { com_app(|a| a.mudar(|c| c.posicao = "cima".into())); }
                35 => { com_app(|a| a.mudar(|c| c.alinhamento = "esquerda".into())); }
                36 => { com_app(|a| a.mudar(|c| c.alinhamento = "centro".into())); }
                40 => { com_app(|a| a.mudar(|c| c.flutuante = !c.flutuante)); }
                41 => { com_app(|a| a.mudar(|c| c.efeito_vidro = !c.efeito_vidro)); }
                42 => { com_app(|a| a.mudar(|c| c.usar_destaque_windows = !c.usar_destaque_windows)); }
                43 => { com_app(|a| a.mudar(|c| c.mostrar_rotulos = !c.mostrar_rotulos)); }
                44 => { com_app(|a| a.mudar(|c| c.animacoes = !c.animacoes)); }
                45 => { com_app(|a| a.mudar(|c| c.orion_na_barra = !c.orion_na_barra)); }
                46 => { com_app(|a| a.mudar(|c| c.linha_topo = !c.linha_topo)); }
                50 => unsafe { CascadeWindows(0, 0, std::ptr::null(), 0, std::ptr::null()); },
                51 => unsafe { TileWindows(0, MDITILE_VERTICAL, std::ptr::null(), 0, std::ptr::null()); },
                52 => unsafe { TileWindows(0, MDITILE_HORIZONTAL, std::ptr::null(), 0, std::ptr::null()); },
                53 => apertar(&[VK_LWIN, b'M' as u16]),
                54 => apertar(&[VK_LWIN, b'D' as u16]),
                80 | 81 | 130..=139 => acao_memoria(hwnd, r, &parados),
                55 => pedir_ao_orion("barra"),
                56 => pedir_ao_orion("reiniciar"),
                57 => alternador::visao(),
                k if (100..120).contains(&k) => { com_app(|a| a.mudar(|c| { if k - 100 < c.ocultos.len() { c.ocultos.remove(k - 100); } })); }
                _ => {}
            }
        }
    }
    redesenhar(hwnd);
}

pub(crate) fn abrir_com(exe: &str, args: &str) {
    let (e, a) = (w(exe), w(args));
    unsafe { ShellExecuteW(0, w("open").as_ptr(), e.as_ptr(), a.as_ptr(), std::ptr::null(), SW_HIDE) };
}
