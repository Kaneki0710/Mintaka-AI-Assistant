"""Assistente da primeira vez ("Vamos configurar o seu Orion")."""
import time
import tkinter as tk

import config
import jarvis as J
import orion_tema

from orion_ui_widgets import (
    BarraTitulo,
    BORDA,
    Botao,
    CAMPO,
    CARTAO,
    Cartao,
    FUNDO,
    ICONES,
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
        # painel da esquerda: arte da galáxia + lista de passos (desenhado uma vez)
        self.lado = tk.Canvas(top, width=270, height=500, bg=LATERAL, highlightthickness=0)
        self.lado.pack(side="left", fill="y")
        self._arte = self._arte_lateral()
        if self._arte:
            self.lado.create_image(0, 0, anchor="nw", image=self._arte)
        self.lado.create_text(28, 36, text=config.NOME_ASSISTENTE, anchor="w", fill=TEXTO, font=UI.fonte(18, "bold"))
        self.lado.create_text(29, 62, text=f"Assistente de voz  ·  v{J.CAMINHOS.VERSAO}", anchor="w", fill=TEXTO3,
                              font=UI.fonte(9))
        nomes = {"bem_vindo": "Boas-vindas", "chave": "Chave do Groq", "visual": "Visual", "sons": "Sons",
                 "pronto": "Tudo pronto"}
        self.marcas = []
        y0 = 500 - 44 * len(self.passos) - 24
        for k, p in enumerate(self.passos):
            y = y0 + k * 44
            bola = self.lado.create_oval(28, y - 11, 50, y + 11, fill=LATERAL, outline=TEXTO3, width=2)
            num = self.lado.create_text(39, y, text=str(k + 1), fill=TEXTO3, font=UI.fonte(9, "bold"))
            nome = self.lado.create_text(64, y, text=nomes[p], anchor="w", fill=TEXTO3, font=UI.fonte(10))
            if k < len(self.passos) - 1:
                self.lado.create_line(39, y + 13, 39, y + 31, fill=BORDA, width=2)
            self.marcas.append((bola, num, nome))

        direita = tk.Frame(top, bg=FUNDO)
        direita.pack(side="left", fill="both")
        self.corpo = tk.Frame(direita, bg=FUNDO, width=560, height=420)
        self.corpo.pack(fill="both", padx=32, pady=(32, 8))
        self.corpo.pack_propagate(False)
        rodape = tk.Frame(direita, bg=FUNDO)
        rodape.pack(fill="x", padx=32, pady=(0, 24))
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
        for k, (bola, num, nome) in enumerate(self.marcas):       # passos: feito ✓, atual, próximos
            if k < self.i:
                self.lado.itemconfigure(bola, fill=self.acento, outline=self.acento)
                self.lado.itemconfigure(num, text="✓", fill=LATERAL)
                self.lado.itemconfigure(nome, fill=TEXTO2, font=UI.fonte(10))
            elif k == self.i:
                self.lado.itemconfigure(bola, fill=LATERAL, outline=self.acento)
                self.lado.itemconfigure(num, text=str(k + 1), fill=self.acento)
                self.lado.itemconfigure(nome, fill=TEXTO, font=UI.fonte(10, "bold"))
            else:
                self.lado.itemconfigure(bola, fill=LATERAL, outline=TEXTO3)
                self.lado.itemconfigure(num, text=str(k + 1), fill=TEXTO3)
                self.lado.itemconfigure(nome, fill=TEXTO3, font=UI.fonte(10))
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

    def _arte_lateral(self):
        """Fundo do painel: degradê escuro com a galáxia do tema no meio (renderizado uma vez)."""
        try:
            import random
            from PIL import Image, ImageDraw, ImageTk
            import orion_galaxia
            w, h = 270, 500
            img = Image.new("RGBA", (w, h), LATERAL)
            d = ImageDraw.Draw(img)
            topo = orion_tema.mistura(LATERAL, self.acento, 0.10)
            for y in range(h):                                     # degradê do topo para baixo
                d.line((0, y, w, y), fill=orion_tema.mistura(topo, LATERAL, min(1.0, y / (h * 0.75))))
            rnd = random.Random(9)
            for _ in range(70):
                x, y, k = rnd.uniform(0, w), rnd.uniform(0, h), rnd.random()
                r = 0.5 + 1.2 * k ** 3
                d.ellipse((x - r, y - r, x + r, y + r), fill=orion_tema.mistura(LATERAL, self.T["estrela"], 0.2 + 0.6 * k))
            g = orion_galaxia.Galaxia()
            g.construir(0.78, self.T)
            gal = g.desenhar(4.0, "falando", 0.45, 1.0)
            gal = gal.crop((0, 0, gal.size[0], min(gal.size[1], int(g.cy * 2))))
            img.alpha_composite(gal, ((w - gal.size[0]) // 2, 92))
            d = ImageDraw.Draw(img)
            d.line((w - 1, 0, w - 1, h), fill=BORDA)
            return ImageTk.PhotoImage(img.convert("RGB"))
        except Exception:
            return None

    # ---------- peças ----------
    def _titulo(self, titulo, sub):
        tk.Label(self.corpo, text=titulo, bg=FUNDO, fg=TEXTO, font=UI.fonte(20, "bold")).pack(anchor="w")
        tk.Label(self.corpo, text=sub, bg=FUNDO, fg=TEXTO2, font=UI.fonte(10), wraplength=520,
                 justify="left").pack(anchor="w", pady=(6, 20))

    def _entrada(self, valor, oculto=False):
        borda = tk.Frame(self.corpo, bg=BORDA, padx=1, pady=1)
        borda.pack(anchor="w", fill="x")
        e = tk.Entry(borda, bg=CAMPO, fg=TEXTO, insertbackground=TEXTO, relief="flat", bd=0,
                     highlightthickness=0, font=UI.fonte(12), show="•" if oculto else "")
        e.pack(fill="x", ipady=8, padx=10)
        e.insert(0, valor)
        e.bind("<FocusIn>", lambda ev: borda.configure(bg=self.acento))
        e.bind("<FocusOut>", lambda ev: borda.configure(bg=BORDA))
        e.bind("<Return>", lambda ev: self.proximo())
        return e

    def _cartoes(self, opcoes, chave, ao_escolher=None):
        """Cartões lado a lado; o escolhido fica com a borda colorida."""
        linha = tk.Frame(self.corpo, bg=FUNDO)
        linha.pack(anchor="w", fill="x")
        caixas = {}

        def marcar(valor):
            self.escolhas[chave] = valor
            for v, cx in caixas.items():
                cx.configure(bg=self.acento if v == valor else BORDA)
            if ao_escolher:
                ao_escolher(valor)
        for valor, titulo, selo, texto, desenho in opcoes:
            caixa = tk.Frame(linha, bg=BORDA, padx=2, pady=2, cursor="hand2")
            caixa.pack(side="left", padx=(0, 12))
            miolo = tk.Frame(caixa, bg=CARTAO, padx=14, pady=12)
            miolo.pack()
            cv = tk.Canvas(miolo, width=222, height=124, bg=CARTAO, highlightthickness=0)
            cv.pack()
            desenho(cv)
            tk.Label(miolo, text=titulo, bg=CARTAO, fg=TEXTO, font=UI.fonte(12, "bold")).pack(anchor="w", pady=(8, 0))
            tk.Label(miolo, text=selo, bg=CARTAO, fg=self.acento, font=UI.fonte(9, "bold")).pack(anchor="w")
            tk.Label(miolo, text=texto, bg=CARTAO, fg=TEXTO2, font=UI.fonte(9), wraplength=222,
                     justify="left").pack(anchor="w", pady=(4, 0))
            for w in (caixa, miolo, cv) + tuple(miolo.winfo_children()):
                w.bind("<Button-1>", lambda e, v=valor: marcar(v))
            caixas[valor] = caixa
        for v, cx in caixas.items():               # marca o atual (sem tocar som ao abrir o passo)
            cx.configure(bg=self.acento if v == self.escolhas[chave] else BORDA)

    # ---------- passos ----------
    def passo_bem_vindo(self):
        cv = tk.Canvas(self.corpo, width=96, height=96, bg=FUNDO, highlightthickness=0)
        cv.pack(anchor="w", pady=(0, 10))
        desenhar_orb_leve(cv, 48, 48, 44, self.T)
        self._titulo("Configuração inicial",
                     "Leva menos de um minuto. Tudo pode ser alterado depois em Configurações.")
        tk.Label(self.corpo, text="Como devo chamar você?", bg=FUNDO, fg=TEXTO2, font=UI.fonte(10)).pack(
            anchor="w", pady=(0, 6))
        self.e_nome = self._entrada(self.escolhas["SEU_NOME"])
        self.e_nome.focus_set()

    def passo_chave(self):
        import webbrowser
        self._titulo("Chave de API do Groq",
                     "Necessária para entender a sua voz e responder. Crie uma conta gratuita, gere uma chave "
                     "e cole abaixo. Ela fica armazenada apenas neste computador.")
        Botao(self.corpo, "Obter chave gratuita", lambda: webbrowser.open("https://console.groq.com/keys"),
              acento=self.acento).pack(anchor="w", pady=(0, 14))
        tk.Label(self.corpo, text="Chave (começa com gsk_):", bg=FUNDO, fg=TEXTO2, font=UI.fonte(10)).pack(
            anchor="w", pady=(0, 6))
        self.e_chave = self._entrada(self.chave, oculto=True)
        tk.Label(self.corpo, text="Você pode pular esta etapa e adicionar a chave depois em Configurações > Chaves de API.", bg=FUNDO,
                 fg=TEXTO3, font=UI.fonte(9)).pack(anchor="w", pady=(8, 0))

    def passo_visual(self):
        from PIL import Image, ImageTk
        self._titulo("Estilo visual", "Os dois estilos reagem à voz durante a conversa.")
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
        self._titulo(f"Tudo pronto{', ' + nome if nome else ''}", "Para começar:")
        for icone, texto in (("mic", "Diga \"Ei, Mintaka\" seguido do comando."),
                             ("velocidade", f"{(config.ATALHO_CHAMAR or 'ctrl+alt+o').upper()} ativa o assistente pelo teclado."),
                             ("mao", f"\"{config.PALAVRA_DISPENSAR.capitalize()}\" oculta o assistente; \"desliga o Mintaka\" encerra."),
                             ("geral", "As Configurações ficam no ícone do Mintaka na bandeja.")):
            cartao = Cartao(self.corpo)
            cartao.pack(fill="x", pady=3)
            linha = tk.Frame(cartao.dentro, bg=CARTAO, padx=14, pady=10)
            linha.pack(fill="x")
            tk.Label(linha, text=ICONES[icone], bg=CARTAO, fg=self.acento, font=(UI.icones, 13)).pack(
                side="left", padx=(0, 12))
            tk.Label(linha, text=texto, bg=CARTAO, fg=TEXTO2, font=UI.fonte(10), wraplength=440,
                     justify="left").pack(side="left")
