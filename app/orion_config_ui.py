"""
Janela de Configurações do Orion — estilo Windows 11.
Abre pelo ícone do Orion perto do relógio -> Configurações.
Tudo salva na hora (igual às Configurações do Windows).
"""
import ctypes
import tkinter as tk
import unicodedata
from tkinter import font as tkfont

import config
import jarvis as J
import orion_tema

from orion_ui_widgets import (
    BarraTitulo,
    confirmar,
    BORDA,
    Botao,
    CAMPO,
    CONTROLE,
    CONTROLE_BORDA,
    Deslizador,
    FUNDO,
    CARTAO,
    LATERAL,
    Navegacao,
    PainelLinhas,
    Seletor,
    TEXTO,
    TEXTO2,
    TEXTO3,
    UI,
    animar,
    Caixa,
    ceu_imagem,
    constelacao_imagem,
    desenhar_orb_leve,
    ret_arredondado,
)
from orion_config_paginas import (PaginasConfig, VISUAIS, VOZES, definir_iniciar_com_windows,
                                  iniciar_com_windows_ativo)
from orion_config_assistente import Assistente

# o que outros arquivos usam daqui (orion_app.pyw): continua funcionando como antes
__all__ = ["abrir", "configurar_orion", "escolher_visual", "Configuracoes", "Assistente", "confirmar",
           "iniciar_com_windows_ativo", "definir_iniciar_com_windows", "VOZES", "VISUAIS"]

_janela = None


def configurar_orion(app):
    """Primeira vez: "Vamos configurar o seu Orion" (nome, chave, visual, sons)."""
    return Assistente(app).top


def escolher_visual(app):          # compatibilidade com versões antigas
    return configurar_orion(app)




def abrir(app, E):
    """Abre (ou traz para frente) a janela de Configurações."""
    global _janela
    if _janela is not None:
        try:
            _janela.top.deiconify()
            trazer_para_frente(_janela.top)
            return
        except Exception:
            _janela = None
    _janela = Configuracoes(app, E)
    _janela.top.after(30, lambda: trazer_para_frente(_janela.top))


def trazer_para_frente(top):
    """Põe a janela na frente com o foco. O Windows não deixa um programa em segundo plano (bandeja, atalho,
    voz) roubar o foco; ligando a fila de entrada à do app em foco por um instante, ele deixa."""
    try:
        u = ctypes.windll.user32
        h = u.GetParent(top.winfo_id()) or top.winfo_id()
        frente = u.GetForegroundWindow()
        eu = ctypes.windll.kernel32.GetCurrentThreadId()
        dele = u.GetWindowThreadProcessId(frente, None) if frente else 0
        ligou = dele and dele != eu and u.AttachThreadInput(dele, eu, True)
        if u.IsIconic(h):
            u.ShowWindow(h, 9)                   # SW_RESTORE
        u.BringWindowToTop(h)
        u.SetForegroundWindow(h)
        if ligou:
            u.AttachThreadInput(dele, eu, False)
        top.lift()
        top.focus_force()
    except Exception:
        top.lift()



# ============================================================
#  JANELA
# ============================================================
class Configuracoes(PaginasConfig):
    CAB_ALT = 96            # altura do topo da área (título e subtítulo)
    LADO = 250              # largura da coluna da direita
    PRINCIPAL = 820         # largura máxima dos cartões (controle perto do texto)

    def __init__(self, app, E, pagina="geral", top=None):
        """`top`: remonta dentro de uma janela que já existe (troca de tema), sem piscar nem mudar de lugar."""
        self.app, self.E = app, E
        if top is None:
            top = tk.Toplevel(app.root)
            UI.preparar(top)
            top.title("Mintaka — Configurações")
            top.geometry("1280x820")
            top.minsize(900, 600)
        else:
            for w in top.winfo_children():
                if w is not getattr(top, "_barra_titulo", None):     # a barra de título fica (gancho do Windows)
                    w.destroy()
        self.top = top
        top.configure(bg=FUNDO)
        top.protocol("WM_DELETE_WINDOW", self.fechar)
        self.acento = self._cor_acento()
        try:
            top.iconphoto(False, *self._icone_janela())
        except Exception:
            pass
        if getattr(top, "_barra_titulo", None) is None:
            top._barra_titulo = BarraTitulo(top, bg=LATERAL, titulo="Mintaka — Configurações", altura=44)
            # a busca fica fixa no meio da barra de título; ao recriar, a janela nova assume (um bind só)
            top._barra_titulo.bind("<Configure>", lambda e: getattr(top, "_posicionar_busca", lambda: None)(),
                                   add="+")
        else:
            top._barra_titulo.cor(LATERAL)
        self.barra_titulo = top._barra_titulo

        # --- barra lateral ---
        lateral = tk.Frame(top, bg=LATERAL, width=250)
        lateral.pack(side="left", fill="y")
        lateral.pack_propagate(False)
        # topo: só o ícone do Orion, grande e centralizado (nome e versão ficam no cartão do pé)
        cab = tk.Canvas(lateral, height=128, width=218, bg=LATERAL, highlightthickness=0)
        cab.pack(fill="x", padx=16, pady=(10, 10))
        self.mini = cab
        try:
            from PIL import ImageTk
            self._img_ceu = ImageTk.PhotoImage(constelacao_imagem(orion_tema.tema(), 218, 128, fundo=LATERAL, esc=0.5))
            cab.create_image(109, 64, image=self._img_ceu)
        except Exception:
            self._desenhar_mini(cab, 109, 64, 44)

        grupos = [("Assistente", [("geral", "Geral"), ("voz", "Voz e áudio"), ("escuta", "Escuta e ativação"),
                                  ("aparencia", "Aparência")]),
                  ("Recursos", [("integracoes", "Integrações"), ("pastas", "Acesso a pastas"),
                                ("barra", "Barra de tarefas"), ("temas", "Temas da barra"), ("plugins", "Plugins")]),
                  ("Sistema", [("chaves", "Chaves de API"), ("sobre", "Sobre")])]
        self.paginas = [p for _, itens in grupos for p in itens]
        self._indice = None              # montado só na primeira busca
        self._t_busca = None
        self._resultados = []
        self.subtitulos = {
            "geral": "Perfil, personalidade, inicialização e recursos do assistente.",
            "voz": "Voz de resposta, velocidade da fala e efeitos sonoros.",
            "escuta": "Modo conversa, atalhos de ativação e sensibilidade do microfone.",
            "aparencia": "Tema, estilo do orb e legenda na tela.",
            "pastas": "Pastas em que o assistente pode procurar, abrir e editar arquivos.",
            "chaves": "Chaves dos serviços de IA usados para entender e responder.",
            "integracoes": "Alertas, reconhecimento do locutor, e-mail, OBS e WhatsApp.",
            "barra": "Barra de tarefas e menu Iniciar próprios, integrados ao assistente.",
            "temas": "Cores e fonte da barra. Clique num tema para aplicar.",
            "plugins": "Recursos extras e a loja de plugins.",
            "sobre": "Versão, atualizações, registro de atividade e comandos de voz.",
        }
        # cartão "Orion online" com a onda de áudio, no pé do menu
        self.cartao_status = tk.Canvas(lateral, height=46, bg=LATERAL, highlightthickness=0)
        self.cartao_status.pack(side="bottom", fill="x", padx=14, pady=(6, 14))
        self.cartao_status.bind("<Configure>", lambda e: self._desenhar_status())
        self._t_pausa = getattr(self, "_t_pausa", None)   # ao recriar, o relógio que já roda continua
        self.nav = Navegacao(lateral, grupos, self.acento, orion_tema.tema().get("acento2", self.acento), self.mostrar)
        self.nav.pack(fill="x", pady=(2, 0))

        def caber(e):        # janela baixa: o menu vale mais que o cartão de status
            # baixa demais: sai a constelação para todas as páginas caberem
            if (e.height >= 152 + int(self.nav["height"])) != bool(cab.winfo_manager()):
                if cab.winfo_manager():
                    cab.pack_forget()
                else:
                    cab.pack(fill="x", padx=16, pady=(10, 10), before=self.nav)
            cabe = e.height >= 152 + int(self.nav["height"]) + 66
            if cabe != bool(self.cartao_status.winfo_manager()):
                if cabe:
                    self.cartao_status.pack(side="bottom", fill="x", padx=14, pady=(6, 14), before=self.nav)
                else:
                    self.cartao_status.pack_forget()
        lateral.bind("<Configure>", caber)

        # --- conteúdo com rolagem ---
        direita = tk.Frame(top, bg=FUNDO)
        direita.pack(side="left", fill="both", expand=True)
        self._rodape(direita)
        # topo da área: título e subtítulo da página (a busca fica na barra de título, fixa)
        self.cabecalho = tk.Canvas(direita, height=self.CAB_ALT, bg=FUNDO, highlightthickness=0)
        self.cabecalho.pack(fill="x")
        try:            # um pedaço de céu atrás do título, some antes do conteúdo (uma imagem só, parada)
            from PIL import ImageTk
            self._img_topo = ImageTk.PhotoImage(ceu_imagem(orion_tema.tema(), 1400, self.CAB_ALT, FUNDO, (0.8, 0.0), 0.42, 26, livre=0.64))
            ceu = self.cabecalho.create_image(0, 0, image=self._img_topo, anchor="ne")
            self.cabecalho.bind("<Configure>", lambda e: self.cabecalho.coords(ceu, e.width, 0))
        except Exception:
            pass
        self.trilha = self.cabecalho.create_text(23, 16, text="", anchor="w", fill=self.acento, font=UI.fonte(9))
        self.titulo = self.cabecalho.create_text(15, 36, text="", anchor="w", fill=TEXTO, font=UI.titulo(24))
        self.subtitulo = self.cabecalho.create_text(16, 66, text="", anchor="w", fill=TEXTO3, font=UI.fonte(10))
        self._criar_busca(self.barra_titulo)
        top._posicionar_busca = self._posicionar_busca
        area = tk.Frame(direita, bg=FUNDO)
        area.pack(fill="both", expand=True, padx=(22, 0), pady=(8, 0))
        self.rolagem = tk.Canvas(area, bg=FUNDO, highlightthickness=0)
        self.rolagem.pack(side="left", fill="both", expand=True)
        # cada página é um Frame dentro de `area`; depois de montada ela fica guardada (trocar é só mostrar/esconder)
        self.area = tk.Frame(self.rolagem, bg=FUNDO)
        self.conteudo = self.area
        self.janela_conteudo = self.rolagem.create_window(0, 0, anchor="nw", window=self.area)
        # coluna da direita (relacionadas e ajuda), um Canvas só; janela estreita: desce para baixo do conteúdo
        self.lado = tk.Canvas(self.rolagem, bg=FUNDO, highlightthickness=0, width=self.LADO, height=10)
        self.janela_lado = self.rolagem.create_window(0, 0, anchor="nw", window=self.lado)
        self._lado_itens, self._lado_larg, self._t_colunas = [], None, None
        self.area.bind("<Configure>", lambda e: self._agendar_colunas())
        self.rolagem.bind("<Configure>", lambda e: self._agendar_colunas())
        top.bind_all("<MouseWheel>", self._rolar)

        # --- aviso "Salvo" ---
        self.aviso = tk.Label(top, text="", bg=CONTROLE, fg=TEXTO, font=UI.fonte(10), padx=16, pady=9,
                              highlightthickness=1, highlightbackground=CONTROLE_BORDA)
        self.atual = None
        self._cache = {}
        self._mt = self._mtimes()
        self.mostrar(pagina)
        top.after(150, lambda: (top.lift(), top.focus_force()))

    # ---------- janela ----------
    def _rodape(self, pai):
        """Pé da janela: "Restaurar padrões" e "Salvar" à direita (num Canvas só)."""
        c = tk.Canvas(pai, height=46, bg=FUNDO, highlightthickness=0)
        c.pack(side="bottom", fill="x")
        acoes = {}

        def desenhar(_=None):
            c.delete("all")
            W = c.winfo_width()
            c.create_line(22, 0, W - 22, 0, fill=BORDA)
            xr = W - 30
            for chave, ic, texto in (("salvar", "", "Salvar configurações"),
                                     ("restaurar", "", "Restaurar padrões")):
                t = c.create_text(xr, 24, text=texto, anchor="e", fill=TEXTO2, font=UI.fonte(9), tags=chave)
                x0 = c.bbox(t)[0]
                c.create_text(x0 - 8, 24, text=ic, anchor="e", fill=self.acento, font=UI.icone(10), tags=chave)
                acoes[chave] = t
                xr = c.bbox(chave)[0] - 16
                if chave == "salvar":
                    c.create_line(xr, 15, xr, 33, fill=BORDA)
                    xr -= 16
        c.bind("<Configure>", desenhar)
        for chave, fn in (("salvar", self._salvar_tudo), ("restaurar", self._restaurar_padroes)):
            c.tag_bind(chave, "<Button-1>", lambda e, f=fn: f())
            c.tag_bind(chave, "<Enter>", lambda e, k=chave: (c.configure(cursor="hand2"),
                                                             c.itemconfigure(acoes[k], fill=TEXTO)))
            c.tag_bind(chave, "<Leave>", lambda e, k=chave: (c.configure(cursor=""),
                                                             c.itemconfigure(acoes[k], fill=TEXTO2)))

    # ---------- busca (no topo) ----------
    def _criar_busca(self, c):
        """Caixa "Buscar configuração". A dica some ao focar (nunca fica por cima do campo) e clicar em qualquer
        ponto da caixa (borda, lupa, dica) foca o campo com focus_force, que vale mesmo vindo de outra janela."""
        c.delete("busca")                  # recriada (troca de tema): a caixa antiga já foi destruída com a janela
        # filha da janela (não da barra): ao recriar, some junto com o resto; a barra continua
        self.caixa_busca = caixa = Caixa(self.top, altura=32, raio=9, cursor="xterm")
        caixa.configure(bg=LATERAL)
        miolo = caixa.dentro
        lupa = tk.Label(miolo, text="", bg=CAMPO, fg=TEXTO3, font=UI.icone(10), cursor="xterm")
        lupa.pack(side="left", padx=(5, 8))
        self.var_busca = tk.StringVar()
        self.campo_busca = tk.Entry(miolo, textvariable=self.var_busca, bg=CAMPO, fg=TEXTO, insertbackground=TEXTO,
                                    relief="flat", bd=0, highlightthickness=0, font=UI.fonte(10))
        self.campo_busca.pack(side="left", fill="both", expand=True, padx=(0, 10))
        self.dica_busca = tk.Label(miolo, text="Buscar configuração", bg=CAMPO, fg=TEXTO3, font=UI.fonte(10),
                                   cursor="xterm")
        self._mostrar_dica()
        for w in (caixa, miolo, lupa, self.dica_busca):
            w.bind("<Button-1>", self._focar_busca)
        self.var_busca.trace_add("write", lambda *_: self._ao_digitar())
        e = self.campo_busca
        e.bind("<Escape>", lambda ev: self.var_busca.set(""))
        e.bind("<Return>", lambda ev: self._abrir_primeiro())
        e.bind("<FocusIn>", self._busca_focada)
        e.bind("<FocusOut>", lambda ev: (caixa.acender(), self._mostrar_dica()))
        self._janela_busca = c.create_window(0, 0, anchor="center", window=caixa, width=420, height=32, tags="busca")
        tk.Misc.lift(caixa, c)
        self.top.after_idle(self._posicionar_busca)

    def _focar_busca(self, _e=None):
        self.campo_busca.focus_force()
        self.campo_busca.icursor("end")
        return "break"

    def _busca_focada(self, _e=None):
        self.caixa_busca.acender(self.acento)
        self.dica_busca.place_forget()
        # monta o índice ao focar (antes de digitar): a primeira busca já sai na hora
        if self._indice is None:
            self.top.after(30, lambda: self._indice is None and setattr(self, "_indice", self._montar_indice()))

    def _mostrar_dica(self):
        if self.var_busca.get() or self.top.focus_get() is self.campo_busca:
            self.dica_busca.place_forget()
        else:
            self.dica_busca.place(x=29, rely=0.5, anchor="w")

    def _posicionar_busca(self):
        """Busca fixa no meio da barra de título (entre o nome da janela e os botões do Windows)."""
        c = self.barra_titulo
        W = c.winfo_width()
        if W < 50 or not self.caixa_busca.winfo_exists():
            return
        larg = max(160, min(440, W - 2 * 190))
        c.coords(self._janela_busca, W / 2, c.ALT / 2)
        c.itemconfigure(self._janela_busca, width=larg)

    # ---------- coluna da direita ----------
    def _agendar_colunas(self):
        if self._t_colunas is None:
            self._t_colunas = self.top.after_idle(self._colunas)

    def _colunas(self):
        """Janela larga: cartões até PRINCIPAL px e a coluna ao lado. Estreita: a coluna desce para baixo."""
        self._t_colunas = None
        R = self.rolagem
        W = R.winfo_width() - 22
        if W < 50:
            return
        tem_lado = bool(self._lado_itens)
        if not tem_lado:
            principal, xl, yl, larg = W, 0, 0, self.LADO
        elif W >= 600 + self.LADO + 40:
            principal = min(self.PRINCIPAL, W - self.LADO - 40)
            xl, yl, larg = principal + 40, 0, self.LADO
        else:
            principal, larg = W, min(W, 560)
            xl, yl = 0, self.area.winfo_height() + 24
        if int(float(R.itemcget(self.janela_conteudo, "width"))) != principal:
            R.itemconfigure(self.janela_conteudo, width=principal)
        R.coords(self.janela_lado, xl, yl)
        R.itemconfigure(self.janela_lado, state="normal" if tem_lado else "hidden")
        if larg != self._lado_larg:
            self._lado_larg = larg
            R.itemconfigure(self.janela_lado, width=larg)
            self._desenhar_lado()
        alt = max(self.area.winfo_height(), yl + int(self.lado["height"]) + 16 if tem_lado else 0)
        R.configure(scrollregion=(0, 0, W, alt))

    def _trocar_lado(self, chave):
        """Links da página: as "Configurações relacionadas" e a "Ajuda" dela (a subpágina herda as do pai)."""
        pai = chave.partition("/")[0]
        rel = self.RELACIONADAS.get(chave, self.RELACIONADAS.get(pai, []))
        ajuda = self.AJUDA.get(chave, self.AJUDA.get(pai, []))
        self._lado_itens = [(t, i) for t, i in (("Configurações relacionadas", rel), ("Ajuda", ajuda)) if i]
        self._desenhar_lado()
        self._agendar_colunas()

    def _desenhar_lado(self):
        c = self.lado
        c.delete("all")
        larg = self._lado_larg or self.LADO
        y = 2
        n = 0
        for titulo, itens in self._lado_itens:
            y = c.bbox(c.create_text(0, y, text=titulo, anchor="nw", fill=TEXTO, font=UI.titulo(12),
                                     width=larg))[3] + 10
            for texto, destino in itens:
                n += 1
                tag = f"l{n}"
                y = c.bbox(c.create_text(0, y, text=texto, anchor="nw", fill=self.acento, font=UI.fonte(10),
                                         width=larg - 4, tags=tag))[3] + 9
                c.tag_bind(tag, "<Button-1>", lambda e, d=destino: self._abrir_link(d))
                c.tag_bind(tag, "<Enter>", lambda e, t=tag: (c.configure(cursor="hand2"), c.itemconfigure(
                    t, fill=orion_tema.mistura(self.acento, "#ffffff", 0.35), font=UI.fonte(10, "underline"))))
                c.tag_bind(tag, "<Leave>", lambda e, t=tag: (c.configure(cursor=""), c.itemconfigure(
                    t, fill=self.acento, font=UI.fonte(10))))
            y += 22
        if int(c["height"]) != y:
            c.configure(height=y)

    def _abrir_link(self, destino):
        """Página do Orion, página das Configurações do Windows (ms-settings:) ou site (GitHub)."""
        if not destino.startswith(("ms-settings:", "http")):
            self.mostrar(destino)
            return
        import os
        import threading

        def abrir():
            try:
                os.startfile(destino)
            except OSError:
                pass
        threading.Thread(target=abrir, daemon=True).start()       # o Windows pode demorar; a janela não trava

    def _salvar_tudo(self):
        """Tudo já salva na hora; isto só tira o foco da caixa de texto em edição (ela salva ao perder o foco)."""
        self.top.focus_set()
        self.top.after(10, lambda: self.salvo("Tudo salvo"))

    def _desenhar_status(self):
        """Pé do menu: só o nome e a versão (e "Escuta pausada" embaixo, se estiver pausada)."""
        c = self.cartao_status
        if c.winfo_width() < 40:
            return
        c.delete("all")
        c.create_text(8, 16, text=config.NOME_ASSISTENTE, anchor="w", fill=TEXTO, font=UI.titulo(13), tags="nome")
        texto_v = f"v{J.CAMINHOS.VERSAO}"
        x = c.bbox("nome")[2] + 8
        wv = tkfont.Font(font=UI.fonte(8, "bold")).measure(texto_v) + 14
        ret_arredondado(c, x, 8, x + wv, 25, 8, fill=orion_tema.mistura(LATERAL, self.acento, 0.18), outline="")
        c.create_text(x + wv / 2, 16.5, text=texto_v, fill=self.acento, font=UI.fonte(8, "bold"))
        c.create_text(8, 36, text="", anchor="w", fill=TEXTO3, font=UI.fonte(8), tags="dica")
        self._ver_pausa()

    def _ver_pausa(self):
        """Confere a pausa da escuta 1x por segundo (só troca um texto)."""
        try:
            pausado = bool(getattr(self.E, "pausado", False))
            self.cartao_status.itemconfigure("dica", text="Escuta pausada" if pausado else "")
            if self._t_pausa is None:
                self._t_pausa = self.top.after(1000, self._repetir_pausa)
        except (tk.TclError, AttributeError):
            pass

    def _repetir_pausa(self):
        self._t_pausa = None
        self._ver_pausa()

    def recriar(self, pagina=None):
        """Monta a janela de novo, no mesmo lugar (ex.: o tema mudou e as cores de tudo mudam junto)."""
        global _janela
        for t in (getattr(self, "_t_aviso", None), self._t_busca):
            if t:
                self.top.after_cancel(t)
        pagina = pagina or (self.atual if str(self.atual).partition("/")[0] in dict(self.paginas) else "geral")
        _janela = Configuracoes(self.app, self.E, pagina, top=self.top)
        return _janela

    def _cor_acento(self):
        return orion_tema.tema()["acento"]

    def _tema(self, nome=None):
        return orion_tema.TEMAS.get(nome or config.TEMA, orion_tema.TEMAS["gelo_dourado"])

    def _icone_janela(self):
        """A pena do tema (a "folha" que aparece na barra de tarefas), em 64 e 32 px."""
        from PIL import ImageTk
        from orion_ui_widgets import folha_imagem
        T = orion_tema.tema()
        self._img_icones = [ImageTk.PhotoImage(folha_imagem(T, n)) for n in (64, 32)]
        return self._img_icones

    def _desenhar_mini(self, c, cx, cy, R, nome_tema=None):
        """Orb (o ícone do Orion) para o cabeçalho e para escolher o tema."""
        desenhar_orb_leve(c, cx, cy, R, self._tema(nome_tema))

    def fechar(self):
        global _janela
        try:
            self.top.unbind_all("<MouseWheel>")
        except Exception:
            pass
        self.top.destroy()
        _janela = None

    def _rolar(self, e):
        try:
            if float(str(self.rolagem.cget("scrollregion") or "0").split()[-1]) > self.rolagem.winfo_height():
                self.rolagem.yview_scroll(int(-e.delta / 120), "units")
        except Exception:
            pass

    def salvo(self, texto="Salvo"):
        self.aviso.configure(text=f"✓  {texto}")
        visivel = bool(self.aviso.winfo_ismapped())
        animar(self.aviso, 0.2, lambda k: self.aviso.place(relx=1.0, rely=1.0, x=-24,
                                                          y=-60 if visivel else int(-60 + 26 * (1 - k)), anchor="se"))
        if hasattr(self, "_t_aviso"):
            self.top.after_cancel(self._t_aviso)
        self._t_aviso = self.top.after(1600, self.aviso.place_forget)

    def salvar(self, **valores):
        config.salvar(**valores)
        self._guardar_mtimes()
        self.salvo()

    # ---------- navegação ----------
    @staticmethod
    def _mtimes():
        import orion_barra
        out = []
        for p in (config.ARQ_PERSONALIZADAS, orion_barra.ARQ):
            try:
                out.append(p.stat().st_mtime_ns)
            except OSError:
                out.append(0)
        return tuple(out)

    def _guardar_mtimes(self):
        """Depois de salvar daqui mesmo: as páginas guardadas continuam valendo."""
        self._mt = self._mtimes()

    def _esconder_paginas(self, menos=None):
        guardadas = {f for f, _ in self._cache.values()}
        for w in self.area.winfo_children():
            if w is menos:
                continue
            if w in guardadas:
                w.pack_forget()
            else:
                w.destroy()          # resultados de busca antigos

    def mostrar(self, chave):
        """Mostra a página. Montar custa caro no Windows (cada controle é uma janela), então ela fica guardada;
        é refeita se for a página atual (pedido de atualizar) ou se as configurações mudaram por fora (ex.: voz)."""
        mt = self._mtimes()
        if mt != self._mt:
            self._mt = mt
            for f, _ in self._cache.values():
                f.destroy()
            self._cache.clear()
        pai, _, sub = chave.partition("/")
        subs = {s[0]: s for s in self.SUBPAGINAS.get(pai, [])}
        if sub and sub not in subs:
            chave, sub = pai, ""
        recriar = chave == self.atual or chave not in self._cache
        self.atual = chave
        self.nav.selecionar(pai)
        velho = None
        if recriar:
            velho = self._cache.pop(chave, None)
            frame = self._nova_pagina()
            self.conteudo, self._linhas, self._painel = frame, {}, None
            self._pular = False
            if sub:
                # subpágina: a mesma pagina_* de sempre, mas só com as seções dela
                self._filtro = set(subs[sub][4])
                try:
                    getattr(self, f"pagina_{pai}")()
                finally:
                    self._filtro, self._pular = None, False
            elif subs:
                self._pagina_categoria(pai)
            else:
                getattr(self, f"pagina_{pai}")()
            self._posicionar(frame)
            self._cache[chave] = (frame, self._linhas)
        frame, self._linhas = self._cache[chave]
        self.conteudo = frame
        self._esconder_paginas(menos=frame)
        if velho:
            velho[0].destroy()
        frame.pack(fill="x")
        self.rolagem.yview_moveto(0)
        if sub:
            self._trocar_titulo(f"{dict(self.paginas)[pai]}  ›  {subs[sub][1]}", subs[sub][2], voltar=pai)
        else:
            self._trocar_titulo(dict(self.paginas)[pai], self.subtitulos.get(pai, ""))
        self._trocar_lado(chave)

    def _pagina_categoria(self, pai):
        """Página de categoria (como no Windows 11): um cartão por subpágina; a linha inteira é clicável."""
        painel = PainelLinhas(self.conteudo)
        self.bloco(painel, True)
        alvos = []
        for sid, titulo, desc, icone, _secoes in self.SUBPAGINAS[pai]:
            r = painel.adicionar(titulo, desc, icone=icone)
            destino = f"{pai}/{sid}"
            seta = tk.Label(r["ctrl"], text="\ue76c", bg=CARTAO, fg=TEXTO3, font=UI.icone(11), cursor="hand2")
            seta.pack(side="left", padx=(0, 4))
            seta.bind("<Button-1>", lambda e, d=destino: self.mostrar(d))
            alvos.append((r, destino))
            self._linhas.setdefault(titulo, (painel, r))

        def em(y):
            return next((d for r, d in alvos if r["y0"] <= y < r["y1"]), None)
        sobre = [None]

        def passar(y):
            r = next((r for r, _ in alvos if y is not None and r["y0"] <= y < r["y1"]), None)
            if r is not sobre[0]:
                sobre[0] = r
                painel.configure(cursor="hand2" if r else "")
                painel.passar(r)
        painel.bind("<Motion>", lambda e: passar(e.y))
        painel.bind("<Leave>", lambda e: e.detail != "NotifyInferior" and passar(None))
        painel.bind("<Button-1>", lambda e: (lambda d: d and self.mostrar(d))(em(e.y)))

    def _trocar_titulo(self, titulo, sub, voltar=None):
        """O título da página entra deslizando e acendendo. `voltar`: clicar no título volta para essa página
        (o caminho "Barra de tarefas  ›  Menu Iniciar" do Windows 11)."""
        c = self.cabecalho
        acima, _, resto = titulo.rpartition("  ›  ")        # "Barra de tarefas › Estilo": a de cima vira o link de volta
        titulo = resto or titulo
        c.itemconfigure(self.trilha, text=f"‹  {acima.replace('  ›  ', ' › ')}" if acima else "")
        desce = 7 if acima else 0
        c.itemconfigure(self.titulo, text=titulo)
        c.itemconfigure(self.subtitulo, text=sub)
        for ev in ("<Button-1>", "<Enter>", "<Leave>"):
            c.tag_unbind(self.trilha, ev)
        c.configure(cursor="")
        if voltar:
            c.tag_bind(self.trilha, "<Button-1>", lambda e: self.mostrar(voltar))
            c.tag_bind(self.trilha, "<Enter>", lambda e: c.configure(cursor="hand2"))
            c.tag_bind(self.trilha, "<Leave>", lambda e: c.configure(cursor=""))

        def passo(k):
            d = 14 * (1 - k)
            c.coords(self.titulo, 22 + d, 38 + desce)
            c.coords(self.subtitulo, 23 + d, 68 + desce)
            c.itemconfigure(self.titulo, fill=orion_tema.mistura(FUNDO, TEXTO, k))
            c.itemconfigure(self.subtitulo, fill=orion_tema.mistura(FUNDO, TEXTO3, k))
        animar(c, 0.22, passo)

    # ---------- grade de cartões ----------
    def _nova_pagina(self):
        """Frame de uma página: os cartões ficam em duas colunas (uma só se a janela for estreita),
        cada um na coluna mais curta; os largos ocupam a linha toda."""
        frame = tk.Frame(self.area, bg=FUNDO, height=10)
        frame._blocos, frame._pendente, frame._cols = [], None, None
        frame.bind("<Configure>", lambda e: self._agendar_grade(frame))
        return frame

    def bloco(self, w, largo=True):
        """Põe um cartão (ou qualquer widget filho de self.conteudo) na grade da página."""
        f = self.conteudo
        if not hasattr(f, "_blocos"):            # índice da busca: nada é mostrado
            w.pack()
            return w
        f._blocos.append((w, largo))
        w.bind("<Configure>", lambda e: self._agendar_grade(f), add="+")
        self._agendar_grade(f)
        return w

    def _agendar_grade(self, frame):
        if frame._pendente is None:
            frame._pendente = frame.after_idle(lambda: self._posicionar(frame))

    def _posicionar(self, frame):
        frame._pendente = None
        if not frame.winfo_exists():
            return
        W = frame.winfo_width()
        if W < 50:
            W = max(400, self.rolagem.winfo_width() - 22)
        E = 30
        cols = 1                  # uma coluna só: o olho desce reto e os controles alinham
        L = (W - E * (cols - 1)) / cols
        alt = [0] * cols
        for w, largo in frame._blocos:
            if not w.winfo_exists():
                continue
            h = w.winfo_reqheight()
            if largo or cols == 1:
                y = max(alt)
                w.place(x=0, y=y, width=W)
                alt = [y + h + E] * cols
            else:
                c = alt.index(min(alt))
                w.place(x=round(c * (L + E)), y=alt[c], width=round(L))
                alt[c] += h + E
        H = max(10, int(max(alt)) + 10)
        if int(frame["height"]) != H:
            frame.configure(height=H)

    # ---------- blocos de página ----------
    def secao(self, texto, icone=None, sub=None, largo=False):
        """Cartão da seção (ícone, título e subtítulo); as linhas seguintes entram nele."""
        if getattr(self, "_coleta", None) is not None:
            self._painel = None
            self._sec_coleta = texto
            return None
        # subpágina: as seções que não são dela ficam de fora (com as linhas delas)
        self._pular = getattr(self, "_filtro", None) is not None and texto not in self._filtro
        if self._pular:
            self._painel = None
            return None
        largo = largo or getattr(self, "_filtro", None) is not None      # subpágina: seções de ponta a ponta
        ic, sb = self.SECOES.get(texto, (None, None))
        if len(getattr(self, "_filtro", None) or ()) == 1:      # o título da página já diz o nome
            texto = None
        self._painel = PainelLinhas(self.conteudo, icone or ic or "geral", texto, sub if sub is not None else sb,
                                    self.acento)
        self.bloco(self._painel, largo)
        return self._painel

    def titulo_secao(self, texto):
        """Só um título, sem cartão (para listas que já são cartões, como a de plugins)."""
        self.bloco(tk.Label(self.conteudo, text=texto, bg=FUNDO, fg=TEXTO, font=UI.titulo(12), anchor="w"))
        self._painel = None

    def _painel_atual(self):
        if getattr(self, "_painel", None) is None or not self._painel.winfo_exists():
            self._painel = PainelLinhas(self.conteudo)
            self.bloco(self._painel, False)
        return self._painel

    def escala(self, p, opcoes, valor, ao_mudar, minimo, maximo, passo, formato):
        """Seletor com nomes; "Personalizado" abre o controle deslizante com o valor exato."""
        return Seletor(p, opcoes, valor, ao_mudar, self.acento,
                       personalizado=lambda pai, v, mudou: Deslizador(pai, minimo, maximo, v, passo, formato, mudou,
                                                                      self.acento, largura=180).pack())

    def linha(self, icone, titulo, descricao, controle_fn, cheio=False):
        """Uma linha de configuração dentro do cartão da seção: título, descrição e o controle à direita.
        (`icone` ficou só por compatibilidade: as linhas não levam ícone, o cartão leva.)"""
        if getattr(self, "_coleta", None) is not None:
            if titulo:
                self._coleta.append((titulo, descricao or "", getattr(self, "_sec_coleta", None)))
            return None
        if getattr(self, "_pular", False):
            return None
        painel = self._painel_atual()
        r = painel.adicionar(titulo, descricao, cheio=cheio)
        controle_fn(r["ctrl"])
        if hasattr(self, "_linhas") and titulo:
            self._linhas.setdefault(titulo, (painel, r))
        return r["ctrl"]

    # ---------- busca ----------
    @staticmethod
    def _norm(t):
        t = unicodedata.normalize("NFD", t.lower())
        return "".join(c for c in t if unicodedata.category(c) != "Mn")

    def _montar_indice(self):
        """Lê o título e a descrição de cada opção, sem desenhar os controles (feito uma vez só)."""
        indice = []
        real, linhas = self.conteudo, getattr(self, "_linhas", {})
        for chave, nome in self.paginas:
            self._coleta = []
            self.conteudo = tk.Frame(self.top)          # nunca é mostrado
            self._painel = None
            try:
                getattr(self, f"pagina_{chave}")()
            except Exception:
                pass
            finally:
                self.conteudo.destroy()
            # cada opção aponta para a subpágina que tem a seção dela (a busca abre direto lá)
            sub_de = {s: f"{chave}/{sid}" for sid, *_r, secoes in self.SUBPAGINAS.get(chave, []) for s in secoes}
            indice += [(sub_de.get(sec, chave), nome, t, d) for t, d, *sec in self._coleta for sec in [sec[0] if sec else None]]
        self._coleta = None
        self.conteudo, self._linhas = real, linhas
        self._painel = None
        return indice

    def _ao_digitar(self):
        self._mostrar_dica()
        if self._t_busca:
            self.top.after_cancel(self._t_busca)
        self._t_busca = self.top.after(140, self._buscar)          # espera parar de digitar

    def _buscar(self):
        self._t_busca = None
        termo = self._norm(self.var_busca.get().strip())
        if not termo:
            if self.atual == "_busca":
                self.mostrar(getattr(self, "_antes_busca", "geral"))
            return
        if self._indice is None:
            self._indice = self._montar_indice()
        palavras = termo.split()
        achados = [r for r in self._indice
                   if all(p in self._norm(f"{r[2]} {r[3]} {r[1]}") for p in palavras)]
        if self.atual != "_busca":
            self._antes_busca = self.atual
        self.atual = "_busca"
        self._linhas = {}
        self.nav.selecionar(None)
        self._esconder_paginas()
        self.conteudo = self._nova_pagina()
        self.conteudo.pack(fill="x")
        self._painel = None
        self.rolagem.yview_moveto(0)
        self._resultados = achados
        n = len(achados)
        self._trocar_titulo("Resultados", (f"{n} resultado{'s' if n != 1 else ''} para "
                                           f"\"{self.var_busca.get().strip()}\"") if n else
                            "Nenhuma configuração encontrada. Tente outra palavra.")
        self._trocar_lado("_busca")
        pagina_atual = None
        for chave, nome, titulo, desc in achados:
            if chave != pagina_atual:
                pai, _, sub = chave.partition("/")
                info = {s[0]: s for s in self.SUBPAGINAS.get(pai, [])}.get(sub)
                self.secao(f"{nome}  ›  {info[1]}" if info else nome, icone=info[3] if info else pai,
                           sub=info[2] if info else self.subtitulos.get(pai, ""), largo=True)
                pagina_atual = chave
            self.linha("", titulo, desc or None,
                       lambda p, c=chave, t=titulo: Botao(p, "Abrir", lambda: self._ir(c, t)).pack())

    def _abrir_primeiro(self):
        if self._t_busca:
            self.top.after_cancel(self._t_busca)
            self._buscar()
        if self._resultados:
            self._ir(self._resultados[0][0], self._resultados[0][2])

    def _ir(self, chave, titulo):
        """Abre a página da opção, rola até ela e destaca a linha por um instante."""
        self.var_busca.set("")
        if self._t_busca:
            self.top.after_cancel(self._t_busca)
            self._t_busca = None
        self.top.focus_set()               # sai da busca: a dica volta
        self.mostrar(chave)
        item = self._linhas.get(titulo)
        if item is None:
            return
        painel, r = item
        self.top.update_idletasks()
        altura = max(1.0, float(str(self.rolagem.cget("scrollregion") or "0 0 0 1").split()[-1]))
        y = painel.winfo_rooty() + r["y0"] - self.area.winfo_rooty()
        self.rolagem.yview_moveto(max(0.0, (y - 40) / altura))
        painel.realcar(r)
