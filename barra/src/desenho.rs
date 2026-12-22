//! Desenho da barra: renderizar, bolinha do Orion, cores, vidro, ícones de status.
use super::*;

impl App {
    // ---------------------------------------------------------------- desenho
    /// Desenha a barra inteira (tudo suavizado) e entrega para a janela.
    pub(crate) fn renderizar(&mut self) {
        if self.escondida_tela_cheia {
            return;
        }
        if !self.dock() {
            self.vidro_dock(None);
        }
        if self.dock() {
            self.renderizar_dock();
            return;
        }
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(self.hwnd, &mut rc) };
        let (larg, alt) = (rc.right.max(1), rc.bottom.max(1));
        let mut t = match self.tela.take() {
            Some(t) if t.w == larg && t.h == alt => t,
            _ => tela::Tela::nova(larg, alt),
        };
        t.limpar();
        let fundo = cor(&self.cfg.cor_fundo, 0x101010);
        let destaque = self.destaque();
        let texto = cor(&self.cfg.cor_texto, 0xffffff);
        let hover_c = cor(&self.cfg.cor_botao_hover, 0x2b2b2b);
        let ativo_c = cor(&self.cfg.cor_botao_ativo, 0x333333);
        let win11 = self.cfg.estilo == "win11";
        let em_cima = self.cfg.posicao == "cima";
        let opac = (self.cfg.opacidade as f32 / 255.0).max(0.004); // nunca 0: senão o clique "atravessa"
        let raio_barra = if self.cfg.flutuante { self.px(self.cfg.cantos_barra.clamp(0, 24)) as f32 } else { 0.0 };
        let (lf, af) = (larg as f32, alt as f32);
        // fundo: só ele fica transparente
        t.caixa(0.0, 0.0, lf, af, raio_barra, fundo, opac);
        if self.cfg.linha_topo {
            let borda = misturar(fundo, 0xffffff, 0.16);
            if self.cfg.flutuante {
                t.contorno(0.0, 0.0, lf, af, raio_barra, borda, 0.8);
            } else {
                let y = if em_cima { af - 1.0 } else { 0.0 };
                t.caixa(0.0, y, lf, y + 1.0, 0.0, borda, 0.7);
            }
        }
        let cantos = self.px(self.cfg.cantos.clamp(0, 16).max(if win11 { 4 } else { 0 })) as f32;
        let tam_base = self.px(self.cfg.tamanho_icone.clamp(16, 40));
        let arrastado = self.arrasto.as_ref().filter(|a| a.ativo).map(|a| (a.chave.clone(), a.x - a.ofs));
        let ordem: Vec<usize> = {
            let mut o: Vec<usize> = (0..self.botoes.len()).collect();
            if let Some((k, _)) = &arrastado {
                o.sort_by_key(|&i| (self.botoes[i].chave == *k) as u8);
            }
            o
        };
        self.orb_fundo = None;
        for i in ordem {
            let (chave, alvo, br, icone, ativo, aberto) = {
                let b = &self.botoes[i];
                (b.chave.clone(), b.alvo, b.rc, b.icone, b.ativo, b.aberto)
            };
            let a = self.anim.get(&chave).copied().unwrap_or(Anim { x: br.left as f32, larg: (br.right - br.left) as f32, hover: 0.0, ativo: 0.0, aparecer: 1.0, press: 0.0, zoom: 1.0 });
            let sendo_arrastado = arrastado.as_ref().map(|(k, _)| *k == chave).unwrap_or(false);
            let x0 = if sendo_arrastado { arrastado.as_ref().unwrap().1 as f32 } else { a.x };
            let x1 = x0 + a.larg;
            let sobe = (1.0 - a.aparecer) * af * 0.7;
            let some = a.aparecer.clamp(0.0, 1.0); // app novo aparece (sobe + fade)
            let margem = if win11 { self.px(4) as f32 } else { self.px(1) as f32 };
            let (cx0, cy0, cx1, cy1) = (x0 + margem, margem + sobe, x1 - margem, af - margem + sobe);
            let fundo_botao = |t: &mut tela::Tela| {
                let mut c = fundo;
                let mut forca: f32 = 0.0;
                if a.ativo > 0.0 {
                    c = ativo_c;
                    forca = a.ativo * 0.9;
                }
                if a.hover > 0.0 {
                    c = misturar(c, hover_c, if forca > 0.0 { a.hover } else { 1.0 });
                    forca = forca.max(a.hover * 0.9);
                }
                if forca > 0.01 {
                    t.caixa(cx0, cy0, cx1, cy1, cantos, c, forca);
                    if win11 {
                        // brilho fininho na borda de cima (como o Windows 11)
                        t.contorno(cx0, cy0, cx1, cy1, cantos, 0xffffff, 0.05 * forca);
                    }
                }
            };
            let encolhe = 1.0 - 0.12 * a.press;
            match alvo {
                Alvo::Iniciar if topo() && self.gnome() => {
                    // GNOME: "Atividades" (abre o Iniciar em tela cheia)
                    let f = a.hover.max(if menu::aberto() { 1.0 } else { 0.0 });
                    if f > 0.01 {
                        let r = (af - self.px(8) as f32) / 2.0;
                        t.caixa(x0 + self.px(4) as f32, self.px(4) as f32, x1 - self.px(4) as f32, af - self.px(4) as f32, r, hover_c, f * 0.9);
                    }
                    let rr = RECT { left: x0 as i32, top: 0, right: x1 as i32, bottom: alt };
                    t.texto("Atividades", self.fonte_titulo, rr, 1, texto, 1.0);
                }
                Alvo::Iniciar if topo() => {
                    // barra de cima: o botão é a foto da conta (abre o menu do perfil)
                    fundo_botao(&mut t);
                    let tam = (self.px(20) as f32 * encolhe).round() as i32;
                    perfil::desenhar(&mut t, (x0 + x1) / 2.0, af / 2.0, tam, fundo, texto, destaque, self.fonte_peq);
                    t.contorno((x0 + x1) / 2.0 - tam as f32 / 2.0, af / 2.0 - tam as f32 / 2.0, (x0 + x1) / 2.0 + tam as f32 / 2.0,
                               af / 2.0 + tam as f32 / 2.0, tam as f32 / 2.0, misturar(destaque, texto, 0.3), 0.35 + 0.5 * a.hover);
                }
                Alvo::Iniciar => {
                    fundo_botao(&mut t);
                    let tam = self.px(if win11 { 18 } else { 16 }) as f32 * encolhe;
                    let (mx, my) = ((x0 + x1) / 2.0, af / 2.0 + sobe);
                    let q = (tam - self.px(2) as f32) / 2.0;
                    let gap = self.px(2) as f32;
                    let c = if win11 { misturar(destaque, 0xffffff, 0.15) } else { misturar(texto, destaque, a.hover) };
                    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                        let px0 = mx - tam / 2.0 + dx * (q + gap);
                        let py0 = my - tam / 2.0 + dy * (q + gap);
                        // Win 11: cada quadradinho com um degradê leve (de cima pra baixo)
                        let c2 = if win11 { misturar(c, destaque, dy * 0.5) } else { c };
                        t.caixa(px0, py0, px0 + q, py0 + q, if win11 { self.px(1) as f32 } else { 0.0 }, c2, 1.0);
                    }
                }
                Alvo::Orion => {
                    // guarda o que tem atrás da bolinha: nos quadros seguintes só ela é redesenhada
                    let lado = self.px(self.cfg.orb_tamanho.clamp(18, 44)).min(alt) + self.px(8);
                    let r = RECT { left: ((x0 + x1) / 2.0) as i32 - lado / 2, top: (alt - lado) / 2, right: ((x0 + x1) / 2.0) as i32 + lado / 2, bottom: (alt + lado) / 2 };
                    let copia = copiar_area(&mut t, &r);
                    let tam_orb = self.px(self.cfg.orb_tamanho.clamp(18, 44)).min(t.h) as f32;
                    self.orb_fundo = Some((r, copia, af / 2.0, tam_orb));
                    self.pintar_orb(&mut t, (x0 + x1) / 2.0, af / 2.0, a.hover);
                }
                Alvo::Janela(_) | Alvo::Fixado(_) => {
                    if sendo_arrastado {
                        // sombra embaixo de quem está sendo arrastado
                        t.caixa(cx0 + 1.0, cy0 + 3.0, cx1 + 1.0, cy1 + 3.0, cantos + 2.0, 0x000000, 0.25);
                        t.caixa(cx0, cy0, cx1, cy1, cantos, misturar(hover_c, 0xffffff, 0.08), 1.0);
                    } else {
                        fundo_botao(&mut t);
                    }
                    let com_rotulo = self.cfg.mostrar_rotulos && matches!(alvo, Alvo::Janela(_));
                    let tam = ((tam_base as f32) * encolhe).round() as i32;
                    let ix = if com_rotulo { x0 as i32 + self.px(10) } else { ((x0 + x1) as i32 - tam) / 2 };
                    let iy = (alt - tam) / 2 + sobe as i32;
                    match tela::icone(icone, tam) {
                        Some(img) => t.imagem(&img, tam, tam, ix, iy, some),
                        None => t.caixa(ix as f32, iy as f32, (ix + tam) as f32, (iy + tam) as f32, self.px(4) as f32, misturar(fundo, texto, 0.25), some),
                    }
                    if com_rotulo {
                        let rr = RECT { left: ix + tam + self.px(8), top: sobe as i32, right: x1 as i32 - self.px(8), bottom: alt + sobe as i32 };
                        t.texto(&self.botoes[i].rotulo, self.fonte, rr, 0, texto, some);
                    }
                    // marquinha de app aberto: cresce quando o app está em foco
                    if aberto && !sendo_arrastado {
                        let lh = self.px(if win11 { 3 } else { 2 }) as f32;
                        let ponto = self.cfg.indicador == "ponto";
                        // Windows 10: linha reta embaixo do botão inteiro (um pouco mais curta com o app fora de foco)
                        let (pequeno, grande) = if ponto { (lh * 1.6, lh * 1.6 + self.px(8) as f32) }
                                                else if win11 { (self.px(6) as f32, self.px(16) as f32) }
                                                else { let l = x1 - x0 - self.px(2) as f32; (l - self.px(8) as f32, l) };
                        let lw = pequeno + (grande - pequeno) * a.ativo.max(a.hover * 0.4);
                        let altura_ind = if ponto { lh * 1.6 } else { lh };
                        let lx = (x0 + x1 - lw) / 2.0;
                        let folga = if win11 || ponto { self.px(2) as f32 } else { 0.0 };
                        let ly = if em_cima { folga } else { af - altura_ind - folga };
                        let c = if !win11 && !ponto { destaque }
                                else { misturar(misturar(texto, fundo, 0.45), destaque, a.ativo.max(if win11 { 0.0 } else { 0.6 })) };
                        t.caixa(lx, ly, lx + lw, ly + altura_ind, if win11 || ponto { altura_ind / 2.0 } else { 0.0 }, c, 1.0);
                        if self.botoes[i].grupo.len() > 1 {
                            // várias janelas: mais um pontinho ao lado (no Windows 10, a linha ganha um corte)
                            let v = self.px(2) as f32;
                            if win11 || ponto {
                                t.caixa(lx + lw + v, ly, lx + lw + v + altura_ind, ly + altura_ind, altura_ind / 2.0, c, 1.0);
                            } else {
                                t.caixa(lx + lw - v * 4.0, ly, lx + lw - v * 3.0, ly + altura_ind, 0.0, fundo, 1.0);
                            }
                        }
                    }
                }
                Alvo::Tray(_) => {
                    let f = a.hover;
                    if f > 0.01 || sendo_arrastado {
                        t.caixa(cx0, cy0, cx1, cy1, cantos.max(self.px(4) as f32), hover_c, if sendo_arrastado { 1.0 } else { f * 0.9 });
                    }
                    let tam = (self.px(16) as f32 * encolhe).round() as i32;
                    if let Some(img) = tela::icone(icone, tam) {
                        // arrastando para fora da barra: fica meio transparente (vai sair)
                        let sai = sendo_arrastado && self.arrasto_fora;
                        t.imagem(&img, tam, tam, ((x0 + x1) as i32 - tam) / 2, (alt - tam) / 2, if sai { 0.4 } else { 1.0 });
                    }
                }
                Alvo::Bandeja | Alvo::Setinha | Alvo::Relogio => {
                    let f = a.hover.max(if ativo { 1.0 } else { 0.0 });
                    if f > 0.01 {
                        t.caixa(cx0, cy0, cx1, cy1, cantos.max(self.px(4) as f32), hover_c, f * 0.9);
                    }
                    let rint = RECT { left: x0 as i32, top: 0, right: x1 as i32, bottom: alt };
                    if alvo == Alvo::Bandeja {
                        let n = if self.bat.is_some() { 3 } else { 2 };
                        let passo = self.px(24);
                        let x_ini = (rint.left + rint.right - passo * n) / 2;
                        let mut glifos = vec![painel_icone_rede(&self.rede), painel_icone_volume(self.vol.0, self.vol.1)];
                        if let Some((pct, carregando)) = self.bat {
                            glifos.push(icone_bateria(pct, carregando));
                        }
                        for (k, g) in glifos.iter().enumerate() {
                            let r = RECT { left: x_ini + k as i32 * passo, top: 0, right: x_ini + (k as i32 + 1) * passo, bottom: alt };
                            t.texto(g, self.fonte_icones, r, 1, texto, 1.0);
                        }
                        if self.rede.sem_internet() {
                            self.sinal_alerta(&mut t, x_ini + passo - self.px(5), alt / 2 + self.px(4), fundo);
                        }
                    } else if alvo == Alvo::Setinha {
                        // aberta, a setinha vira para o outro lado
                        let pra_cima = em_cima == ativo;
                        t.texto(if pra_cima { "\u{E70E}" } else { "\u{E70D}" }, self.fonte_peq_icones(), rint, 1, texto, 1.0);
                    } else {
                        let rel = self.texto_relogio();
                        let mut partes = rel.split('|');
                        let hora = partes.next().unwrap_or("").to_string();
                        let data = partes.next().unwrap_or("").to_string();
                        if topo() {
                            self.chip(&mut t, x0, x1, af, fundo);
                            t.texto(&self.texto_relogio_linha(), self.fonte, rint, 1, texto, 1.0);
                        } else if self.cfg.mostrar_data && alt >= self.px(34) {
                            let meio = alt / 2;
                            let (_, h1) = tela::medir(&hora, self.fonte_peq);
                            t.texto(&hora, self.fonte_peq, RECT { left: rint.left, top: meio - h1, right: rint.right, bottom: meio + 1 }, 1, texto, 1.0);
                            t.texto(&data, self.fonte_peq, RECT { left: rint.left, top: meio - 1, right: rint.right, bottom: meio + h1 }, 1, texto, 1.0);
                        } else {
                            t.texto(&hora, self.fonte, rint, 1, texto, 1.0);
                        }
                    }
                }
                Alvo::Notif => {
                    let f = a.hover.max(if ativo { 1.0 } else { 0.0 });
                    if f > 0.01 {
                        t.caixa(cx0, cy0, cx1, cy1, cantos.max(self.px(4) as f32), hover_c, f * 0.9);
                    }
                    self.pintar_sino(&mut t, (x0 + x1) / 2.0, af / 2.0, self.px(8) as f32, texto);
                }
                Alvo::Musica(qual) => {
                    self.pintar_musica(&mut t, qual, RECT { left: x0 as i32, top: 0, right: x1 as i32, bottom: alt }, a.hover, a.press, texto, fundo);
                }
                Alvo::Monitor => {
                    if a.hover > 0.01 {
                        t.caixa(cx0, cy0, cx1, cy1, cantos.max(self.px(4) as f32), hover_c, a.hover * 0.9);
                    }
                    let r = RECT { left: x0 as i32, top: 0, right: x1 as i32, bottom: alt };
                    self.chip(&mut t, x0, x1, af, fundo);
                    t.texto(&self.texto_monitor(), self.fonte, r, 1, misturar(texto, fundo, 0.12), 1.0);
                }
                Alvo::Titulo => {
                    let r = RECT { left: x0 as i32 + self.px(8), top: 0, right: x1 as i32, bottom: alt };
                    t.texto(&self.botoes[i].rotulo, self.fonte_titulo, r, 0, texto, 1.0);
                }
                Alvo::AreaDeTrabalho => {
                    let c = misturar(misturar(fundo, texto, 0.3), destaque, a.hover);
                    t.caixa(x0, self.px(8) as f32, x0 + 1.0, af - self.px(8) as f32, 0.0, c, 1.0);
                }
            }
        }
        t.mostrar(self.hwnd, self.pos_janela.0, self.pos_janela.1, 255);
        self.tela = Some(t);
    }

    /// A barra está fora da tela (tela cheia, ou dock recolhido)? Aí não adianta pintar a bolinha.
    pub(crate) fn orb_escondida(&self) -> bool {
        self.escondida_tela_cheia || (self.dock() && self.cfg.dock_ocultar && self.descida > 0.99)
    }

    /// Só a bolinha mudou: devolve o fundo dela e pinta de novo (bem mais leve que redesenhar tudo).
    pub(crate) fn renderizar_orb(&mut self) {
        if self.orb_escondida() {
            return;
        }
        let (Some(mut t), Some((r, copia, cy_orb, tam_orb))) = (self.tela.take(), self.orb_fundo.take()) else {
            self.renderizar();
            return;
        };
        let (r, copia, cy, tam) = (r, copia, cy_orb, tam_orb);
        colar_area(&mut t, &r, &copia);
        let hover = self.anim.get("orion").map(|a| a.hover).unwrap_or(0.0);
        let cx = (r.left + r.right) as f32 / 2.0;
        self.pintar_orb_tam(&mut t, cx, cy, tam * (1.0 + 0.08 * hover));
        // só o quadradinho da bolinha é atualizado na tela (o resto da barra não é mexido)
        t.mostrar_parte(self.hwnd, self.pos_janela.0, self.pos_janela.1, 255, r);
        self.orb_fundo = Some((r, copia, cy, tam));
        self.tela = Some(t);
    }

    /// Barra de cima: fundo em "pílula" bem discreto atrás do relógio e do monitor.
    fn chip(&self, t: &mut tela::Tela, x0: f32, x1: f32, af: f32, fundo: u32) {
        let m = self.px(4) as f32;
        let (y0, y1) = (m, af - m);
        t.caixa(x0 + 2.0, y0, x1 - 2.0, y1, (y1 - y0) / 2.0, misturar(fundo, 0xffffff, 0.10), 0.55);
    }

    /// Sino com o contador no canto: na cor de destaque se chegou algo novo, discreto se já foi visto.
    pub(crate) fn pintar_sino(&self, t: &mut tela::Tela, cx: f32, cy: f32, canto: f32, texto: u32) {
        let l = self.px(24);
        let (ix, iy) = (cx.round() as i32 - l / 2, cy.round() as i32 - l / 2);
        t.texto("\u{EA8F}", self.fonte_icones, RECT { left: ix, top: iy, right: ix + l, bottom: iy + l }, 1, texto, 1.0);
        let (n, novas) = notif::contador();
        if n == 0 {
            return;
        }
        let s = if n > 99 { "99+".to_string() } else { n.to_string() };
        let h = self.px(13);
        let lw = (tela::medir(&s, self.fonte_selo).0 + self.px(6)).max(h);
        let (bx, by) = ((cx + canto) as i32 - lw / 2, ((cy - canto) as i32 - h / 2).max(1));
        let c = if novas { self.destaque() } else { misturar(cor(&self.cfg.cor_fundo, 0x101010), texto, 0.35) };
        t.caixa(bx as f32, by as f32, (bx + lw) as f32, (by + h) as f32, h as f32 / 2.0, c, 1.0);
        let (cr, cg, cb) = rgb(c);
        let letra = if cr * 0.3 + cg * 0.59 + cb * 0.11 > 140.0 { 0x101010 } else { 0xffffff };
        t.texto(&s, self.fonte_selo, RECT { left: bx, top: by, right: bx + lw, bottom: by + h }, 1, letra, 1.0);
    }

    /// Uma peça do widget de música: capa e título, ou um dos botões (apagado se o player não aceita).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pintar_musica(&self, t: &mut tela::Tela, qual: Option<musica::Botao>, r: RECT, hover: f32, press: f32, texto: u32, fundo: u32) {
        let Some(m) = musica::agora() else { return };
        let alt = r.bottom - r.top;
        let cy = (r.top + r.bottom) / 2;
        if let Some(b) = qual {
            let (glifo, pode) = match b {
                musica::Botao::Voltar => ("\u{E892}", m.voltar),
                musica::Botao::Tocar => (if m.tocando { "\u{E769}" } else { "\u{E768}" }, m.tocar),
                musica::Botao::Passar => ("\u{E893}", m.passar),
            };
            if pode && hover > 0.01 {
                let l = (self.px(28).min(alt - self.px(4)) as f32 * (1.0 - 0.1 * press)) / 2.0;
                let (cx, cy) = ((r.left + r.right) as f32 / 2.0, cy as f32);
                t.caixa(cx - l, cy - l, cx + l, cy + l, l, misturar(fundo, texto, 0.18), hover);
            }
            t.texto(glifo, self.fonte_musica, r, 1, texto, if pode { 1.0 } else { 0.3 });
            return;
        }
        let l = self.lado_capa(alt);
        let x = r.left + self.px(6);
        match &m.capa {
            Some(c) => t.imagem_escalada(c, musica::LADO_CAPA, x as f32, (cy - l / 2) as f32, l as f32, 1.0),
            None => {
                t.caixa(x as f32, (cy - l / 2) as f32, (x + l) as f32, (cy - l / 2 + l) as f32, l as f32 * 0.16, misturar(fundo, texto, 0.14), 1.0);
                t.texto("\u{E8D6}", self.fonte_musica, RECT { left: x, top: cy - l / 2, right: x + l, bottom: cy - l / 2 + l }, 1, texto, 0.8);
            }
        }
        let (tx, dir) = (x + l + self.px(8), r.right - self.px(2));
        if dir <= tx {
            return; // dock na lateral: só a capa
        }
        let apagado = misturar(texto, fundo, 0.35);
        if m.artista.is_empty() || alt < self.px(34) {
            t.texto(&self.linha_musica(&m), self.fonte, RECT { left: tx, top: r.top, right: dir, bottom: r.bottom }, 0, texto, 1.0);
        } else {
            let h = tela::medir("Ag", self.fonte).1;
            t.texto(&m.titulo, self.fonte, RECT { left: tx, top: cy - h, right: dir, bottom: cy + 1 }, 0, texto, 1.0);
            t.texto(&m.artista, self.fonte_peq, RECT { left: tx, top: cy, right: dir, bottom: cy + h }, 0, apagado, 1.0);
        }
    }

    fn lado_capa(&self, alt: i32) -> i32 {
        (alt - self.px(10)).clamp(self.px(16), self.px(34))
    }

    /// Barra fina (a de cima) mostra tudo numa linha só.
    fn linha_musica(&self, m: &musica::Tocando) -> String {
        if m.artista.is_empty() { m.titulo.clone() } else { format!("{} · {}", m.titulo, m.artista) }
    }

    /// Peças do widget, da esquerda para a direita, com a largura de cada uma. Vazio = nada aberto (ou plugin desligado).
    pub(crate) fn pecas_musica(&self) -> Vec<(&'static str, Alvo, i32)> {
        let Some(m) = self.tem_musica().then(musica::agora).flatten() else { return vec![] };
        let alt = self.altura();
        let mut l = self.lado_capa(alt) + self.px(12);
        if self.lado_dock() == 0 {
            let larg = if alt < self.px(34) { tela::medir(&self.linha_musica(&m), self.fonte).0 }
                       else { tela::medir(&m.titulo, self.fonte).0.max(tela::medir(&m.artista, self.fonte_peq).0) };
            // no dock (centralizado) a largura é fixa: senão, ao passar a música, os botões fugiriam do mouse
            l += if self.dock() { self.px(150) } else { larg.min(self.px(170)) } + self.px(6);
        }
        let b = self.px(if alt < self.px(34) { 26 } else { 30 });
        use musica::Botao::*;
        vec![("musica", Alvo::Musica(None), l), ("musica-voltar", Alvo::Musica(Some(Voltar)), b),
             ("musica-tocar", Alvo::Musica(Some(Tocar)), b), ("musica-passar", Alvo::Musica(Some(Passar)), b)]
    }

    /// "!" amarelo no canto do ícone de rede: conectado, mas sem internet. Desenhado aqui (e não com o símbolo
    /// pronto do Windows) para aparecer de longe e igual em todas as fontes de ícones.
    fn sinal_alerta(&self, t: &mut tela::Tela, cx: i32, cy: i32, fundo: u32) {
        let (cx, cy, e) = (cx as f32, cy as f32, self.escala);
        let (r, borda) = (4.5 * e, 1.5 * e);
        t.caixa(cx - r - borda, cy - r - borda, cx + r + borda, cy + r + borda, r + borda, fundo, 1.0);
        t.caixa(cx - r, cy - r, cx + r, cy + r, r, 0x2FC4FF, 1.0);
        let m = 0.75 * e;
        t.caixa(cx - m, cy - 2.9 * e, cx + m, cy + 0.7 * e, m * 0.5, 0x101010, 1.0);
        t.caixa(cx - m, cy + 1.5 * e, cx + m, cy + 3.0 * e, m, 0x101010, 1.0);
    }

    pub(crate) fn pintar_orb(&self, t: &mut tela::Tela, cx: f32, cy: f32, hover: f32) {
        let tam = self.px(self.cfg.orb_tamanho.clamp(18, 44)).min(t.h) as f32 * (1.0 + 0.08 * hover);
        self.pintar_orb_tam(t, cx, cy, tam);
    }

    pub(crate) fn pintar_orb_tam(&self, t: &mut tela::Tela, cx: f32, cy: f32, tam: f32) {
        let tempo = self.inicio.elapsed().as_secs_f32();
        desenhar_orb(t, cx, cy, tam, self.destaque(), self.orion_modo, self.orion_suave, tempo,
                     self.cfg.orb_respirar, self.escala);
    }

}

pub(crate) fn painel_icone_rede(r: &sistema::Rede) -> &'static str {
    if !r.wifi {
        if r.internet { "\u{E839}" } else if r.cabo { "\u{EB56}" } else { "\u{EB55}" }
    } else if r.sinal > 66 {
        "\u{E701}"
    } else if r.sinal > 33 {
        "\u{E874}"
    } else {
        "\u{E873}"
    }
}

pub(crate) fn painel_icone_volume(v: f32, mudo: bool) -> &'static str {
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

pub(crate) fn icone_bateria(pct: u8, carregando: bool) -> &'static str {
    const N: [&str; 11] = ["\u{EBA0}", "\u{EBA1}", "\u{EBA2}", "\u{EBA3}", "\u{EBA4}", "\u{EBA5}", "\u{EBA6}", "\u{EBA7}", "\u{EBA8}", "\u{EBA9}", "\u{EBAA}"];
    if carregando { "\u{EBB5}" } else { N[(pct as usize / 10).min(10)] }
}

/// A fonte está instalada? (o Windows troca por outra quando não tem; GetTextFace diz qual veio)
pub(crate) fn fonte_existe(nome: &str) -> bool {
    unsafe {
        let dc = GetDC(0);
        let n16 = w(nome);
        let f = CreateFontW(-16, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, n16.as_ptr());
        let ant = SelectObject(dc, f);
        let mut buf = [0u16; 64];
        let n = GetTextFaceW(dc, 64, buf.as_mut_ptr());
        SelectObject(dc, ant);
        DeleteObject(f);
        ReleaseDC(0, dc);
        String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]).eq_ignore_ascii_case(nome)
    }
}

/// Fontes dos temas: as que vêm com a barra (barra/temas/fontes) e as de plugins (plugins/<id>/fontes/*.ttf|otf).
/// Carregadas só para a barra (FR_PRIVATE), sem instalar no Windows. Cada arquivo entra uma vez (pelo nome: um tema
/// instalado antes pela loja traz a mesma fonte); chamar de novo só pega as novas (plugin instalado agora).
pub(crate) fn carregar_fontes() {
    thread_local!(static CARREGADAS: RefCell<std::collections::HashSet<std::ffi::OsString>> = RefCell::default());
    let Some(barra) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) else { return };
    let mut pastas = vec![barra.join("temas").join("fontes")];
    if let Some(plugins) = barra.parent().and_then(|r| std::fs::read_dir(r.join("plugins")).ok()) {
        pastas.extend(plugins.flatten().map(|p| p.path().join("fontes")));
    }
    for pasta in pastas {
        let Ok(arqs) = std::fs::read_dir(pasta) else { continue };
        for a in arqs.flatten() {
            let c = a.path();
            let ext = c.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if (ext == "ttf" || ext == "otf") && CARREGADAS.with(|s| s.borrow_mut().insert(a.file_name())) {
                unsafe { AddFontResourceExW(w(&c.to_string_lossy()).as_ptr(), FR_PRIVATE, std::ptr::null()); }
            }
        }
    }
}

/// Fonte dos textos da barra: a escolhida; a versão Nerd Font dela (ex.: "JetBrainsMono Nerd Font"); ou Segoe UI.
pub(crate) fn face_texto(pedida: &str) -> String {
    let pedida = pedida.trim();
    if pedida.is_empty() {
        return "Segoe UI".into();
    }
    let nerd = format!("{} Nerd Font", pedida.replacen(' ', "", 1));
    [pedida.to_string(), nerd].into_iter().find(|n| fonte_existe(n)).unwrap_or_else(|| "Segoe UI".into())
}

/// Fonte dos painéis (Iniciar, configurações rápidas, calendário, menus): a mesma da barra, para o tema valer
/// em tudo. Atualizada quando as fontes da barra são criadas.
static FONTE_UI: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub(crate) fn definir_fonte_ui(f: &str) {
    if let Ok(mut g) = FONTE_UI.lock() {
        *g = f.to_string();
    }
}

pub(crate) fn fonte_ui() -> String {
    FONTE_UI.lock().ok().map(|g| g.clone()).filter(|f| !f.is_empty()).unwrap_or_else(|| "Segoe UI".into())
}

/// Fonte dos ícones do Windows: "Segoe Fluent Icons" (Win 11) ou "Segoe MDL2 Assets" (Win 10).
pub(crate) fn face_icones() -> String {
    if fonte_existe("Segoe Fluent Icons") { "Segoe Fluent Icons".into() } else { "Segoe MDL2 Assets".into() }
}

#[allow(dead_code)]
pub(crate) fn pintar(hdc: HDC, rc: &RECT, c: u32) {
    unsafe {
        let b = CreateSolidBrush(c);
        FillRect(hdc, rc, b);
        DeleteObject(b);
    }
}

/// Caixa arredondada lisa (sem serrilhado) num desenho GDI: copia o fundo, pinta suavizado e devolve.
#[allow(dead_code)]
pub(crate) fn caixa_arredondada(hdc: HDC, rc: &RECT, c: u32, raio: i32) {
    if raio <= 0 {
        pintar(hdc, rc, c);
        return;
    }
    let (w_, h_) = (rc.right - rc.left, rc.bottom - rc.top);
    if w_ <= 0 || h_ <= 0 {
        return;
    }
    let mut t = tela::Tela::nova(w_, h_);
    unsafe {
        BitBlt(t.dc, 0, 0, w_, h_, hdc, rc.left, rc.top, SRCCOPY);
        t.caixa(0.0, 0.0, w_ as f32, h_ as f32, raio as f32, c, 1.0);
        BitBlt(hdc, rc.left, rc.top, w_, h_, t.dc, 0, 0, SRCCOPY);
    }
}

/// Ícone liso (redimensionado com qualidade) num desenho GDI.
#[allow(dead_code)]
pub fn icone_liso(hdc: HDC, x: i32, y: i32, ic: HICON, tam: i32) {
    let Some(img) = tela::icone(ic, tam) else { return };
    let mut t = tela::Tela::nova(tam, tam);
    unsafe {
        BitBlt(t.dc, 0, 0, tam, tam, hdc, x, y, SRCCOPY);
        t.imagem(&img, tam, tam, 0, 0, 1.0);
        BitBlt(hdc, x, y, tam, tam, t.dc, 0, 0, SRCCOPY);
    }
}

pub(crate) fn misturar(a: u32, b: u32, t: f32) -> u32 {
    let (ar, ag, ab) = rgb(a);
    let (br, bg, bb) = rgb(b);
    let m = |x: f32, y: f32| (x + (y - x) * t).round().clamp(0.0, 255.0) as u32;
    m(ar, br) | (m(ag, bg) << 8) | (m(ab, bb) << 16)
}


pub(crate) fn copiar_area(t: &mut tela::Tela, r: &RECT) -> Vec<u32> {
    let w = t.w;
    let h = t.h;
    let px = t.pixels();
    let mut v = Vec::with_capacity(((r.right - r.left) * (r.bottom - r.top)).max(0) as usize);
    for y in r.top..r.bottom {
        for x in r.left..r.right {
            v.push(if x >= 0 && y >= 0 && x < w && y < h { px[(y * w + x) as usize] } else { 0 });
        }
    }
    v
}

pub(crate) fn colar_area(t: &mut tela::Tela, r: &RECT, v: &[u32]) {
    let w = t.w;
    let h = t.h;
    let px = t.pixels();
    let mut i = 0;
    for y in r.top..r.bottom {
        for x in r.left..r.right {
            if x >= 0 && y >= 0 && x < w && y < h {
                px[(y * w + x) as usize] = v[i];
            }
            i += 1;
        }
    }
}

/// A bolinha do Orion. Quieta ela respira devagar com uma faísca dando a volta; ouvindo solta
/// ondas; pensando tem dois arcos girando; falando, um anel que ondula com a voz.
pub(crate) fn desenhar_orb(t: &mut tela::Tela, cx: f32, cy: f32, tam: f32, destaque: u32, modo: u32, nivel: f32, tempo: f32, respirar: bool, esc: f32) {
    use std::f32::consts::{PI, TAU};
    let r = tam / 2.0;
    let c1 = tela::canais(destaque);
    let c2 = tela::canais(tela::girar_tom(destaque, 50.0));
    let c3 = tela::canais(tela::girar_tom(destaque, -40.0));
    let respiro = if modo == 0 && respirar { 0.5 + 0.5 * (tempo * 1.7).sin() } else { 0.0 };
    let pulso = match modo {
        0 => 0.0,
        1 => 0.5 + 0.5 * (tempo * 3.2).sin(),
        2 => 0.45 + 0.1 * (tempo * 6.0).sin(),
        _ => nivel.clamp(0.0, 1.0),
    };
    let rc = r * (0.36 + 0.05 * respiro + 0.13 * pulso);
    let rh = r * (0.68 + 0.1 * respiro + 0.3 * pulso);
    let intens = if modo == 0 { 0.5 + 0.15 * respiro } else { 1.0 };
    let mix = |a: (f32, f32, f32), b: (f32, f32, f32), k: f32| (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k);
    // faísca que orbita
    let vel = if modo == 0 { 0.9 } else if modo == 2 { 3.2 } else { 2.2 };
    let ang_f = tempo * vel;
    let raio_f = r * if modo == 0 { 0.7 } else { 0.82 };
    let (fx, fy) = (ang_f.cos() * raio_f, ang_f.sin() * raio_f);
    let (fx2, fy2) = ((ang_f - 0.35).cos() * raio_f, (ang_f - 0.35).sin() * raio_f);
    let tam_f = 1.6 * esc;
    t.sombreado(cx, cy, r + 1.0, |dx, dy| {
        let d = (dx * dx + dy * dy).sqrt();
        let ang = dy.atan2(dx);
        // composição local ("por cima") de várias camadas
        let mut cor = (0.0f32, 0.0f32, 0.0f32);
        let mut al = 0.0f32;
        let mut por_cima = |c: (f32, f32, f32), a: f32| {
            let a = a.clamp(0.0, 1.0);
            if a <= 0.0 {
                return;
            }
            let na = a + al * (1.0 - a);
            if na > 0.0 {
                cor = ((c.0 * a + cor.0 * al * (1.0 - a)) / na, (c.1 * a + cor.1 * al * (1.0 - a)) / na, (c.2 * a + cor.2 * al * (1.0 - a)) / na);
            }
            al = na;
        };
        // brilho em volta, com as cores girando devagar (efeito galáxia)
        if d < rh {
            let k = 1.0 - d / rh;
            let m = 0.5 + 0.5 * (ang * 2.0 + tempo * 0.8).sin();
            por_cima(mix(c1, c2, m * 0.6), k * k * 0.6 * intens);
        }
        // ouvindo: ondas saindo
        if modo == 1 {
            for i in 0..2 {
                let fase = (tempo * 0.9 + i as f32 * 0.5).fract();
                let rr = rc + fase * (r - rc);
                let a = (1.0 - fase) * 0.8 * (1.0 - ((d - rr).abs() / (1.1 * esc)).min(1.0));
                por_cima(mix(c1, c2, fase), a);
            }
        }
        // pensando: dois arcos girando em sentidos opostos
        if modo == 2 {
            for (raio, vel_a, c) in [(r * 0.86, 5.0, c2), (r * 0.66, -3.4, c3)] {
                let alvo = (tempo * vel_a).rem_euclid(TAU) - PI;
                let mut dif = (ang - alvo).abs();
                if dif > PI {
                    dif = TAU - dif;
                }
                let anel = 1.0 - ((d - raio).abs() / (1.0 * esc)).min(1.0);
                if anel > 0.0 && dif < 1.3 {
                    por_cima(c, anel * (1.0 - dif / 1.3));
                }
            }
        }
        // falando: anel que ondula com a voz
        if modo == 3 {
            let rr = rc * 1.3 + (ang * 6.0 + tempo * 9.0).sin() * nivel * r * 0.13;
            let a = (0.35 + 0.6 * nivel) * (1.0 - ((d - rr).abs() / (1.0 * esc)).min(1.0));
            por_cima(mix(c2, c1, 0.5 + 0.5 * (ang * 3.0).sin()), a);
        }
        // núcleo: esfera com luz em cima à esquerda, brilho e um redemoinho de cor por dentro
        let cob = (rc - d + 0.5).clamp(0.0, 1.0);
        if cob > 0.0 {
            let (nx, ny) = (dx / rc, dy / rc);
            let z = (1.0 - (nx * nx + ny * ny).min(1.0)).sqrt();
            let luz = (0.62 + 0.38 * (z * 0.7 - nx * 0.35 - ny * 0.45)).clamp(0.3, 1.0);
            let redemoinho = 0.5 + 0.5 * (ang * 3.0 + d / rc * 4.0 - tempo * 2.0).sin();
            let mut c = mix(mix(c1, c3, ((ny + 1.0) / 2.0) * 0.55), c2, redemoinho * 0.3);
            c = (c.0 * luz, c.1 * luz, c.2 * luz);
            let (sx, sy) = (nx + 0.38, ny + 0.42);
            let brilho = (1.0 - (sx * sx + sy * sy).sqrt() / 0.5).max(0.0).powi(2);
            c = mix(c, (1.0, 1.0, 1.0), 0.18 + brilho * 0.8);
            por_cima(c, cob * if modo == 0 { 0.88 } else { 1.0 });
        }
        // faísca + rastro
        for (px, py, f) in [(fx, fy, 1.0), (fx2, fy2, 0.45)] {
            let dd = ((dx - px).powi(2) + (dy - py).powi(2)).sqrt();
            let a = (1.0 - dd / (tam_f * if f < 1.0 { 0.8 } else { 1.0 })).max(0.0) * f * if modo == 0 { 0.75 } else { 1.0 };
            por_cima(mix(c2, (1.0, 1.0, 1.0), 0.6), a);
        }
        if al > 0.003 { Some((cor.0, cor.1, cor.2, al)) } else { None }
    });
}

/// Cor de destaque que você escolheu no Windows (Personalização > Cores).
pub(crate) fn destaque_do_windows() -> u32 {
    use windows_sys::Win32::System::Registry::*;
    unsafe {
        let mut v: u32 = 0;
        let mut tam = 4u32;
        let ok = RegGetValueW(HKEY_CURRENT_USER, w("Software\\Microsoft\\Windows\\DWM").as_ptr(), w("AccentColor").as_ptr(),
                              RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut v as *mut u32 as *mut _, &mut tam);
        if ok == 0 { v & 0x00ffffff } else { 0xd47800 }
    }
}

/// Painéis (Iniciar, configurações rápidas, calendário, monitor) com o tema de vidro: transparência do fundo
/// e desfoque atrás. Valem para o processo todo; a barra atualiza quando a configuração muda.
static PAINEIS_VIDRO: AtomicBool = AtomicBool::new(false);
static PAINEIS_OPAC: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(251);

pub(crate) fn definir_paineis(vidro_ligado: bool, opacidade: u8) {
    PAINEIS_VIDRO.store(vidro_ligado, Ordering::Relaxed);
    PAINEIS_OPAC.store(opacidade, Ordering::Relaxed);
}

/// Opacidade do fundo dos painéis (0-1): sólida sem vidro; com vidro, a do menu (nunca invisível).
pub(crate) fn opac_paineis() -> f32 {
    if PAINEIS_VIDRO.load(Ordering::Relaxed) { (PAINEIS_OPAC.load(Ordering::Relaxed).max(90) as f32 / 255.0).min(0.985) } else { 0.985 }
}

/// Janelinha de desfoque que fica logo atrás de outra (só onde ela tem fundo, sem pegar a sombra).
/// Só mexe no Windows quando o lugar ou o tamanho mudam.
#[derive(Default)]
pub(crate) struct Vidro {
    h: HWND,
    ult: Option<(i32, i32, i32, i32, i32)>,
}

impl Vidro {
    pub(crate) fn mostrar(&mut self, dono: HWND, r: RECT, raio: i32) {
        unsafe {
            if self.h == 0 {
                let inst = GetModuleHandleW(std::ptr::null());
                let classe = w("OrionVidro");
                let wc = WNDCLASSW {
                    style: 0, lpfnWndProc: Some(DefWindowProcW), cbClsExtra: 0, cbWndExtra: 0, hInstance: inst, hIcon: 0,
                    hCursor: 0, hbrBackground: GetStockObject(BLACK_BRUSH), lpszMenuName: std::ptr::null(),
                    lpszClassName: classe.as_ptr(),
                };
                RegisterClassW(&wc);
                self.h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, classe.as_ptr(),
                                         std::ptr::null(), WS_POPUP, 0, 0, 1, 1, 0, 0, inst, std::ptr::null());
                // sem dono: janela com dono fica sempre NA FRENTE dele (e o vidro tem que ficar atrás)
                if self.h == 0 {
                    return;
                }
                vidro(self.h, true);
            }
            let novo = (r.left, r.top, r.right, r.bottom, raio);
            if self.ult != Some(novo) {
                let (lw, lh) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
                SetWindowRgn(self.h, CreateRoundRectRgn(0, 0, lw + 1, lh + 1, raio * 2, raio * 2), 1);
                SetWindowPos(self.h, dono, r.left, r.top, lw, lh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                self.ult = Some(novo);
            } else {
                // o painel pode ter vindo para a frente depois: confere que o vidro continua logo atrás dele
                SetWindowPos(self.h, dono, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
            }
        }
    }

    pub(crate) fn esconder(&mut self) {
        if self.h != 0 && self.ult.is_some() {
            unsafe { ShowWindow(self.h, SW_HIDE) };
        }
        self.ult = None;
    }

    /// Painel: mostra atrás do retângulo do fundo se o tema tem vidro; senão esconde.
    pub(crate) fn painel(&mut self, dono: HWND, x: i32, y: i32, larg: i32, alt: i32, raio: i32) {
        if PAINEIS_VIDRO.load(Ordering::Relaxed) {
            self.mostrar(dono, RECT { left: x, top: y, right: x + larg, bottom: y + alt }, raio);
        } else {
            self.esconder();
        }
    }
}

impl Drop for Vidro {
    fn drop(&mut self) {
        if self.h != 0 {
            unsafe { DestroyWindow(self.h) };
        }
    }
}

/// Liga/desliga o desfoque atrás da barra (efeito vidro do Windows).
pub(crate) fn vidro(hwnd: HWND, ligar: bool) {
    #[repr(C)]
    struct Politica { estado: i32, flags: i32, cor: u32, anim: i32 }
    #[repr(C)]
    struct Dados { atributo: u32, dados: *mut c_void, tam: usize }
    unsafe {
        let user = GetModuleHandleW(w("user32.dll").as_ptr());
        if user == 0 {
            return;
        }
        let Some(f) = windows_sys::Win32::System::LibraryLoader::GetProcAddress(user, b"SetWindowCompositionAttribute\0".as_ptr()) else { return };
        let f: unsafe extern "system" fn(HWND, *mut Dados) -> BOOL = std::mem::transmute(f);
        let mut p = Politica { estado: if ligar { 3 } else { 0 }, flags: 0, cor: 0, anim: 0 };
        let mut d = Dados { atributo: 19, dados: &mut p as *mut _ as *mut c_void, tam: std::mem::size_of::<Politica>() };
        f(hwnd, &mut d);
    }
}
