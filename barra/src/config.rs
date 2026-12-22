//! Configuração da barra (barra.json): estrutura, cores, estilos prontos, ler/salvar.
use super::*;

// ---------------------------------------------------------------- configuração
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub estilo: String,            // "win10", "win11", "dock", "gnome" (dock + barra de cima) ou "minimal" (só o dock)
    pub posicao: String,           // "baixo" ou "cima"
    pub altura: i32,               // em pixels a 100% de escala
    pub alinhamento: String,       // "esquerda" ou "centro"
    pub mostrar_rotulos: bool,     // nome da janela ao lado do ícone (estilo Win 10 clássico)
    pub largura_botao: i32,        // largura dos botões com rótulo
    pub tamanho_icone: i32,
    pub cantos: i32,               // arredondamento dos botões (0 = reto)
    pub cor_fundo: String,
    pub cor_botao_hover: String,
    pub cor_botao_ativo: String,
    pub cor_destaque: String,
    pub cor_texto: String,
    pub opacidade: u8,             // 0-255: só o fundo da barra (ícones e textos continuam sólidos)
    pub botao_iniciar: bool,
    pub orion_na_barra: bool,
    pub mostrar_relogio: bool,
    pub mostrar_data: bool,
    pub mostrar_segundos: bool,
    pub mostrar_area_de_trabalho: bool,
    pub substituir_barra_windows: bool,
    pub atalho_orion: String,      // mesmo atalho de chamar o Orion (o clique na bolinha usa ele)
    pub fixados: Vec<String>,      // caminhos de programas fixados
    pub mostrar_bandeja: bool,     // ícones de internet, som e bateria (abrem as configurações rápidas)
    pub animacoes: bool,
    pub menu_ativo: bool,          // o botão Iniciar abre o menu do Orion (senão abre o do Windows)
    pub menu_tecla_windows: bool,  // a tecla Windows sozinha abre o menu do Orion
    pub menu_posicao: String,      // "barra" (em cima do botão) ou "centro"
    pub menu_largura: i32,
    pub menu_altura: i32,
    pub menu_colunas: i32,
    pub menu_mostrar_todos: bool,
    pub menu_fixados: Vec<String>,
    pub usar_destaque_windows: bool, // cor de destaque = a do Windows
    pub efeito_vidro: bool,        // desfoca o que está atrás da barra (fica bonito com transparência)
    pub flutuante: bool,           // barra solta das bordas, com cantos arredondados
    pub margem: i32,
    pub cantos_barra: i32,
    pub linha_topo: bool,          // linha fininha de borda
    pub indicador: String,         // "linha" ou "ponto" (app aberto)
    pub mostrar_setinha: bool,     // setinha dos apps em segundo plano
    pub velocidade_animacao: f32,  // 0.5 = devagar, 2 = rápido
    pub orb_tamanho: i32,
    pub orb_respirar: bool,        // a bolinha "respira" mesmo com o Orion quieto
    pub ocultos: Vec<String>,      // programas que não aparecem na barra (ex.: Raycast, que fica em segundo plano)
    pub bandeja_fixos: Vec<String>, // ícones de apps em segundo plano que ficam direto na barra
    pub clique_meio_fecha: bool,   // botão do meio (rodinha) numa janela da barra fecha ela
    pub relogio_12h: bool,         // 3:45 PM em vez de 15:45
    pub mostrar_dia_semana: bool,  // "ter., 08/12/2026"
    pub ocultar_tela_cheia: bool,  // some quando um vídeo/jogo fica em tela cheia
    pub rodinha_troca_janela: bool, // rodinha em cima dos apps da barra troca de janela
    pub menu_cantos: i32,          // arredondamento do Iniciar
    pub menu_opacidade: u8,        // 0-255: fundo do Iniciar
    pub menu_pesquisa_web: bool,   // "Pesquisar na web" no fim da pesquisa do Iniciar
    pub menu_formato: String,      // "win11", "win10", "pesquisa" (Spotlight), "gnome" (tela cheia) ou "kde" (categorias)
    pub menu_buscador: String,     // "google", "bing", "duckduckgo", "brave", "ecosia" ou "youtube"
    pub menu_pesquisa_config: bool, // a pesquisa acha configurações do Windows e do Orion
    pub menu_mostrar_recentes: bool, // apps abertos pelo Iniciar por último
    pub menu_recentes: Vec<String>,
    pub busca_arquivos: bool,      // a pesquisa do Iniciar acha arquivos e pastas
    pub busca_pastas: Vec<String>, // onde procurar: caminho ou "shell:Desktop"... (igual a orion_barra.PADRAO)
    pub busca_subpastas: bool,     // entra nas subpastas
    pub busca_niveis: u32,         // quantos níveis de subpasta (1 a 3)
    pub busca_aprender: bool,      // o que você mais abre aparece primeiro (dados/iniciar_usos.json, só neste PC)
    pub mostrar_notificacoes: bool, // sino com contador e menu das notificações
    pub musica: bool,              // plugin Música: o que está tocando, com voltar, tocar/pausar e passar
    pub notif_avisos: bool,        // avisos no tema do Orion no lugar dos do Windows (cala os dele enquanto a barra vive)
    pub notif_som: bool,           // som do Windows quando sai um aviso do Mintaka
    pub memoria_auto: bool,        // limpa a memória sozinho quando passa do limite
    pub memoria_limite: i32,       // em %
    pub memoria_intervalo: i32,    // minutos, no mínimo, entre uma limpeza automática e outra
    pub memoria_avisar: bool,      // mostra um aviso quando a automática libera memória
    pub mac_ampliar: bool,        // estilo Dock: os ícones do dock crescem embaixo do mouse
    pub mac_ampliacao: f32,        // quanto crescem (1.2 a 2.2)
    pub dock_ocultar: bool,
    pub dock_lado: String,         // estilo Dock: "baixo", "esquerda" ou "direita"
    pub dock_tela_toda: bool,      // o fundo do dock vai de uma ponta à outra da tela
    pub dock_sem_topo: bool,       // só o dock, sem a barra de cima
    pub monitores: String,         // barra/dock: "principal" ou "todos"
    pub topo_monitores: String,
    pub apps_por_monitor: bool,    // em todos os monitores: cada barra mostra só os apps abertos nela    // barra de cima do estilo Dock: "principal", "todos" ou "nenhum"       // estilo Dock: sem a barra de cima (só o dock)      // estilo Dock: o fundo do dock vai de uma ponta à outra da tela        // estilo Dock: o dock some e volta quando o mouse encosta embaixo
    pub topo_altura: i32,          // estilo Dock: altura da barra de cima
    pub topo_mostrar_app: bool,    // estilo Dock: nome do app em foco na barra de cima
    pub topo_monitor: Vec<String>, // estilo Dock: uso do sistema na barra de cima ("cpu", "memoria", "gpu", "disco")
    pub fonte: String,             // fonte dos textos da barra (sem ela instalada, usa Segoe UI)
    pub agrupar: bool,             // um botão por app (sem os nomes ao lado); várias janelas abrem as miniaturas
    pub alt_tab: bool,             // Alt+Tab do Mintaka
    pub win_tab: bool,             // Win+Tab (visão de tarefas) do Mintaka
    pub monitor_painel: bool,      // clique no monitor: painel com gráficos (true) ou menu simples
}

impl Default for Config {
    fn default() -> Self {
        Config {
            estilo: "win10".into(),
            posicao: "baixo".into(),
            altura: 40,
            alinhamento: "esquerda".into(),
            mostrar_rotulos: false,
            largura_botao: 170,
            tamanho_icone: 24,
            cantos: 0,
            cor_fundo: "#101010".into(),
            cor_botao_hover: "#2b2b2b".into(),
            cor_botao_ativo: "#333333".into(),
            cor_destaque: "#60cdff".into(),
            cor_texto: "#ffffff".into(),
            opacidade: 255,
            botao_iniciar: true,
            orion_na_barra: true,
            mostrar_relogio: true,
            mostrar_data: true,
            mostrar_segundos: false,
            mostrar_area_de_trabalho: true,
            substituir_barra_windows: true,
            atalho_orion: "ctrl+alt+o".into(),
            fixados: vec![],
            mostrar_bandeja: true,
            animacoes: true,
            menu_ativo: true,
            menu_tecla_windows: true,
            menu_posicao: "barra".into(),
            menu_largura: 640,
            menu_altura: 700,
            menu_colunas: 6,
            menu_mostrar_todos: true,
            menu_fixados: vec![],
            usar_destaque_windows: false,
            efeito_vidro: false,
            flutuante: false,
            margem: 8,
            cantos_barra: 10,
            linha_topo: true,
            indicador: "linha".into(),
            mostrar_setinha: true,
            velocidade_animacao: 1.0,
            orb_tamanho: 30,
            orb_respirar: true,
            ocultos: vec![],
            bandeja_fixos: vec![],
            clique_meio_fecha: true,
            relogio_12h: false,
            mostrar_dia_semana: false,
            ocultar_tela_cheia: true,
            rodinha_troca_janela: false,
            menu_cantos: 10,
            menu_opacidade: 251,
            menu_pesquisa_web: true,
            menu_formato: "win11".into(),
            menu_buscador: "google".into(),
            menu_pesquisa_config: true,
            menu_mostrar_recentes: false,
            menu_recentes: vec![],
            busca_arquivos: true,
            busca_pastas: ["Desktop", "Personal", "Downloads", "My Pictures", "My Music", "My Video"].iter().map(|p| format!("shell:{p}")).collect(),
            busca_subpastas: true,
            busca_niveis: 3,
            busca_aprender: true,
            mostrar_notificacoes: true,
            notif_avisos: false,
            notif_som: true,
            memoria_auto: false,
            memoria_limite: 80,
            memoria_intervalo: 10,
            memoria_avisar: false,
            musica: false,
            mac_ampliar: true,
            mac_ampliacao: 1.6,
            dock_ocultar: false,
            dock_lado: "baixo".into(),
            dock_tela_toda: false,
            dock_sem_topo: false,
            monitores: "principal".into(),
            topo_monitores: "principal".into(),
            apps_por_monitor: false,
            topo_altura: 28,
            topo_mostrar_app: true,
            topo_monitor: vec![],
            fonte: "JetBrains Mono".into(),
            agrupar: true,
            alt_tab: true,
            win_tab: true,
            monitor_painel: true,
        }
    }
}

pub(crate) fn cor(hex: &str, padrao: u32) -> u32 {
    let h = hex.trim_start_matches('#');
    if h.len() != 6 {
        return padrao;
    }
    match u32::from_str_radix(h, 16) {
        Ok(v) => ((v >> 16) & 0xff) | (v & 0xff00) | ((v & 0xff) << 16), // RRGGBB -> COLORREF (BGR)
        Err(_) => padrao,
    }
}

pub(crate) fn rgb(c: u32) -> (f32, f32, f32) {
    ((c & 0xff) as f32, ((c >> 8) & 0xff) as f32, ((c >> 16) & 0xff) as f32)
}

impl App {
    /// Os mesmos estilos da barra das Configurações do Orion (orion_barra.PRESETS).
    /// Só mexe na barra: o menu Iniciar é escolhido à parte.
    pub(crate) fn usar_preset(&mut self, nome: &str) {
        let c = &mut self.cfg;
        // o que todo estilo define (senão sobra coisa do estilo anterior: cantos, pontinho, flutuante...)
        let base = |c: &mut Config, estilo: &str, alinh: &str, altura: i32, icone: i32, cantos: i32, fundo: &str, hover: &str, ativo: &str| {
            c.estilo = estilo.into(); c.alinhamento = alinh.into(); c.altura = altura; c.tamanho_icone = icone;
            c.cantos = cantos; c.cor_fundo = fundo.into(); c.cor_botao_hover = hover.into(); c.cor_botao_ativo = ativo.into();
            c.mostrar_rotulos = false; c.posicao = "baixo".into(); c.flutuante = false; c.indicador = "linha".into();
            c.dock_sem_topo = false; c.dock_lado = "baixo".into(); c.opacidade = 255;
        };
        match nome {
            "win11" => {
                base(c, "win11", "centro", 48, 24, 4, "#1c1c1c", "#2d2d2d", "#2d2d2d");
                c.linha_topo = true;
            }
            "classico" => {
                base(c, "win10", "esquerda", 40, 20, 0, "#101010", "#2b2b2b", "#383838");
                c.mostrar_rotulos = true; c.linha_topo = false;
            }
            "dock" | "mac" => {
                base(c, "dock", "centro", 58, 40, 8, "#1e1f26", "#2e2f38", "#2e2f38");
                c.cantos_barra = 18; c.margem = 6; c.opacidade = 210; c.indicador = "ponto".into(); c.linha_topo = true;
                c.mac_ampliar = true;
            }
            "gnome" => {
                // GNOME: barra preta em cima (Atividades, relógio no meio, bandeja) + dock embaixo, sem ampliar
                base(c, "gnome", "centro", 56, 36, 10, "#141414", "#3a3a3a", "#3a3a3a");
                c.cantos_barra = 16; c.margem = 6; c.opacidade = 235; c.indicador = "ponto".into(); c.linha_topo = false;
                c.mac_ampliar = false; c.topo_altura = 28;
            }
            "kde" => {
                // KDE Plasma: painel flutuante embaixo
                base(c, "win10", "esquerda", 44, 24, 6, "#1b1e24", "#2c313a", "#323844");
                c.flutuante = true; c.margem = 6; c.cantos_barra = 10; c.linha_topo = true;
            }
            "minimal" => {
                // Minimal: só uma pílula pequena no meio, do tamanho dos ícones
                base(c, "minimal", "centro", 48, 26, 8, "#161616", "#262626", "#2e2e2e");
                c.cantos_barra = 14; c.margem = 10; c.opacidade = 235; c.indicador = "ponto".into(); c.linha_topo = true;
                c.mac_ampliar = false;
            }
            _ => {
                // Windows 10: barra reta, colada na borda, com a linha embaixo dos apps abertos
                base(c, "win10", "esquerda", 40, 24, 0, "#101010", "#2b2b2b", "#333333");
                c.linha_topo = false;
            }
        }
    }

    pub(crate) fn aplicar_preset(&mut self) {
        // o preset só preenche o que não foi mudado à mão (o Orion grava o preset escolhido com tudo junto)
        if self.cfg.estilo == "win11" && self.cfg.alinhamento.is_empty() {
            self.cfg.alinhamento = "centro".into();
        }
    }
}

impl App {
    pub(crate) fn ler_config(&mut self) -> bool {
        let mt = std::fs::metadata(&self.cfg_caminho).and_then(|m| m.modified()).ok();
        if mt.is_some() && mt == self.cfg_mtime {
            return false;
        }
        self.cfg_mtime = mt;
        if let Ok(txt) = std::fs::read_to_string(&self.cfg_caminho) {
            if let Ok(mut c) = serde_json::from_str::<Config>(&txt) {
                if c.estilo == "mac" {
                    c.estilo = "dock".into(); // nome antigo do estilo Dock
                }
                self.cru = c.clone();
                self.cfg = c;
                self.aplicar_preset();
                self.ajustar_modo();
                return true;
            }
        }
        false
    }

    /// Aplica tudo depois de mudar a configuração (pelo arquivo ou pelo menu do botão direito).
    pub(crate) fn aplicar_config(&mut self) {
        // gancho do teclado, bandeja e barra do Windows: só a barra do monitor principal cuida
        if !extra() {
            self.ligar_gancho();
        }
        self.cuidar_topo();
        self.cuidar_monitores();
        self.ligar_notificacoes();
        musica::ligar(self.hwnd, self.tem_musica());
        monitor::ligar(self.monitor_ligado());
        memoria::automatica(self.hwnd, &self.cfg);
        if !self.dock_mostrar && !self.cfg.dock_ocultar {
            self.dock_mostrar = true;
        }
        if self.cfg.mostrar_setinha && !extra() { bandeja::iniciar(redesenhar_barra) } else { bandeja::parar() }
        unsafe { SetTimer(self.hwnd, T_ORB, 50, None) };
        if extra() {
        } else if self.cfg.substituir_barra_windows {
            self.esconder_windows();
        } else {
            self.devolver_windows();
        }
        self.criar_fontes();
        self.posicionar();
        self.atualizar_janelas();
        self.montar();
    }

    /// Mudança feita pelo menu: salva, aplica e redesenha.
    pub(crate) fn mudar(&mut self, f: impl FnOnce(&mut Config)) {
        f(&mut self.cfg);
        self.salvar_config();
        self.recarregar_memoria();
        self.aplicar_config();
    }

    pub(crate) fn estilo_menu(&self) -> contexto::Estilo {
        contexto::Estilo { fundo: cor(&self.cfg.cor_fundo, 0x101010), destaque: self.destaque(), texto: cor(&self.cfg.cor_texto, 0xffffff), esc: self.escala }
    }

    pub(crate) fn salvar_config(&mut self) {
        // o que o estilo Dock troca só vale enquanto ele está ligado: no arquivo fica o que você escolheu
        let mut c = self.cfg.clone();
        let r = &self.cru;
        if topo() {
            c.posicao = r.posicao.clone(); c.flutuante = r.flutuante; c.altura = r.altura; c.orion_na_barra = r.orion_na_barra;
            c.botao_iniciar = r.botao_iniciar; c.alinhamento = r.alinhamento.clone(); c.mostrar_rotulos = r.mostrar_rotulos;
            c.substituir_barra_windows = r.substituir_barra_windows; c.mostrar_area_de_trabalho = r.mostrar_area_de_trabalho;
            c.menu_posicao = r.menu_posicao.clone(); c.menu_formato = r.menu_formato.clone(); c.menu_tecla_windows = r.menu_tecla_windows;
        } else if dock::estilo_e_dock(&c.estilo) && dock::estilo_e_dock(&r.estilo) {
            c.posicao = r.posicao.clone(); c.flutuante = r.flutuante; c.alinhamento = r.alinhamento.clone();
            c.mostrar_rotulos = r.mostrar_rotulos; c.mostrar_relogio = r.mostrar_relogio; c.mostrar_bandeja = r.mostrar_bandeja;
            c.mostrar_setinha = r.mostrar_setinha; c.mostrar_area_de_trabalho = r.mostrar_area_de_trabalho;
            c.menu_tecla_windows = r.menu_tecla_windows; c.efeito_vidro = r.efeito_vidro; c.menu_posicao = r.menu_posicao.clone();
            c.menu_formato = r.menu_formato.clone();
        }
        if let Ok(txt) = serde_json::to_string_pretty(&c) {
            let _ = std::fs::write(&self.cfg_caminho, txt);
            self.cfg_mtime = std::fs::metadata(&self.cfg_caminho).and_then(|m| m.modified()).ok();
        }
        self.cru = c;
    }
}
