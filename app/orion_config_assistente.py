"""Assistente da primeira vez ("Vamos configurar o seu Orion")."""
import time
import tkinter as tk

import config
import jarvis as J
import orion_tema

from orion_ui_widgets import (
    CAMINHO,
    Caixa,
    PainelLinhas,
    animar,
    bola,
    constelacao_imagem,
    BarraTitulo,
    BORDA,
    Botao,
    CAMPO,
    CARTAO,
    FUNDO,
    orb_imagem,
    ret_arredondado,
    LATERAL,
    TEXTO,
    TEXTO2,
    TEXTO3,
    UI,
    desenhar_orb_leve,
)


class Assistente:
    """Configuração inicial em passos, estilo Windows 11."""

    def __init__(self, app):
        import threading
        self.app, self.threading = app, threading
        raiz = app.root
        UI.preparar(raiz)
        self.T = orion_tema.tema()
        self.acento = self.T["acento"]
        self.escolhas = {"SEU_NOME": config.SEU_NOME or "", "VISUAL": "galaxia" if config.VISUAL == "galaxia" else "leve",
                         "SONS": bool(config.SONS)}
        self.chave = ""
        self.passos = ["bem_vindo"] + ([] if J._ler_chave("chave.txt") else ["chave"]) + ["visual", "sons", "pronto"]
        self.i = 0
        top = self.top = tk.Toplevel(raiz)
        top.title("Configurar o Mintaka")
        top.configure(bg=FUNDO)
        top.resizable(False, False)
        top.attributes("-topmost", True)
        top.protocol("WM_DELETE_WINDOW", self.concluir)
        BarraTitulo(top, bg=LATERAL, titulo="Configurar o Mintaka", maximizar=False)
        try:
            self._img_icone = __import__("PIL.ImageTk", fromlist=["ImageTk"]).PhotoImage(orion_tema.icone_imagem(64))
            top.iconphoto(False, self._img_icone)
        except Exception:
            pass
        # painel da esquerda: Órion vai acendendo a cada passo; embaixo, o nome dos passos
        self.lado = tk.Canvas(top, width=300, height=520, bg=LATERAL, highlightthickness=0)
        self.lado.pack(side="left", fill="y")
        self._foto = self._ceu = None
        self._ceu_item = self.lado.create_image(0, 0, anchor="nw")
        nomes = {"bem_vindo": "Seu nome", "chave": "Chave do Groq", "visual": "Visual", "sons": "Sons",
                 "pronto": "Tudo pronto"}
        self.marcas = []
        y0 = 520 - 32 * len(self.passos) - 14
        for k, p in enumerate(self.passos):
            y = y0 + k * 32
            nome = self.lado.create_text(58, y, text=nomes[p], anchor="w", fill=TEXTO3, font=UI.fonte(10))
            self.marcas.append((y, nome))

        direita = tk.Frame(top, bg=FUNDO)
        direita.pack(side="left", fill="both")
        self.corpo = tk.Frame(direita, bg=FUNDO, width=560, height=440)
        self.corpo.pack(fill="both", padx=40, pady=(36, 8))
        self.corpo.pack_propagate(False)
        rodape = tk.Frame(direita, bg=FUNDO)
        rodape.pack(fill="x", padx=40, pady=(0, 24))
        self.pontos = tk.Canvas(rodape, width=1, height=1, bg=FUNDO, highlightthickness=0)
        self.b_prox = Botao(rodape, "Próximo", self.proximo, acento=self.acento)
        self.b_prox.pack(side="right")
        self.b_volta = Botao(rodape, "Voltar", self.voltar)
        self.b_volta.pack(side="right", padx=8)
        self.mostrar()
        top.update_idletasks()
        w, h = top.winfo_reqwidth(), top.winfo_reqheight()
        top.geometry(f"+{(top.winfo_screenwidth() - w) // 2}+{(top.winfo_screenheight() - h) // 3}")
        top.focus_force()

    # ---------- navegação ----------
    def mostrar(self):
        for w in self.corpo.winfo_children():
            w.destroy()
        getattr(self, "passo_" + self.passos[self.i])()
        self.lado.delete("ponto")
        for k, (y, nome) in enumerate(self.marcas):               # feitos, atual e próximos
            ambar = self.T["acento2"]
            if k == self.i:
                bola(self.lado, 38, y, 4, ambar, brilho=ambar, tags="ponto")
            else:
                bola(self.lado, 38, y, 4, TEXTO2 if k < self.i else LATERAL, "" if k < self.i else TEXTO3, tags="ponto")
            self.lado.itemconfigure(nome, fill=TEXTO if k == self.i else TEXTO2 if k < self.i else TEXTO3,
                                    font=UI.fonte(10, "bold" if k == self.i else "normal"))
        self._acender()
        ultimo = self.i == len(self.passos) - 1
        self.b_prox.configure(text="Começar" if ultimo else "Próximo")
        if self.i == 0:
            self.b_volta.pack_forget()
        elif not self.b_volta.winfo_ismapped():
            self.b_volta.pack(side="right", padx=8)

    def proximo(self):
        self._guardar()
        if self.i == len(self.passos) - 1:
            self.concluir(boas_vindas=True)
            return
        self.i += 1
        self.mostrar()

    def voltar(self):
        self._guardar()
        self.i = max(0, self.i - 1)
        self.mostrar()

    def _guardar(self):
        if hasattr(self, "e_nome") and self.e_nome.winfo_exists():
            self.escolhas["SEU_NOME"] = self.e_nome.get().strip()
        if hasattr(self, "e_chave") and self.e_chave.winfo_exists():
            self.chave = self.e_chave.get().strip()

    def concluir(self, boas_vindas=False):
        self._guardar()
        if self.chave:
            (J.DADOS / "chave.txt").write_text(self.chave + "\n", encoding="utf-8")
            J.atualizar_chaves()
        config.salvar(**{k: v for k, v in self.escolhas.items() if k != "SEU_NOME" or v}, CONFIGURADO=True)
        self.app.gal_falhou = False
        self.app.reconstruir()
        self.top.destroy()
        if boas_vindas:
            nome = config.SEU_NOME or ""
            frase = f"Tudo pronto{', ' + nome if nome else ''}. É só dizer: Ei, Mintaka."
            E = getattr(self.app, "E", None)

            def falar():
                # O Orion aparece falando e só some quando a fala termina (antes era um tempo fixo de 4 s).
                try:
                    import orion_sons
                    if E is not None and E.modo == "dormindo":
                        E.voce, E.resposta, E.modo = "", frase, "falando"
                    orion_sons.tocar("abrir", esperar=True)
                    J.falar(frase)
                    orion_sons.tocar("fechar")
                except Exception as e:
                    J.log(f"boas-vindas: {e!r}")
                finally:
                    if E is not None and E.modo == "falando" and E.resposta == frase:
                        E.modo = "dormindo"
            self.threading.Thread(target=falar, daemon=True).start()

    def _acender(self):
        """As estrelas do passo acendem (uma passagem curta da imagem antiga para a nova)."""
        try:
            from PIL import Image, ImageTk
            n = max(1, round(len(CAMINHO) * (self.i + 1) / len(self.passos)))
            novo = constelacao_imagem(self.T, 300, 350, acesas=n, fundo=LATERAL, esc=0.42)
        except Exception:
            return
        velho, self._ceu = self._ceu or novo, novo

        def passo(k):
            self._foto = ImageTk.PhotoImage(Image.blend(velho, novo, k))
            self.lado.itemconfigure(self._ceu_item, image=self._foto)
        animar(self.lado, 0.45, passo)

    # ---------- peças ----------
    def _titulo(self, titulo, sub):
        tk.Label(self.corpo, text=titulo, bg=FUNDO, fg=TEXTO, font=UI.titulo(24)).pack(anchor="w")
        tk.Label(self.corpo, text=sub, bg=FUNDO, fg=TEXTO2, font=UI.fonte(10), wraplength=520,
                 justify="left").pack(anchor="w", pady=(6, 20))

    def _entrada(self, valor, oculto=False):
        borda = Caixa(self.corpo, altura=44, raio=10)
        borda.pack(anchor="w", fill="x")
        e = tk.Entry(borda.dentro, bg=CAMPO, fg=TEXTO, insertbackground=TEXTO, relief="flat", bd=0,
                     highlightthickness=0, font=UI.fonte(12), show="•" if oculto else "")
        e.pack(fill="both", expand=True, padx=6)
        e.insert(0, valor)
        e.bind("<FocusIn>", lambda ev: borda.acender(self.acento))
        e.bind("<FocusOut>", lambda ev: borda.acender())
        e.bind("<Return>", lambda ev: self.proximo())
        return e

    def _cartoes(self, opcoes, chave, ao_escolher=None):
        """Cartões lado a lado; o escolhido fica com a borda colorida."""
        linha = tk.Frame(self.corpo, bg=FUNDO)
        linha.pack(anchor="w", fill="x")
        caixas = {}

        def pintar():
            for v, cv in caixas.items():
                cv.delete("f")
                sel = v == self.escolhas[chave]
                ret_arredondado(cv, 0, 0, 271, 249, 14, fill=CARTAO, outline=self.acento if sel else BORDA,
                                width=2 if sel else 1, tags="f")
                cv.tag_lower("f")

        def marcar(valor):
            self.escolhas[chave] = valor
            pintar()
            if ao_escolher:
                ao_escolher(valor)
        for n, (valor, titulo, selo, texto, desenho) in enumerate(opcoes):
            cv = tk.Canvas(linha, width=272, height=250, bg=FUNDO, highlightthickness=0, cursor="hand2")
            cv.pack(side="left", padx=(16 if n else 0, 0))
            desenho(cv)
            cv.move("all", 18, 14)
            cv.create_text(20, 158, text=titulo, anchor="nw", fill=TEXTO, font=UI.titulo(14))
            cv.create_text(252, 162, text=selo, anchor="ne", fill=TEXTO3, font=UI.fonte(9))
            cv.create_text(20, 190, text=texto, anchor="nw", fill=TEXTO2, font=UI.fonte(10), width=232)
            cv.bind("<Button-1>", lambda e, v=valor: marcar(v))
            caixas[valor] = cv
        pintar()                                   # marca o atual (sem tocar som ao abrir o passo)

    # ---------- passos ----------
    def passo_bem_vindo(self):
        self._titulo("Como devo chamar você?",
                     "Depois vêm mais algumas escolhas rápidas. Dá para mudar tudo em Configurações.")
        tk.Label(self.corpo, text="Seu nome", bg=FUNDO, fg=TEXTO2, font=UI.fonte(10)).pack(
            anchor="w", pady=(0, 6))
        self.e_nome = self._entrada(self.escolhas["SEU_NOME"])
        self.e_nome.focus_set()
        # o Mintaka responde na hora com o nome digitado
        fala = tk.Canvas(self.corpo, width=560, height=96, bg=FUNDO, highlightthickness=0)
        fala.pack(anchor="w", pady=(34, 0))
        try:
            fala.create_image(34, 48, image=orb_imagem(self.T, 32))
        except Exception:
            desenhar_orb_leve(fala, 34, 48, 32, self.T)
        hora = time.localtime().tm_hour
        oi = "Bom dia" if 5 <= hora < 12 else "Boa tarde" if 12 <= hora < 18 else "Boa noite"
        t = fala.create_text(102, 37, anchor="w", fill=TEXTO, font=UI.titulo(13))
        fala.create_text(102, 61, anchor="w", text="É assim que eu vou falar com você.", fill=TEXTO3, font=UI.fonte(9))

        def responder(_=None):
            nome = self.e_nome.get().strip()[:24] or "senhor"
            fala.itemconfigure(t, text=f"{oi}, {nome}. Do que você precisa?")
            b = fala.bbox(t)
            fala.delete("f")
            ret_arredondado(fala, 82, 16, max(b[2] + 20, 340), 80, 14, fill=CARTAO, tags="f")
            fala.tag_lower("f")
        self._v_nome = tk.StringVar(value=self.e_nome.get())          # vale para digitar e para colar
        self.e_nome.configure(textvariable=self._v_nome)
        self._v_nome.trace_add("write", lambda *_: responder())
        responder()

    def passo_chave(self):
        import webbrowser
        self._titulo("Conecte o Groq",
                     "É o serviço gratuito que entende a sua voz e responde. Crie uma conta, gere uma chave e cole "
                     "aqui. Ela fica guardada só neste computador.")
        Botao(self.corpo, "Obter chave gratuita", lambda: webbrowser.open("https://console.groq.com/keys")).pack(anchor="w", pady=(0, 14))
        tk.Label(self.corpo, text="Chave (começa com gsk_):", bg=FUNDO, fg=TEXTO2, font=UI.fonte(10)).pack(
            anchor="w", pady=(0, 6))
        self.e_chave = self._entrada(self.chave, oculto=True)
        tk.Label(self.corpo, text="Sem a chave agora? Avance e adicione depois em Configurações > Chaves de API.", bg=FUNDO,
                 fg=TEXTO3, font=UI.fonte(9)).pack(anchor="w", pady=(8, 0))

    def passo_visual(self):
        from PIL import Image, ImageTk
        self._titulo("Como ele aparece na tela", "Os dois visuais se mexem com a voz durante a conversa.")
        self._img_gal = None
        try:
            import orion_galaxia
            g = orion_galaxia.Galaxia()
            g.construir(0.75, self.T)
            img = g.desenhar(3.0, "falando", 0.6, 1.0)
            fundo = Image.new("RGBA", img.size, tuple(int(CARTAO[i:i + 2], 16) for i in (1, 3, 5)) + (255,))
            fundo.alpha_composite(img)
            fundo = fundo.crop((0, 0, img.size[0], min(img.size[1], int(g.cy * 2 + 4))))
            fundo.thumbnail((236, 130))
            self._img_gal = ImageTk.PhotoImage(fundo.convert("RGB"))
        except Exception:
            pass

        def gal(cv):
            if self._img_gal:
                cv.create_image(118, 65, image=self._img_gal)
            else:
                desenhar_orb_leve(cv, 118, 65, 56, self.T)
        self._cartoes((("galaxia", "Galáxia", "Recomendado",
                        "Animação completa, sincronizada com a fala.", gal),
                       ("leve", "Leve", "Menor consumo", "Orb minimalista, com uso mínimo de processamento.",
                        lambda cv: desenhar_orb_leve(cv, 118, 65, 56, self.T))), "VISUAL")

    def passo_sons(self):
        self._titulo("Efeitos sonoros", "Um som breve ao abrir e ao fechar. Clique para ouvir.")

        def onda(cv, ligado):
            import math
            pts = []
            for i in range(60):
                x = 28 + i * 3.1
                a = (22 if ligado else 2) * math.exp(-((i - 30) / 14) ** 2)
                pts += (x, 65 + a * math.sin(i * 0.9))
            cv.create_line(*pts, fill=self.acento if ligado else TEXTO3, width=2, smooth=True)
            cv.create_text(118, 112, text="♪ abrir   ♪ fechar" if ligado else "silêncio", fill=TEXTO3,
                           font=UI.fonte(9))

        def ouvir(v):
            if v:
                import orion_sons

                def tocar():
                    orion_sons.tocar("abrir", esperar=True, forcar=True)
                    time.sleep(0.25)
                    orion_sons.tocar("fechar", esperar=True, forcar=True)
                self.threading.Thread(target=tocar, daemon=True).start()
        self._cartoes(((True, "Com sons", "Recomendado", "Som de abertura e de fechamento.",
                        lambda cv: onda(cv, True)),
                       (False, "Sem sons", "Silencioso", "Abre e fecha sem efeitos sonoros.",
                        lambda cv: onda(cv, False))), "SONS", ao_escolher=ouvir)

    def passo_pronto(self):
        nome = self.escolhas.get("SEU_NOME") or ""
        self._titulo(f"Tudo pronto{', ' + nome if nome else ''}", "Estes são os jeitos de falar com o Mintaka.")
        painel = PainelLinhas(self.corpo)
        painel.pack(fill="x")
        fechar = config.PALAVRA_DISPENSAR.capitalize()
        for icone, texto, desc in (
                ("mic", "\u201cEi, Mintaka\u201d", "Chama o assistente. Fale o pedido logo em seguida."),
                ("teclado", (config.ATALHO_CHAMAR or "ctrl+alt+o").title().replace("+", " + "), "Chama pelo teclado, sem falar o nome."),
                ("\ued1a", f"\u201c{fechar}\u201d", "Esconde o assistente. Para encerrar de vez, diga \u201cdesliga o Mintaka\u201d."),
                ("geral", "Ícone ao lado do relógio", "Abre as Configurações quando você quiser mudar algo.")):
            painel.adicionar(texto, desc, icone=icone)
