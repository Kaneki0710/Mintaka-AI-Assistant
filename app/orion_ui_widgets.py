"""Widgets das Configurações do Orion no estilo Windows 11 (cores, PainelLinhas, Alternador, Seletor,
Deslizador, Botao, Campo, Lista, GradeTemas, animar, diálogo confirmar)."""
import ctypes
import time
import tkinter as tk
from tkinter import font as tkfont

import orion_tema


# ---------- cores: grafite escuro levemente tingido com a cor do tema (Aparência) ----------
def paleta(acento):
    """Cores das janelas do Orion para uma cor de destaque. Os fundos puxam um pouquinho para o destaque."""
    m = orion_tema.mistura
    return {"FUNDO": m("#0f1830", acento, 0.015), "LATERAL": m("#0b1226", acento, 0.015),
            "CARTAO": m("#16213f", acento, 0.02), "CARTAO_HOVER": m("#1c294d", acento, 0.04),
            "BORDA": m("#26335a", acento, 0.04), "SEPARADOR": m("#202d52", acento, 0.03),
            "CONTROLE": m("#1e2a4f", acento, 0.03), "CONTROLE_HOVER": m("#273562", acento, 0.05),
            "CONTROLE_BORDA": m("#3b4a78", acento, 0.06), "CAMPO": m("#0c1429", acento, 0.02),
            "NAV_SEL": m("#1a2648", acento, 0.05), "NAV_HOVER": m("#121c38", acento, 0.03),
            "ACENTO_SUAVE": m("#1a2648", acento, 0.12)}


_P = paleta(orion_tema.tema()["acento"])
FUNDO = _P["FUNDO"]                  # área de conteúdo
LATERAL = _P["LATERAL"]              # menu lateral, um tom mais fundo
CARTAO = _P["CARTAO"]                # cartão de cada seção
CARTAO_HOVER = _P["CARTAO_HOVER"]
BORDA = _P["BORDA"]                  # contorno dos cartões
SEPARADOR = _P["SEPARADOR"]
CONTROLE = _P["CONTROLE"]
CONTROLE_HOVER = _P["CONTROLE_HOVER"]
CONTROLE_BORDA = _P["CONTROLE_BORDA"]
CAMPO = _P["CAMPO"]
NAV_SEL = _P["NAV_SEL"]
NAV_HOVER = _P["NAV_HOVER"]
ACENTO_SUAVE = _P["ACENTO_SUAVE"]    # fundo do ícone das seções e do que está escolhido
TEXTO = "#f3eee2"                  # claro de estrela, o mesmo do site
TEXTO2 = "#c3cbe0"
TEXTO3 = "#97a3c4"
RAIO = 10


def aplicar_paleta(acento):
    """Troca as cores de todas as janelas do Orion (chamado ao mudar o tema). Os módulos que importaram as
    cores pelo nome recebem as novas; as janelas abertas depois já saem com elas."""
    import sys
    novas = paleta(acento)
    for nome in ("orion_ui_widgets", "orion_config_ui", "orion_config_paginas", "orion_config_assistente"):
        mod = sys.modules.get(nome)
        for k, v in novas.items():
            if mod is not None and hasattr(mod, k):
                setattr(mod, k, v)


def acento_do_windows(padrao="#4cc2ff"):
    """Cor de destaque que você escolheu no Windows (a versão clara, que o Windows usa no modo escuro)."""
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent") as k:
            pal, _ = winreg.QueryValueEx(k, "AccentPalette")
        r, g, b = pal[4], pal[5], pal[6]            # "Light 2"
        return "#%02x%02x%02x" % (r, g, b)
    except Exception:
        return padrao


def constelacao_imagem(T, w, h, acesas=8, fundo=None, esc=0.40):
    """Órion desenhada em PIL: as `acesas` primeiras estrelas do caminho brilham, as outras ficam apagadas.
    Mintaka (a ponta do cinturão) é a âmbar."""
    from PIL import Image, ImageDraw, ImageFilter
    k = 3
    fundo = fundo or LATERAL
    m = orion_tema.mistura
    img = ceu_imagem(T, w, h, fundo, (0.5, 0.48), 0.42, max(10, w * h // 2600), (0.5, 0.5)).resize((w * k, h * k))
    luz = Image.new("RGB", img.size, "#000000")
    d, dl = ImageDraw.Draw(img), ImageDraw.Draw(luz)
    e = h * esc * k
    pts = [(w * k / 2 + x * e * 1.05, h * k / 2 + (y + 0.09) * e) for x, y, _, _ in orion_tema.ESTRELAS]
    on = set(CAMINHO[:acesas])
    for a, b in orion_tema.LINHAS:
        vivo = a in on and b in on
        d.line((*pts[a], *pts[b]), fill=m(fundo, T["acento"], 0.6 if vivo else 0.32), width=int(k * 1.2))
    for i, (x, y) in enumerate(pts):
        r = orion_tema.ESTRELAS[i][2] * e * 0.0115 + k
        cor = T["acento2"] if i == 5 else TEXTO
        if i == 5:
            r *= 1.45
        if i in on:
            dl.ellipse((x - r * 2.6, y - r * 2.6, x + r * 2.6, y + r * 2.6), fill=m("#000000", cor, 0.6))
        else:
            cor, r = m(fundo, TEXTO3, 0.75), r * 0.7
        d.ellipse((x - r, y - r, x + r, y + r), fill=cor)
    from PIL import ImageChops
    img = ImageChops.screen(img, luz.filter(ImageFilter.GaussianBlur(e * 0.045)))
    return img.resize((w, h), Image.LANCZOS)


CAMINHO = (1, 0, 2, 5, 4, 3, 6, 7)      # ordem em que as estrelas acendem (segue as linhas)
_ORBS = {}


def orb_imagem(T, R):
    """Orb do Orion (o ícone das Configurações) como imagem suavizada: desenhado 4x maior e reduzido, com
    brilho no centro e duas ondas. Guardado por tema e tamanho (desenhar custa uns ms; reaproveitar, nada)."""
    chave = (T["acento"], T["acento2"], T["painel"], int(R))
    if chave in _ORBS:
        return _ORBS[chave]
    import math
    from PIL import Image, ImageDraw, ImageFilter, ImageTk
    k = 4
    S = int(R * 2 * k) + 8
    c = S / 2
    Rk = R * k

    def rgb(h, a=255):
        return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5)) + (a,)
    m = orion_tema.mistura
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.ellipse((c - Rk, c - Rk, c + Rk, c + Rk), fill=rgb(m(T["painel"], T["acento"], 0.10)))
    # brilho do centro (borrado) por cima do fundo
    brilho = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    b = ImageDraw.Draw(brilho)
    for f, a in ((0.78, 70), (0.5, 110), (0.26, 200)):
        b.ellipse((c - Rk * f, c - Rk * f, c + Rk * f, c + Rk * f), fill=rgb(m(T["acento"], "#ffffff", 0.1), a))
    brilho = brilho.filter(ImageFilter.GaussianBlur(Rk * 0.16))
    img = Image.alpha_composite(img, brilho)
    d = ImageDraw.Draw(img)
    # duas ondas que dão a volta (a "folha" do orb): uma fina na cor 2 e uma mais grossa na cor do tema
    for n, (cor, larg, raio, fase) in enumerate(((T["acento2"], 0.035, 0.66, 1.3), (T["acento"], 0.06, 0.58, 0.2))):
        pts = []
        for i in range(181):
            th = i * math.pi / 90
            r = Rk * (raio + 0.07 * math.sin(3 * th + fase) + 0.035 * math.sin(5 * th - fase * 2))
            pts.append((c + r * math.cos(th), c + r * math.sin(th)))
        d.line(pts, fill=rgb(cor, 235), width=max(2, int(Rk * larg)), joint="curve")
    rn = Rk * 0.13
    d.ellipse((c - rn, c - rn, c + rn, c + rn), fill=rgb(m(T["acento"], "#ffffff", 0.75)))
    d.ellipse((c - Rk + k, c - Rk + k, c + Rk - k, c + Rk - k), outline=rgb(m(T["painel"], T["acento"], 0.55)),
              width=max(2, int(k * 1.4)))
    # recorta o que passou do círculo e reduz (a redução é que deixa as bordas lisas)
    mascara = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mascara).ellipse((c - Rk, c - Rk, c + Rk, c + Rk), fill=255)
    img.putalpha(Image.composite(img.getchannel("A"), mascara, mascara))
    lado = S // k
    _ORBS[chave] = ImageTk.PhotoImage(img.resize((lado, lado), Image.LANCZOS))
    return _ORBS[chave]


def folha_imagem(T, tam=64):
    """Ícone da janela de Configurações: uma pena (a "folha"), lisa e com o degradê do tema.
    Imagem PIL RGBA; desenhada 4x maior e reduzida para as bordas ficarem suaves."""
    import math
    from PIL import Image, ImageDraw
    k = 4
    S = tam * k

    def rgb(h, a=255):
        return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5)) + (a,)

    def ponto(t):            # espinha curva: de baixo à esquerda até em cima à direita
        x0, y0, cx, cy, x1, y1 = 0.16, 0.90, 0.30, 0.28, 0.88, 0.10
        x = (1 - t) ** 2 * x0 + 2 * (1 - t) * t * cx + t * t * x1
        y = (1 - t) ** 2 * y0 + 2 * (1 - t) * t * cy + t * t * y1
        dx = 2 * (1 - t) * (cx - x0) + 2 * t * (x1 - cx)
        dy = 2 * (1 - t) * (cy - y0) + 2 * t * (y1 - cy)
        n = math.hypot(dx, dy)
        return x * S, y * S, -dy / n, dx / n
    esq, dir_ = [], []
    for i in range(61):
        t = 0.22 + 0.78 * i / 60
        x, y, nx, ny = ponto(t)
        u = (t - 0.22) / 0.78
        larg = math.sin(math.pi * u ** 0.75) * S
        esq.append((x + nx * larg * 0.20, y + ny * larg * 0.20))
        dir_.append((x - nx * larg * 0.13, y - ny * larg * 0.13))
    mascara = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mascara).polygon(esq + dir_[::-1], fill=255)
    # degradê ao longo da pena: cor 2 do tema na base, cor do tema na ponta, um brilho no meio
    grad = Image.new("RGBA", (S, S))
    gd = ImageDraw.Draw(grad)
    m = orion_tema.mistura
    for yy in range(0, S, 2):
        f = 1 - yy / S
        cor = m(m(T["acento2"], T["acento"], f), "#ffffff", 0.18 * math.sin(math.pi * f))
        gd.rectangle((0, yy, S, yy + 2), fill=rgb(cor))
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    img.paste(grad, (0, 0), mascara)
    d = ImageDraw.Draw(img)
    # fendas da pena (cortes finos na cor do fundo) e a espinha clara
    for t, lado in ((0.45, 1), (0.62, -1), (0.76, 1)):
        x, y, nx, ny = ponto(t)
        d.line((x + nx * lado * S * 0.04, y + ny * lado * S * 0.04, x + nx * lado * S * 0.2,
                y + ny * lado * S * 0.2 - S * 0.03), fill=(0, 0, 0, 0), width=int(k * 1.2))
    espinha = [ponto(0.05 + 0.93 * i / 40)[:2] for i in range(41)]
    d.line(espinha, fill=rgb(m(T["acento"], "#ffffff", 0.75)), width=int(k * 2.2), joint="curve")
    return img.resize((tam, tam), Image.LANCZOS)


def desenhar_orb_leve(c, cx, cy, R, T, fase=0.6):
    """Desenha o orb parado num canvas (logo e prévias)."""
    c.delete("all")
    try:
        c.create_image(cx, cy, image=orb_imagem(T, R))
        return
    except Exception:
        pass
    _orb_vetor(c, cx, cy, R, T, fase)


def _orb_vetor(c, cx, cy, R, T, fase):
    """Orb desenhado só com o Canvas (se o Pillow falhar)."""
    import math
    c.create_oval(cx - R, cy - R, cx + R, cy + R, fill=T["painel"], outline="")
    for raio, f, cor in ((0.8, 0.09, T["acento"]), (0.58, 0.16, T["acento"]),
                         (0.36, 0.26, orion_tema.mistura(T["acento"], "#ffffff", 0.35))):
        c.create_oval(cx - R * raio, cy - R * raio, cx + R * raio, cy + R * raio,
                      fill=orion_tema.mistura(T["painel"], cor, f), outline="")
    for k, (cor, w) in enumerate(((T["acento2"], 1), (T["acento"], 2))):
        pts = []
        for i in range(48):
            th = i * math.pi / 24
            r = R * (0.6 - 0.04 * k) + R * 0.06 * (0.55 * math.sin(3 * th + fase * 2 + k) + 0.3 * math.sin(5 * th - fase * 3))
            pts += (cx + r * math.cos(th), cy + r * math.sin(th))
        c.create_polygon(*pts, smooth=True, fill="", outline=cor, width=w)
    rn = R * 0.09
    c.create_oval(cx - rn, cy - rn, cx + rn, cy + rn, fill=orion_tema.mistura(T["quente"], "#ffffff", 0.35), outline="")
    c.create_oval(cx - R + 1, cy - R + 1, cx + R - 1, cy + R - 1,
                  outline=orion_tema.mistura(T["borda"], T["acento"], 0.4), width=1.5)





# ============================================================
#  WIDGETS NO ESTILO WINDOWS 11
# ============================================================
_CANTOS = {}         # pedaços suavizados prontos; as cores são poucas e fixas, então a lista não cresce


def _cor(h, a=255):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5)) + (a,)


def _cantos(r, fill, outline, larg):
    """Os quatro cantos lisos (o Canvas do Tk não suaviza bordas): desenhados 8x maiores e reduzidos."""
    chave = (r, fill, outline, larg)
    if chave not in _CANTOS:
        from PIL import Image, ImageDraw, ImageTk
        k, L = 8, 2 * r
        img = Image.new("RGBA", (L * k, L * k), (0, 0, 0, 0))
        ImageDraw.Draw(img).ellipse((0, 0, L * k - 1, L * k - 1), fill=_cor(outline or fill))
        if outline:
            ImageDraw.Draw(img).ellipse((larg * k, larg * k, (L - larg) * k - 1, (L - larg) * k - 1),
                                        fill=_cor(fill) if fill else (0, 0, 0, 0))
        img = img.resize((L, L), Image.LANCZOS)
        _CANTOS[chave] = [ImageTk.PhotoImage(img.crop(q)) for q in ((0, 0, r, r), (r, 0, L, r), (0, r, r, L), (r, r, L, L))]
    return _CANTOS[chave]


def ret_arredondado(c, x1, y1, x2, y2, r, fill="", outline="", width=1, tags=(), **kw):
    """Retângulo com cantos lisos: quatro cantos prontos e o miolo reto (rápido em qualquer tamanho)."""
    x1, y1, x2, y2 = round(x1), round(y1), round(x2) + 1, round(y2) + 1
    r = int(min(r, (x2 - x1) // 2, (y2 - y1) // 2))
    if kw or r < 2 or not (fill or outline):
        return _ret_poligono(c, x1, y1, x2 - 1, y2 - 1, r, fill=fill, outline=outline, width=width, tags=tags, **kw)
    e = max(1, round(width)) if outline and outline != fill else 0
    ret = c.create_rectangle
    if fill:
        ret(x1 + r, y1, x2 - r, y2, fill=fill, outline="", tags=tags)
        ret(x1, y1 + r, x1 + r, y2 - r, fill=fill, outline="", tags=tags)
        ret(x2 - r, y1 + r, x2, y2 - r, fill=fill, outline="", tags=tags)
    if e:
        for q in ((x1 + r, y1, x2 - r, y1 + e), (x1 + r, y2 - e, x2 - r, y2), (x1, y1 + r, x1 + e, y2 - r),
                  (x2 - e, y1 + r, x2, y2 - r)):
            ret(*q, fill=outline, outline="", tags=tags)
    for img, x, y in zip(_cantos(r, fill, outline if e else "", e), (x1, x2 - r, x1, x2 - r), (y1, y1, y2 - r, y2 - r)):
        c.create_image(x, y, image=img, anchor="nw", tags=tags)


_BOLAS = {}


def bola(c, cx, cy, r, fill, outline="", brilho="", tags=()):
    """Círculo liso, com contorno ou um brilho em volta (a luz da estrela)."""
    chave = (r, fill, outline, brilho)
    if chave not in _BOLAS:
        from PIL import Image, ImageDraw, ImageFilter, ImageTk
        k, m = 8, r * 3 if brilho else r + 1
        L, meio = int(2 * m + 1), int(2 * m + 1) * k / 2
        img = Image.new("RGBA", (L * k, L * k), _cor(brilho or outline or fill or TEXTO, 0))
        if brilho:
            q = r * 1.5 * k
            ImageDraw.Draw(img).ellipse((meio - q, meio - q, meio + q, meio + q), fill=_cor(brilho, 150))
            img = img.filter(ImageFilter.GaussianBlur(r * 0.6 * k))
        d, q = ImageDraw.Draw(img), r * k
        d.ellipse((meio - q, meio - q, meio + q, meio + q), fill=_cor(outline or fill))
        if outline:
            q -= 1.2 * k
            d.ellipse((meio - q, meio - q, meio + q, meio + q), fill=_cor(fill) if fill else (0, 0, 0, 0))
        _BOLAS[chave] = ImageTk.PhotoImage(img.resize((L, L), Image.LANCZOS))
    return c.create_image(round(cx), round(cy), image=_BOLAS[chave], tags=tags)


def ceu_imagem(T, w, h, fundo, luz=(0.8, 0.0), forca=0.5, estrelas=40, raio=(0.55, 0.95), livre=0.0):
    """Um pedaço de céu: clarão azul suave que some no fundo e poucas estrelas pequenas (imagem PIL).
    `livre`: parte da esquerda sem estrelas, onde fica o texto."""
    import random
    from PIL import Image, ImageDraw
    m = orion_tema.mistura
    pw, ph = max(8, w // 8), max(8, h // 8)
    masc = Image.new("L", (pw, ph))
    pix = masc.load()
    for y in range(ph):
        for x in range(pw):
            d = ((x / pw - luz[0]) / raio[0]) ** 2 + ((y / ph - luz[1]) / raio[1]) ** 2
            pix[x, y] = int(255 * forca * max(0.0, 1 - d) ** 1.6)
    img = Image.composite(Image.new("RGB", (w, h), m("#31499a", T["acento"], 0.15)), Image.new("RGB", (w, h), fundo),
                          masc.resize((w, h), Image.BICUBIC))
    k, rnd = 3, random.Random(7)
    pontos = Image.new("L", (w * k, h * k), 0)
    d = ImageDraw.Draw(pontos)
    for _ in range(estrelas):
        x, y, q = (livre + (1 - livre) * rnd.random()) * w * k, rnd.random() ** 1.3 * h * k * 0.9, rnd.random()
        r = (0.45 + 0.6 * q * q) * k
        d.ellipse((x - r, y - r, x + r, y + r), fill=int(70 + 110 * q))
    return Image.composite(Image.new("RGB", (w, h), TEXTO), img, pontos.resize((w, h), Image.LANCZOS))


class Caixa(tk.Canvas):
    """Superfície arredondada com widgets dentro (`dentro`); `acender(cor)` troca a borda (foco)."""

    def __init__(self, pai, cor=None, largura=200, altura=34, raio=8, **kw):
        super().__init__(pai, bg=pai["bg"], highlightthickness=0, width=largura, height=altura, **kw)
        self.cor, self.raio, self.cor_borda = cor or CAMPO, raio, CONTROLE_BORDA
        self.dentro = tk.Frame(self, bg=self.cor)
        self.janela = self.create_window(raio, 3, anchor="nw", window=self.dentro)
        self.bind("<Configure>", lambda e: self._desenhar())

    def _desenhar(self):
        w, h = self.winfo_width(), self.winfo_height()
        if w < 10:
            return
        self.itemconfigure(self.janela, width=w - 2 * self.raio, height=h - 6)
        self.delete("f")
        ret_arredondado(self, 0, 0, w - 1, h - 1, self.raio, fill=self.cor, outline=self.cor_borda, tags="f")

    def acender(self, cor=None):
        self.cor_borda = cor or CONTROLE_BORDA
        self._desenhar()


def _ret_poligono(c, x1, y1, x2, y2, r, **kw):
    pts = [x1 + r, y1, x2 - r, y1, x2, y1, x2, y1 + r, x2, y2 - r, x2, y2,
           x2 - r, y2, x1 + r, y2, x1, y2, x1, y2 - r, x1, y1 + r, x1, y1]
    return c.create_polygon(pts, smooth=True, **kw)


_FONTES = {}


def _medir(fonte, texto):
    """Largura do texto em pixels (as fontes ficam guardadas: criar Font a cada desenho é caro)."""
    f = _FONTES.get(fonte)
    if f is None:
        f = _FONTES[fonte] = tkfont.Font(font=fonte)
    return f.measure(texto)


def animar(widget, duracao, passo, fim=None):
    """Chama passo(k) com k indo de 0 a 1 (desacelerando no fim) a cada quadro, por `duracao` segundos.
    Uma animação nova no mesmo widget cancela a anterior."""
    inicio = time.perf_counter()
    antiga = getattr(widget, "_animacao", None)
    if antiga:
        try:
            widget.after_cancel(antiga)
        except (tk.TclError, ValueError):
            pass

    def quadro():
        try:
            t = min(1.0, (time.perf_counter() - inicio) / duracao)
            passo(1 - (1 - t) ** 3)
            if t < 1.0:
                widget._animacao = widget.after(8, quadro)
            else:
                widget._animacao = None
                if fim:
                    fim()
        except tk.TclError:          # a janela fechou no meio
            pass
    quadro()


class Cartao(tk.Canvas):
    """Cartão com cantos arredondados (o 'quadrado cinza' das Configurações do Windows)."""

    def __init__(self, pai, cor=None, **kw):
        super().__init__(pai, bg=pai["bg"], highlightthickness=0, height=10, **kw)
        self.cor = cor = cor or CARTAO
        self.dentro = tk.Frame(self, bg=cor)
        self.janela = self.create_window(1, 1, anchor="nw", window=self.dentro)
        self.dentro.bind("<Configure>", self._ajustar)
        self.bind("<Configure>", self._ajustar)

    def _ajustar(self, _=None):
        w = self.winfo_width()
        h = self.dentro.winfo_reqheight() + 2
        if w < 10 or getattr(self, "_tam", None) == (w, h):
            return
        self._tam = (w, h)
        self.itemconfigure(self.janela, width=w - 2)
        self.configure(height=h)
        self.delete("fundo")
        ret_arredondado(self, 0, 0, w - 1, h - 1, RAIO, fill=self.cor, outline=BORDA, tags="fundo")
        self.tag_lower("fundo")


class PainelLinhas(tk.Canvas):
    """Painel de uma seção. No Windows cada widget do Tk é uma janela de verdade e criar cada uma custa caro,
    então título, descrição, separadores e o fundo arredondado são desenhados aqui; só os controles são widgets."""

    CAB = 34             # altura do título da seção (fica fora da superfície)

    def __init__(self, pai, icone=None, titulo=None, sub=None, acento=None):
        super().__init__(pai, bg=pai["bg"], highlightthickness=0, height=10)
        self.linhas = []
        self._pendente = None
        self._tam = None
        self.cab = None
        if titulo:
            self.cab = {"t": self.create_text(1, 0, text=titulo, anchor="nw", font=UI.titulo(14), fill=TEXTO),
                        "s": self.create_text(2, 27, text=sub or "", anchor="nw", font=UI.fonte(9), fill=TEXTO3)}
        self.bind("<Configure>", lambda e: self._agendar())

    def adicionar(self, titulo, descricao, cheio=False, icone=None):
        """Uma linha: título e descrição à esquerda, controle à direita. `cheio`: o controle ocupa a largura toda
        (grades de opções); sem título nem descrição, só ele."""
        ctrl = tk.Frame(self, bg=CARTAO)
        if icone:
            icone = self.create_text(34, 0, text=ICONES.get(icone, icone), font=UI.icone(14),
                                     fill=orion_tema.tema()["acento"])
        r = {"realce": None, "ic": icone, "x": 62 if icone else 20, "y0": 0, "y1": 0, "ctrl": ctrl, "cheio": cheio,
             "t": self.create_text(0, 0, text=titulo, anchor="nw", font=UI.fonte(10), fill=TEXTO) if titulo else None,
             "d": self.create_text(0, 0, text=descricao, anchor="nw", font=UI.fonte(9), fill=TEXTO3)
             if descricao else None,
             "win": self.create_window(0, 0, anchor="nw", window=ctrl)}
        ctrl.bind("<Configure>", lambda e: self._agendar())      # ex.: "Personalizado" abriu embaixo do seletor
        self.linhas.append(r)
        self._agendar()
        return r

    def _agendar(self):
        if self._pendente is None:
            self._pendente = self.after_idle(self._layout)

    def _layout(self):
        self._pendente = None
        W = self.winfo_width()
        if W < 50:
            return
        topo_sup = 0
        if self.cab:
            self.itemconfigure(self.cab["s"], width=max(120, W - 10))
            topo_sup = max(self.CAB, 27 + self._altura(self.cab["s"]) + 10)
        y = topo_sup + 6
        seps = []
        for n, r in enumerate(self.linhas):
            if n:
                seps.append(y)
            cw, ch = r["ctrl"].winfo_reqwidth(), r["ctrl"].winfo_reqheight()
            tem_texto = r["t"] is not None or r["d"] is not None
            # sem espaço para texto e controle lado a lado: o controle desce para baixo do texto
            empilhar = r["cheio"] or W - cw - 60 < 190
            tw = (W - 20 - r["x"]) if empilhar else min(520, W - cw - 40 - r["x"])
            th = dh = 0
            if r["t"] is not None:
                self.itemconfigure(r["t"], width=tw)
                th = self._altura(r["t"])
            if r["d"] is not None:
                self.itemconfigure(r["d"], width=tw)
                dh = self._altura(r["d"]) + (2 if th else 0)
            if empilhar:
                topo = y + 8
                yc = topo + (th + dh + 8 if tem_texto else 0)
                h = yc - y + ch + 8
                if r["cheio"]:
                    self.coords(r["win"], 20, yc)
                    self.itemconfigure(r["win"], width=W - 40)
                else:
                    self.coords(r["win"], 20, yc)
            else:
                h = max(26 + th + dh, ch + 20)
                topo = y + (h - th - dh) / 2
                self.coords(r["win"], W - 20 - cw, y + (h - ch) / 2)
            if r["t"] is not None:
                self.coords(r["t"], r["x"], topo)
            if r["d"] is not None:
                self.coords(r["d"], r["x"], topo + th + (2 if th else 0))
            if r["ic"]:
                self.coords(r["ic"], 34, y + h / 2)
            r["y0"], r["y1"] = y, y + h
            y += h
        H = int(y) + 6
        if int(self["height"]) != H:
            self.configure(height=H)
        H = max(H, self.winfo_height())          # esticado pela grade: o fundo vai até embaixo
        if self._tam != (W, H, seps):
            self._tam = (W, H, seps)
            self.delete("fundo")
            ret_arredondado(self, 0, topo_sup, W - 1, H - 1, RAIO, fill=CARTAO, outline="", tags="fundo")
            for ys in seps:
                self.create_line(self.linhas[-1]["x"], ys, W - 20, ys, fill=BORDA, tags="fundo")
            self.tag_lower("fundo")
            for f in self.find_withtag("fundo")[:1]:
                self.tag_lower(f)

    def _altura(self, item):
        b = self.bbox(item)
        return (b[3] - b[1]) if b else 0

    def passar(self, r):
        """Acende a linha clicável embaixo do mouse (None: apaga)."""
        self.delete("hov")
        if r is not None:
            ret_arredondado(self, 6, r["y0"] + 3, self.winfo_width() - 7, r["y1"] - 3, 8, fill=CARTAO_HOVER, tags="hov")
            self.tag_raise("hov", "fundo")
        for q in self.linhas:
            for w in (q["ctrl"], *q["ctrl"].winfo_children()):
                w.configure(bg=CARTAO_HOVER if q is r else CARTAO)

    def realcar(self, r, duracao=1.4):
        """Acende a linha por um instante (usado ao chegar pela busca) e apaga aos poucos."""
        W = self.winfo_width()
        self.delete("realce")
        _ret_poligono(self, 4, r["y0"] + 3, W - 4, r["y1"] - 3, 6, fill=CARTAO_HOVER, outline="", tags="realce")
        self.tag_raise("realce", "fundo")

        def passo(k):
            self.itemconfigure("realce", fill=orion_tema.mistura(CARTAO_HOVER, CARTAO, max(0.0, k * 1.6 - 0.6)))
        animar(self, duracao, passo, fim=lambda: self.delete("realce"))


def icone_plugin(p):
    """Glifo do plugin: "icone" do plugin.json é um nome de ICONES ou o próprio caractere."""
    v = str(p.get("icone") or "")
    return ICONES.get(v) or (v if len(v) == 1 else ICONES["plugins"])


class PainelPlugins(tk.Canvas):
    """Lista de plugins (um por linha: ícone, nome, selo, descrição e os controles à direita), num Canvas só.
    Clicar na linha (fora dos controles) chama `ao_abrir(plugin)`; `filtrar` esconde quem não combina com a busca."""

    def __init__(self, pai, acento, ao_abrir):
        super().__init__(pai, bg=pai["bg"], highlightthickness=0, height=10, cursor="hand2")
        self.acento, self.ao_abrir = acento, ao_abrir
        self.linhas, self._pendente, self._tam, self._sobre = [], None, None, None
        self.bind("<Configure>", lambda e: self._agendar())
        self.bind("<Motion>", lambda e: self._passar(self._em(e.y)))
        self.bind("<Leave>", lambda e: self._passar(None))
        self.bind("<Button-1>", self._clique)

    def adicionar(self, p, montar_ctrl):
        ctrl = tk.Frame(self, bg=CARTAO)
        montar_ctrl(ctrl)
        ok = p.get("verificado")
        r = {"p": p, "y0": 0, "y1": 0, "ctrl": ctrl, "visivel": True,
             "busca": " ".join(str(p.get(k, "")) for k in ("nome", "descricao", "autor", "id")).lower(),
             "fundo": self.create_rectangle(0, 0, 0, 0, fill=CARTAO, outline="", tags="linha"),
             "ic_f": self.create_rectangle(0, 0, 0, 0, fill=CONTROLE, outline=CONTROLE_BORDA),
             "ic": self.create_text(0, 0, text=icone_plugin(p), font=UI.icone(18), fill=self.acento),
             "t": self.create_text(0, 0, text=p.get("nome", p["id"]), anchor="nw", font=UI.fonte(11, "bold"), fill=TEXTO),
             "selo": self.create_text(0, 0, text=" Verificado" if ok else " Terceiro", anchor="nw",
                                      font=UI.fonte(8), fill=self.acento if ok else "#f0b86e"),
             "d": self.create_text(0, 0, text=p.get("descricao", ""), anchor="nw", font=UI.fonte(9), fill=TEXTO3),
             "sep": self.create_line(0, 0, 0, 0, fill=SEPARADOR),
             "win": self.create_window(0, 0, anchor="e", window=ctrl)}
        ctrl.bind("<Configure>", lambda e: self._agendar())
        self.linhas.append(r)
        self._agendar()
        return r

    def filtrar(self, texto):
        texto = texto.strip().lower()
        for r in self.linhas:
            r["visivel"] = not texto or all(pal in r["busca"] for pal in texto.split())
            estado = "normal" if r["visivel"] else "hidden"
            for k in ("fundo", "ic_f", "ic", "t", "selo", "d", "sep", "win"):
                self.itemconfigure(r[k], state=estado)
        self._tam = None
        self._agendar()
        return sum(r["visivel"] for r in self.linhas)

    def _agendar(self):
        if self._pendente is None:
            self._pendente = self.after_idle(self._layout)

    def _layout(self):
        self._pendente = None
        W = self.winfo_width()
        if W < 50:
            return
        y, primeiro = 1, True
        for r in self.linhas:
            if not r["visivel"]:
                continue
            cw, ch = r["ctrl"].winfo_reqwidth(), r["ctrl"].winfo_reqheight()
            tw = max(160, W - cw - 72 - 40)
            self.itemconfigure(r["d"], width=tw)
            b = self.bbox(r["t"])
            th = (b[3] - b[1]) if b else 18
            b = self.bbox(r["d"])
            dh = (b[3] - b[1]) if b else 0
            h = max(30 + th + 4 + dh, ch + 24, 76)
            self.coords(r["fundo"], 2, y + 2, W - 2, y + h - 2)
            self.coords(r["sep"], 18, y, W - 18, y)
            self.itemconfigure(r["sep"], state="hidden" if primeiro else "normal")
            self.coords(r["ic_f"], 18, y + h / 2 - 20, 58, y + h / 2 + 20)
            self.coords(r["ic"], 38, y + h / 2)
            topo = y + (h - th - 4 - dh) / 2
            self.coords(r["t"], 72, topo)
            b = self.bbox(r["t"])
            self.coords(r["selo"], (b[2] if b else 72) + 10, topo + 3)
            self.coords(r["d"], 72, topo + th + 4)
            self.coords(r["win"], W - 18, y + h / 2)
            r["y0"], r["y1"] = y, y + h
            y += h
            primeiro = False
        H = max(int(y) + 1, 12)
        if self._tam != (W, H):
            self._tam = (W, H)
            self.configure(height=H)
            self.delete("borda")
            ret_arredondado(self, 0, 0, W - 1, H - 1, RAIO, fill=CARTAO, outline=BORDA, tags="borda")
            self.tag_lower("borda")

    def _em(self, y):
        return next((r for r in self.linhas if r["visivel"] and r["y0"] <= y < r["y1"]), None)

    def _passar(self, r):
        if r is self._sobre:
            return
        antigo, self._sobre = self._sobre, r
        # só o contorno acende (o fundo fica igual para combinar com os controles, que são widgets)
        for linha, de, para in ((antigo, self.acento, CARTAO), (r, CARTAO, self.acento)):
            if linha is not None:
                item = linha["fundo"]
                animar_cor = (lambda k, i=item, a=de, b=para: self.itemconfigure(
                    i, outline=orion_tema.mistura(CARTAO, orion_tema.mistura(a, b, k), 0.45)))
                animar(linha["ctrl"], 0.12, animar_cor)

    def _clique(self, e):
        r = self._em(e.y)
        if r is not None:
            self.ao_abrir(r["p"])


class GradeTemas(tk.Canvas):
    """Temas da barra em cartões com uma miniatura da barra, tudo desenhado num Canvas só.
    Clicar aplica; o tema em uso fica com a borda acesa."""

    LARG, ALT, ESPACO = 196, 108, 12

    def __init__(self, pai, temas, acento, ao_escolher):
        super().__init__(pai, bg=pai["bg"], highlightthickness=0, height=self.ALT, cursor="hand2")
        self.temas, self.acento, self.ao_escolher = temas, acento, ao_escolher
        self.caixas, self.passando, self._cols = [], None, None
        self.atual = self._em_uso()
        import orion_barra as BARRA
        self.estilo_atual = BARRA.ler().get("estilo")       # a miniatura mostra o tema no seu estilo
        self.bind("<Configure>", lambda e: self._desenhar())
        self.bind("<Motion>", lambda e: self._passar(self._em(e.x, e.y)))
        self.bind("<Leave>", lambda e: self._passar(None))
        self.bind("<Button-1>", self._clique)

    def _em_uso(self):
        import orion_barra as BARRA
        b = BARRA.ler()
        for i, t in enumerate(self.temas):
            if t.get("cor_fundo") == b.get("cor_fundo") and t.get("cor_destaque") == b.get("cor_destaque"):
                return i
        return None

    def _em(self, x, y):
        for i, (x0, y0, x1, y1) in enumerate(self.caixas):
            if x0 <= x <= x1 and y0 <= y <= y1:
                return i
        return None

    def _passar(self, i):
        if i != self.passando:
            self.passando = i
            self._desenhar()

    def _clique(self, e):
        i = self._em(e.x, e.y)
        if i is not None:
            self.atual = i
            self._desenhar()
            self.ao_escolher(self.temas[i])

    def _desenhar(self):
        W = self.winfo_width()
        if W < 50:
            return
        L, A, E = self.LARG, self.ALT, self.ESPACO
        cols = max(1, (W + E) // (L + E))
        L = (W - (cols - 1) * E) // cols                     # os cartões ocupam a largura toda
        linhas = (len(self.temas) + cols - 1) // cols
        H = linhas * A + (linhas - 1) * E + 2
        if int(self["height"]) != H:
            self.configure(height=H)
        self.delete("all")
        self.caixas = []
        nomes_estilo = {"dock": "Dock", "win11": "Windows 11", "win10": "Windows 10", "classico": "Clássico",
                        "gnome": "GNOME", "minimal": "Minimal"}
        for i, t in enumerate(self.temas):
            x0, y0 = (i % cols) * (L + E), (i // cols) * (A + E) + 1
            x1, y1 = x0 + L, y0 + A
            self.caixas.append((x0, y0, x1, y1))
            sel, hov = i == self.atual, i == self.passando
            borda = self.acento if sel else (CONTROLE_BORDA if hov else BORDA)
            ret_arredondado(self, x0, y0, x1 - 1, y1 - 1, RAIO, fill=CARTAO_HOVER if hov else CARTAO, outline=borda,
                            width=2 if sel else 1)
            # miniatura: "papel de parede" e a barra com as cores do tema
            px0, py0, px1, py1 = x0 + 10, y0 + 10, x1 - 10, y0 + 58
            ret_arredondado(self, px0, py0, px1, py1, 6, fill="#2a3550", outline="")
            # manchas no "papel de parede": deixam ver a transparência da barra
            self.create_oval(px0 + 14, py0 + 8, px0 + 70, py1 - 2, fill="#4b6fb0", outline="")
            self.create_oval(px1 - 66, py0 + 14, px1 - 16, py1 - 4, fill="#b0607e", outline="")
            fundo = t.get("cor_fundo", "#101010")
            op = max(0.0, min(1.0, t.get("opacidade", 255) / 255))
            vidro = t.get("efeito_vidro")
            cor_barra = orion_tema.mistura("#2a3550", fundo, (0.2 if vidro else 0.35) + 0.65 * op)
            pont = "gray50" if op < 0.5 else ""      # barra quase transparente: deixa o fundo aparecer
            destaque = t.get("cor_destaque", self.acento)
            estilo = self.estilo_atual or t.get("estilo", "win10")
            n, tam = 5, 9
            if estilo in ("dock", "gnome", "minimal"):
                bw = n * (tam + 5) + 10
                bx0 = (px0 + px1) / 2 - bw / 2
                ret_arredondado(self, bx0, py1 - 22, bx0 + bw, py1 - 5, 6, fill=cor_barra, outline="", stipple=pont)
                ix, iy = bx0 + 7, py1 - 18
            else:
                self.create_rectangle(px0, py1 - 16, px1, py1, fill=cor_barra, outline="", stipple=pont)
                if vidro or t.get("linha_topo"):
                    self.create_line(px0, py1 - 16, px1, py1 - 16, fill=orion_tema.mistura(cor_barra, "#ffffff", 0.35))
                ix = ((px0 + px1) / 2 - n * (tam + 5) / 2) if estilo == "win11" else px0 + 8
                iy = py1 - 12.5
            for k in range(n):
                cx = ix + k * (tam + 5)
                c = destaque if k == 0 else t.get("cor_texto", "#cfd6e4")
                self.create_rectangle(cx, iy, cx + tam, iy + tam, fill=c, outline="")
                if k in (1, 2):
                    self.create_rectangle(cx + 2, iy + tam + 1.5, cx + tam - 2, iy + tam + 3, fill=destaque, outline="")
            self.create_text(x0 + 12, y0 + 64, text=t["nome"], anchor="nw", font=UI.fonte(10, "bold"), fill=TEXTO)
            sub = nomes_estilo.get(estilo, estilo) + (f"  ·  {t['fonte']}" if t.get("fonte") else "")
            self.create_text(x0 + 12, y0 + 85, text=sub, anchor="nw", font=UI.fonte(8),
                             fill=TEXTO3)
            if sel:
                self.create_text(x1 - 14, y0 + 79, text="\ue73e", font=UI.icone(10), fill=self.acento)


class GradeImagens(tk.Canvas):
    """Escolha por miniaturas (formatos do Iniciar, estilos da barra): um Canvas só, a escolhida com a borda acesa.
    `opcoes` = [(valor, nome, imagem PIL)]; clicar chama `ao_escolher(valor)`."""

    LARG, ESPACO = 196, 12

    def __init__(self, pai, opcoes, atual, acento, ao_escolher):
        super().__init__(pai, bg=pai["bg"], highlightthickness=0, height=150, cursor="hand2")
        from PIL import ImageTk
        self.opcoes, self.atual, self.acento, self.ao_escolher = opcoes, atual, acento, ao_escolher
        self.fotos = [ImageTk.PhotoImage(img) for _, _, img in opcoes]      # guardadas: o Tk não segura referência
        self.alt_img = opcoes[0][2].height if opcoes else 100
        self.caixas, self.passando = [], None
        self.bind("<Configure>", lambda e: self._desenhar())
        self.bind("<Motion>", lambda e: self._passar(self._em(e.x, e.y)))
        self.bind("<Leave>", lambda e: self._passar(None))
        self.bind("<Button-1>", self._clique)

    def _em(self, x, y):
        return next((i for i, (x0, y0, x1, y1) in enumerate(self.caixas) if x0 <= x <= x1 and y0 <= y <= y1), None)

    def _passar(self, i):
        if i != self.passando:
            self.passando = i
            self._desenhar()

    def _clique(self, e):
        i = self._em(e.x, e.y)
        if i is not None and self.opcoes[i][0] != self.atual:
            self.atual = self.opcoes[i][0]
            self._desenhar()
            self.ao_escolher(self.atual)

    def _desenhar(self):
        W = self.winfo_width()
        if W < 50:
            return
        L, E = self.LARG + 16, self.ESPACO
        A = self.alt_img + 42
        cols = max(1, (W + E) // (L + E))
        linhas = (len(self.opcoes) + cols - 1) // cols
        H = linhas * A + (linhas - 1) * E + 2
        if int(self["height"]) != H:
            self.configure(height=H)
        self.delete("all")
        self.caixas = []
        for i, (valor, nome, _img) in enumerate(self.opcoes):
            x0, y0 = (i % cols) * (L + E), (i // cols) * (A + E) + 1
            x1, y1 = x0 + L, y0 + A
            self.caixas.append((x0, y0, x1, y1))
            sel, hov = valor == self.atual, i == self.passando
            ret_arredondado(self, x0, y0, x1 - 1, y1 - 1, RAIO, fill=CARTAO_HOVER if hov else CARTAO,
                            outline=self.acento if sel else (CONTROLE_BORDA if hov else BORDA), width=2 if sel else 1)
            self.create_image(x0 + 8, y0 + 8, image=self.fotos[i], anchor="nw")
            self.create_text(x0 + 12, y1 - 17, text=nome, anchor="w", font=UI.fonte(10, "bold" if sel else "normal"),
                             fill=TEXTO if sel or hov else TEXTO2)
            if sel:
                self.create_text(x1 - 14, y1 - 17, text="", font=UI.icone(10), fill=self.acento)


def focavel(w, acao):
    """Tab chega no controle, Espaço ou Enter aciona, e um contorno mostra onde o foco está."""
    tk.Canvas.configure(w, takefocus=1, highlightthickness=2, highlightbackground=w["bg"], highlightcolor=TEXTO,
                        scrollregion=(0, 0, 4000, 400))
    w.xview_moveto(0)          # o desenho começa depois do contorno, sem cortar o canto
    w.yview_moveto(0)
    for t in ("<space>", "<Return>"):
        w.bind(t, lambda e: (acao(), "break")[1])


class Alternador(tk.Canvas):
    """Interruptor ligado/desligado (só a chave; a bolinha desliza e a cor acende)."""

    def __init__(self, pai, valor, ao_mudar, acento):
        super().__init__(pai, width=46, height=26, bg=pai["bg"], highlightthickness=0, cursor="hand2")
        self.valor, self.ao_mudar, self.acento = bool(valor), ao_mudar, acento
        self.pos = 1.0 if self.valor else 0.0
        self.bind("<Button-1>", self._clique)
        focavel(self, self._clique)
        self._desenhar()

    def _desenhar(self):
        p, m = self.pos, orion_tema.mistura
        self.delete("all")
        q = round(p * 8) / 8                 # poucas cores no caminho: cada uma é desenhada uma vez só
        ret_arredondado(self, 1, 1, 44, 24, 12, fill=m(CONTROLE, self.acento, q), outline=m(TEXTO3, self.acento, q))
        bola(self, 13 + 20 * p, 13, 7 + round(q * 2) / 2, m(TEXTO2, FUNDO, q))

    def _clique(self, _=None):
        self.valor = not self.valor
        a, b = self.pos, (1.0 if self.valor else 0.0)

        def passo(k):
            self.pos = a + (b - a) * k
            self._desenhar()
        animar(self, 0.16, passo)
        self.ao_mudar(self.valor)


class Deslizador(tk.Frame):
    """Controle deslizante (trilho fino + marcador com centro colorido)."""

    def __init__(self, pai, minimo, maximo, valor, passo, formato, ao_mudar, acento, largura=200):
        super().__init__(pai, bg=pai["bg"])
        self.min, self.max, self.passo = minimo, maximo, passo
        self.valor, self.formato, self.ao_mudar, self.acento = valor, formato, ao_mudar, acento
        self.L = largura
        self.rotulo = tk.Label(self, bg=pai["bg"], fg=TEXTO2, font=UI.fonte(10), width=7, anchor="e")
        self.rotulo.pack(side="left", padx=(0, 8))
        self.c = tk.Canvas(self, width=largura, height=24, bg=pai["bg"], highlightthickness=0, cursor="hand2")
        self.c.pack(side="left")
        self.c.bind("<Button-1>", self._arrastar)
        self.c.bind("<B1-Motion>", self._arrastar)
        self.c.bind("<ButtonRelease-1>", lambda e: self.ao_mudar(self.valor))
        self._desenhar()

    def _x(self):
        f = (self.valor - self.min) / (self.max - self.min)
        return 10 + f * (self.L - 20)

    def _desenhar(self):
        c, x = self.c, self._x()
        c.delete("all")
        c.create_line(10, 12, self.L - 10, 12, fill=CONTROLE_BORDA, width=4, capstyle="round")
        c.create_line(10, 12, x, 12, fill=self.acento, width=4, capstyle="round")
        bola(c, x, 12, 9, TEXTO)
        bola(c, x, 12, 5, self.acento)
        self.rotulo.configure(text=self.formato(self.valor))

    def _arrastar(self, e):
        f = max(0.0, min(1.0, (e.x - 10) / (self.L - 20)))
        v = self.min + f * (self.max - self.min)
        v = round(round(v / self.passo) * self.passo, 3)
        if v != self.valor:
            self.valor = v
            self._desenhar()


class Seletor(tk.Frame):
    """Opções com nome lado a lado (ex.: Pequeno · Médio · Grande). Se houver `personalizado`, ganha a opção
    "Personalizado", que mostra o ajuste fino só quando escolhida (o valor exato continua possível)."""

    def __init__(self, pai, opcoes, valor, ao_mudar, acento, personalizado=None):
        super().__init__(pai, bg=pai["bg"])
        self.opcoes, self.ao_mudar, self.acento, self.personalizado = list(opcoes), ao_mudar, acento, personalizado
        self.valor = valor
        self.rotulos = [r for r, _ in self.opcoes] + (["Personalizado"] if personalizado else [])
        self.fonte = UI.fonte(9)
        self.larg, self.xs, x = [], [], 3
        for r in self.rotulos:
            w = _medir(self.fonte, r) + 24
            self.xs.append(x)
            self.larg.append(w)
            x += w
        self.total = x + 3
        self.c = tk.Canvas(self, width=self.total, height=self.ALTURA, bg=pai["bg"], highlightthickness=0,
                           cursor="hand2")
        self.c.pack(anchor="e")
        self.c.bind("<Button-1>", lambda e: self._escolher(self._k(e.x)))
        self.c.bind("<Motion>", lambda e: self._passar(self._k(e.x)))
        self.c.bind("<Leave>", lambda e: self._passar(None))
        self.passando = None
        self.fino = tk.Frame(self, bg=pai["bg"])
        self.atual = self._indice(valor)
        self.sel = (self.xs[self.atual], self.larg[self.atual])      # posição do destaque (anima)
        self._desenhar()
        if self._e_personalizado(self.atual):
            self._abrir_fino()

    ALTURA = 32

    def _k(self, x):
        for k, (x0, w) in enumerate(zip(self.xs, self.larg)):
            if x < x0 + w:
                return k
        return len(self.xs) - 1

    def _passar(self, k):
        if k != self.passando:
            self.passando = k
            self._desenhar()

    def _desenhar(self):
        c, h = self.c, self.ALTURA
        c.delete("all")
        sx, sw = self.sel
        ret_arredondado(c, 0, 0, self.total - 1, h - 1, 9, fill=CONTROLE, outline=CONTROLE_BORDA)
        if self.passando is not None and self.passando != self.atual:
            x0, w = self.xs[self.passando], self.larg[self.passando]
            ret_arredondado(c, x0 + 1, 3, x0 + w - 1, h - 4, 7, fill=CONTROLE_HOVER, outline="")
        ret_arredondado(c, sx + 1, 3, sx + sw - 1, h - 4, 7, fill=orion_tema.mistura(CONTROLE, self.acento, 0.22),
                        outline=self.acento)
        for k, (x0, w) in enumerate(zip(self.xs, self.larg)):
            dentro = max(0, min(x0 + w, sx + sw) - max(x0, sx)) > w / 2          # o destaque está em cima
            cor = TEXTO if dentro or k == self.passando else TEXTO2
            c.create_text(x0 + w / 2, h / 2 - 1, text=self.rotulos[k], font=self.fonte, fill=cor)

    def _indice(self, valor):
        for i, (_, v) in enumerate(self.opcoes):
            if v == valor or (isinstance(v, float) and isinstance(valor, (int, float)) and abs(v - valor) < 1e-6):
                return i
        if self.personalizado:
            return len(self.opcoes)
        # sem "Personalizado": marca a opção mais próxima
        return min(range(len(self.opcoes)), key=lambda i: abs(self.opcoes[i][1] - valor)) if self.opcoes else 0

    def _e_personalizado(self, i):
        return self.personalizado is not None and i == len(self.opcoes)

    def _escolher(self, k):
        self.atual = k
        (a0, a1), (b0, b1) = self.sel, (self.xs[k], self.larg[k])

        def passo(t):
            self.sel = (a0 + (b0 - a0) * t, a1 + (b1 - a1) * t)
            self._desenhar()
        animar(self.c, 0.18, passo)
        if self._e_personalizado(k):
            self._abrir_fino()
            return
        self.fino.pack_forget()
        self.valor = self.opcoes[k][1]
        self.ao_mudar(self.valor)

    def _abrir_fino(self):
        if not self.fino.winfo_children():
            def mudou(v):
                self.valor = v
                self.ao_mudar(v)
            self.personalizado(self.fino, self.valor, mudou)
        self.fino.pack(anchor="e", pady=(8, 0))


class Botao(tk.Canvas):
    """Botão arredondado (desenhado uma vez; só redesenha ao passar o mouse)."""

    def __init__(self, pai, texto, comando, acento=None, largura=None, icone=None):
        self.acento, self.comando, self._texto, self.largura = acento, comando, texto, largura
        self.icone = ICONES.get(icone, icone) if icone else None
        self.fonte = UI.fonte(10, "bold" if acento else "normal")
        super().__init__(pai, bg=pai["bg"], highlightthickness=0, cursor="hand2", height=34, width=10)
        self._desenhar(False)
        self.bind("<Enter>", lambda e: self._desenhar(True))
        self.bind("<Leave>", lambda e: self._desenhar(False))
        self.bind("<Button-1>", lambda e: self.comando())
        focavel(self, lambda: self.comando())

    def _desenhar(self, hover):
        tw = _medir(self.fonte, self._texto) + (22 if self.icone else 0)
        w = int(self.largura * 9) if self.largura else tw + 36
        super().configure(width=w)
        self.delete("all")
        if self.acento:
            cor = orion_tema.tema()["acento2"]
            ret_arredondado(self, 1, 1, w - 2, 32, 8, fill=_clarear(cor, 0.25) if hover else cor)
            frente = FUNDO
        else:
            ret_arredondado(self, 1, 1, w - 2, 32, 8, fill=CONTROLE_HOVER if hover else CONTROLE, outline=CONTROLE_BORDA)
            frente = TEXTO
        x = (w - tw) / 2
        if self.icone:
            self.create_text(x, 17, text=self.icone, font=UI.icone(10), fill=frente, anchor="w")
            x += 22
        self.create_text(x, 17, text=self._texto, font=self.fonte, fill=frente, anchor="w")

    def configure(self, cnf=None, **kw):
        if "text" in kw:
            self._texto = kw.pop("text")
            self._desenhar(False)
        if cnf or kw:
            return super().configure(cnf, **kw)
    config = configure


class Escolhas(tk.Canvas):
    """Botões de escolha com ícone, num Canvas só. `opcoes` = [(rótulo, valor, ícone)]; o ícone é um nome de
    ICONES, um caractere ou uma imagem. Em linha (padrão) têm a largura do texto; com `bloco` (ícone em cima do
    nome) ou `colunas` ocupam a largura toda (empacote com fill="x"). Com `valor=None` são atalhos: nada fica
    marcado e o clique só chama `ao_mudar(valor)`."""

    ESPACO = 8

    def __init__(self, pai, opcoes, valor, ao_mudar, acento, bloco=False, colunas=None, alt=None, minimo=None):
        self.opcoes, self.valor, self.ao_mudar, self.acento = list(opcoes), valor, ao_mudar, acento
        self.bloco, self.colunas, self.minimo = bloco, colunas, minimo
        self.alt = alt or (76 if bloco else 38)
        self.fonte = UI.fonte(9 if bloco else 10)
        self.cheio = bool(bloco or colunas)
        self.caixas, self.passando = [], None
        super().__init__(pai, bg=pai["bg"], highlightthickness=0, height=self.alt, width=10, cursor="hand2")
        if not self.cheio:
            x = 0
            for rot, _, ic in self.opcoes:
                w = _medir(self.fonte, rot) + (26 if ic else 0) + 32
                self.caixas.append((x, 0, x + w, self.alt - 1))
                x += w + self.ESPACO
            self.configure(width=x - self.ESPACO + 1)
            self._desenhar()
        else:
            self.bind("<Configure>", lambda e: self._layout())
        self.bind("<Motion>", lambda e: self._passar(self._em(e.x, e.y)))
        self.bind("<Leave>", lambda e: self._passar(None))
        self.bind("<Button-1>", self._clique)

    def _layout(self):
        W, n, E = self.winfo_width(), len(self.opcoes), self.ESPACO
        if W < 40 or not n:
            return
        minimo = self.minimo or (64 if self.bloco else 150)
        cols = max(1, min(self.colunas or n, (W + E) // (minimo + E)))
        L = (W - (cols - 1) * E) / cols
        linhas = (n + cols - 1) // cols
        caixas = [((i % cols) * (L + E), (i // cols) * (self.alt + E), (i % cols) * (L + E) + L - 1,
                   (i // cols) * (self.alt + E) + self.alt - 1) for i in range(n)]
        if caixas == self.caixas:          # só a altura mudou (ou nada): o desenho continua valendo
            return
        self.caixas = caixas
        H = linhas * self.alt + (linhas - 1) * E
        if int(self["height"]) != H:
            self.configure(height=H)
        self._desenhar()

    def _em(self, x, y):
        return next((i for i, (x0, y0, x1, y1) in enumerate(self.caixas) if x0 <= x <= x1 and y0 <= y <= y1), None)

    def _passar(self, i):
        if i != self.passando:
            self.passando = i
            self._desenhar()

    def _clique(self, e):
        i = self._em(e.x, e.y)
        if i is None:
            return
        v = self.opcoes[i][1]
        if self.valor is not None:
            self.valor = v
            self._desenhar()
        self.ao_mudar(v)

    def _desenhar(self):
        self.delete("all")
        m = orion_tema.mistura
        for i, ((rot, v, ic), (x0, y0, x1, y1)) in enumerate(zip(self.opcoes, self.caixas)):
            sel = self.valor is not None and v == self.valor
            hov = i == self.passando
            if sel:
                fundo, borda = m(CONTROLE, self.acento, 0.13), self.acento
            else:
                fundo, borda = (CONTROLE_HOVER, m(CONTROLE_BORDA, self.acento, 0.3)) if hov else (CONTROLE, CONTROLE_BORDA)
            ret_arredondado(self, x0, y0, x1, y1, 10, fill=fundo, outline=borda, width=1.5 if sel else 1)
            cor_ic = self.acento if (sel or self.valor is None) else (TEXTO if hov else TEXTO2)
            cor_tx = TEXTO if (sel or hov or self.valor is None) else TEXTO2
            glifo = ICONES.get(ic, ic) if isinstance(ic, str) else None
            if self.bloco:
                cx = (x0 + x1) / 2
                if glifo:
                    self.create_text(cx, y0 + (y1 - y0) * 0.4, text=glifo, font=UI.icone(15), fill=cor_ic)
                elif ic is not None:
                    self.create_image(cx, y0 + (y1 - y0 - 18) / 2, image=ic)
                self.create_text(cx, y1 - 15, text=rot, font=self.fonte, fill=cor_tx)
            else:
                tw = _medir(self.fonte, rot) + (26 if ic else 0)
                x = x0 + 14 if self.colunas else (x0 + x1 - tw) / 2
                cy = (y0 + y1) / 2
                if glifo:
                    self.create_text(x + 8, cy, text=glifo, font=UI.icone(12), fill=cor_ic)
                    x += 26
                self.create_text(x, cy, text=rot, font=self.fonte, fill=cor_tx, anchor="w")


class Navegacao(tk.Canvas):
    """Menu lateral (grupos e páginas com ícone) num Canvas só. A página aberta fica numa pílula que desliza
    até a nova ao trocar; passar o mouse acende a linha."""
    ITEM, GRUPO = 38, 30

    def __init__(self, pai, grupos, acento, estrela, ao_escolher):
        super().__init__(pai, bg=pai["bg"], highlightthickness=0, cursor="hand2")
        self.acento, self.estrela, self.ao_escolher = acento, estrela, ao_escolher
        self.itens, self.atual, self.passando, self.y_sel = {}, None, None, None
        y = 2
        for titulo, itens in grupos:
            self.create_text(26, y + 18, text=titulo, anchor="w", fill=TEXTO3, font=UI.fonte(9))
            y += self.GRUPO
            for chave, nome in itens:
                self.itens[chave] = (y, self.create_text(36, y + self.ITEM / 2, text=ICONES.get(chave, ""),
                                                          font=UI.icone(12), fill=TEXTO3),
                                     self.create_text(62, y + self.ITEM / 2, text=nome, anchor="w",
                                                      font=UI.fonte(10), fill=TEXTO2))
                y += self.ITEM
        self.configure(height=y + 4)
        self.bind("<Configure>", lambda e: (self._pilula(self.y_sel), self._hover()))
        self.bind("<Motion>", lambda e: self._passar(self._em(e.y)))
        self.bind("<Leave>", lambda e: self._passar(None))
        self.bind("<Button-1>", lambda e: (lambda k: k and self.ao_escolher(k))(self._em(e.y)))

    def _em(self, y):
        return next((k for k, (y0, _, _) in self.itens.items() if y0 <= y < y0 + self.ITEM), None)

    def _passar(self, k):
        if k != self.passando:
            self.passando = k
            self._hover()
            self._cores()

    def _hover(self):
        self.delete("hov")
        k = self.passando
        if k is not None and k != self.atual:
            y = self.itens[k][0]
            ret_arredondado(self, 10, y + 2, self.winfo_width() - 10, y + self.ITEM - 2, 9, fill=NAV_HOVER, outline="",
                            tags="hov")
            self.tag_lower("hov")

    def _pilula(self, y):
        self.delete("sel")
        if y is None:
            return
        W = self.winfo_width()
        ret_arredondado(self, 10, y + 1, W - 10, y + self.ITEM - 1, 9, fill=NAV_SEL, outline="", tags="sel")
        bola(self, W - 26, y + self.ITEM / 2, 3, self.estrela, brilho=self.estrela, tags="sel")
        self.tag_lower("sel")

    def _cores(self):
        for k, (_, ic, tx) in self.itens.items():
            ativo = k == self.atual
            self.itemconfigure(ic, fill=self.acento if ativo else (TEXTO2 if k == self.passando else TEXTO3))
            self.itemconfigure(tx, fill=TEXTO if ativo or k == self.passando else TEXTO2)

    def selecionar(self, chave):
        """Marca a página (None: nenhuma, ex.: resultados da busca). A pílula desliza da antiga até a nova."""
        self.atual = chave
        self._cores()
        self._hover()
        if chave not in self.itens:
            self.y_sel = None
            self._pilula(None)
            return
        a, b = self.y_sel, self.itens[chave][0]
        if a is None or a == b:
            self.y_sel = b
            self._pilula(b)
            return

        def passo(k):
            self.y_sel = a + (b - a) * k
            self._pilula(self.y_sel)
        animar(self, 0.2, passo)


class Lista(tk.Canvas):
    """Caixa de seleção: mostra a opção em uso e abre um menu com as outras."""

    def __init__(self, pai, opcoes, valor, ao_mudar):
        super().__init__(pai, bg=pai["bg"], highlightthickness=0, width=190, height=34, cursor="hand2")
        self.opcoes, self.ao_mudar = opcoes, ao_mudar
        self.nome = dict(opcoes).get(valor, opcoes[0][1])
        self.menu = tk.Menu(self, tearoff=0, bg=CARTAO, fg=TEXTO, activebackground=CONTROLE_HOVER,
                            activeforeground=TEXTO, bd=0, font=UI.fonte(10))
        for chave, rotulo in opcoes:
            self.menu.add_command(label=rotulo, command=lambda k=chave, r=rotulo: self._escolher(k, r))
        self.bind("<Button-1>", lambda e: self._abrir())
        self.bind("<Enter>", lambda e: self._desenhar(True))
        self.bind("<Leave>", lambda e: self._desenhar())
        focavel(self, self._abrir)
        self._desenhar()

    def _abrir(self):
        self.menu.tk_popup(self.winfo_rootx(), self.winfo_rooty() + self.winfo_height())

    def _desenhar(self, hover=False):
        self.delete("all")
        ret_arredondado(self, 0, 0, 189, 33, 8, fill=CONTROLE_HOVER if hover else CONTROLE, outline=CONTROLE_BORDA)
        self.create_text(13, 17, text=self.nome, anchor="w", fill=TEXTO, font=UI.fonte(10))
        self.create_text(172, 17, text="\ue70d", fill=TEXTO2, font=UI.icone(8))

    def _escolher(self, chave, rotulo):
        self.nome = rotulo
        self._desenhar()
        self.ao_mudar(chave)


class Campo(Caixa):
    """Caixa de texto; a borda acende quando está em foco."""

    def __init__(self, pai, valor, ao_salvar, acento, largura=24, oculto=False):
        super().__init__(pai)
        self.var = tk.StringVar(value=valor)
        self.e = tk.Entry(self.dentro, textvariable=self.var, bg=CAMPO, fg=TEXTO, insertbackground=TEXTO,
                          relief="flat", bd=0, highlightthickness=0, font=UI.fonte(10), width=largura,
                          show="•" if oculto else "")
        self.e.pack(fill="both", expand=True, padx=3)
        self.configure(width=self.e.winfo_reqwidth() + 22)
        self.ao_salvar, self.acento, self.ultimo = ao_salvar, acento, valor
        self.e.bind("<FocusIn>", lambda e: self.acender(acento))
        self.e.bind("<FocusOut>", self._salvar)
        self.e.bind("<Return>", self._salvar)

    def _salvar(self, _=None):
        try:
            self.acender()
            v = self.var.get().strip()
        except tk.TclError:          # a aba foi trocada e a caixa já não existe
            return
        if v != self.ultimo:
            self.ultimo = v
            self.ao_salvar(v)


def _clarear(cor, t):
    r, g, b = (int(cor[i:i + 2], 16) for i in (1, 3, 5))
    return "#%02x%02x%02x" % tuple(int(x + (255 - x) * t) for x in (r, g, b))


class UI:
    familia = "Segoe UI"
    icones = "Segoe MDL2 Assets"

    @classmethod
    def preparar(cls, raiz):
        from pathlib import Path
        ttf = Path(__file__).resolve().parent.parent / "barra" / "temas" / "fontes" / "Outfit[wght].ttf"
        try:                                   # só para este programa (0x10): nada é instalado no Windows
            ctypes.windll.gdi32.AddFontResourceExW(str(ttf), 0x10, 0)
        except OSError:
            pass
        fams = set(tkfont.families(raiz))
        if "Segoe UI Variable Text" in fams:
            cls.familia = "Segoe UI Variable Text"
        if "Segoe UI Variable Display Semibold" in fams:
            cls.titulo_familia = "Segoe UI Variable Display Semibold"
        elif "Segoe UI Variable Display" in fams:
            cls.titulo_familia = "Segoe UI Variable Display"
        cls.titulo_familia = next((f for f in ("Outfit SemiBold", "Outfit Semibold", "Outfit Medium", "Outfit") if f in fams),
                                  cls.titulo_familia)
        if "Segoe Fluent Icons" in fams:
            cls.icones = "Segoe Fluent Icons"

    titulo_familia = "Segoe UI Semibold"

    @classmethod
    def fonte(cls, tam, peso="normal"):
        return (cls.familia, tam, peso)

    @classmethod
    def titulo(cls, tam):
        return (cls.titulo_familia, tam)

    @classmethod
    def icone(cls, tam=13):
        return (cls.icones, tam)


ICONES = {"temas": "\ue790", "geral": "", "voz": "", "escuta": "", "aparencia": "",
          "pastas": "", "chaves": "", "sobre": "", "pessoa": "",
          "robo": "", "windows": "", "pausa": "", "velocidade": "",
          "conversa": "", "mao": "", "mic": "", "tamanho": "",
          "legenda": "", "olho": "", "log": "", "pasta": "",
          "integracoes": "\ue71b", "sino": "\uea8f", "email": "\ue715", "camera": "\ue714",
          "rosto": "\ue77b", "zap": "\ue8bd",
          "barra": "\ue737", "plugins": "\uea86", "som": "\ue767", "teclado": "\ue765",
          "estrela": "\ue734", "serio": "\ue821", "engracado": "\ue76e", "raio": "\ue945", "coracao": "\ueb51",
          "galaxia": "\ue909", "leve": "\ue706", "nuvem": "\ue753", "escudo": "\uea18", "salvar": "\ue74e",
          "restaurar": "\ue777", "monitor": "\ue7f4", "relogio": "\ue823", "info": "\ue946", "energia": "\ue7e8"}




# ============================================================
#  BARRA DE TÍTULO INTEGRADA (estilo navegador / Windows 11)
# ============================================================
# O Windows continua dono da janela (Snap, sombra, Win+setas, arrastar até a borda): só tiramos a faixa
# da barra de título no WM_NCCALCSIZE e desenhamos o topo e os botões no tema do Orion.
_WM_NCCALCSIZE = 0x0083
_SUBCLASSPROC = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t,
                                   ctypes.c_ssize_t, ctypes.c_size_t, ctypes.c_size_t)


class _RECT(ctypes.Structure):
    _fields_ = [("l", ctypes.c_long), ("t", ctypes.c_long), ("r", ctypes.c_long), ("b", ctypes.c_long)]


class _WINDOWPOS(ctypes.Structure):
    _fields_ = [("hwnd", ctypes.c_void_p), ("depois", ctypes.c_void_p), ("x", ctypes.c_int), ("y", ctypes.c_int),
                ("cx", ctypes.c_int), ("cy", ctypes.c_int), ("flags", ctypes.c_uint)]


_GANCHOS = {}      # hwnd -> proc instalado. Nunca soltar: o Windows chama o proc até a janela acabar, e
#                    instalar de novo na mesma janela empilha procs (o antigo, se coletado, derruba o Orion)


def _sem_barra_do_windows(top):
    """Tira a barra de título do Windows mantendo as bordas de redimensionar, Snap e a sombra."""
    u, cc = ctypes.windll.user32, ctypes.windll.comctl32
    cc.DefSubclassProc.argtypes = (ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_ssize_t)
    cc.DefSubclassProc.restype = ctypes.c_ssize_t
    cc.SetWindowSubclass.argtypes = (ctypes.c_void_p, _SUBCLASSPROC, ctypes.c_size_t, ctypes.c_size_t)
    u.IsZoomed.argtypes = (ctypes.c_void_p,)
    hwnd = u.GetParent(top.winfo_id())
    if not hwnd or hwnd in _GANCHOS:
        return hwnd
    fixo = not any(top.resizable())
    sobra = [0]

    def proc(h, msg, wp, lp, _id, _dado):
        if msg == _WM_NCCALCSIZE and wp:
            r = _RECT.from_address(lp)
            topo, esq = r.t, r.l
            res = cc.DefSubclassProc(h, msg, wp, lp)
            # maximizada, a janela passa da tela pela espessura da borda: desconta isso em cima também
            r.t = topo + (r.l - esq if u.IsZoomed(h) else 0)
            return res
        if msg == 0x0046 and fixo:                                           # WINDOWPOSCHANGING
            # janela de tamanho fixo: o Tk soma a barra do Windows no tamanho; tira essa sobra de baixo
            wp_ = _WINDOWPOS.from_address(lp)
            if not wp_.flags & 0x0001:                                       # SWP_NOSIZE
                wp_.cy -= sobra[0]
        return cc.DefSubclassProc(h, msg, wp, lp)

    top._proc_titulo = _GANCHOS[hwnd] = _SUBCLASSPROC(proc)
    # quanto o Tk soma em cima (barra + borda do Windows), que agora não existe mais
    r = _RECT()
    u.AdjustWindowRectEx(ctypes.byref(r), u.GetWindowLongW(hwnd, -16), 0, u.GetWindowLongW(hwnd, -20))
    sobra[0] = -r.t
    cc.SetWindowSubclass(hwnd, top._proc_titulo, 0x0E10, 0)
    ctypes.windll.dwmapi.DwmSetWindowAttribute(hwnd, 20, ctypes.byref(ctypes.c_int(1)), 4)
    u.GetWindowRect(hwnd, ctypes.byref(r))
    # FRAMECHANGED; na janela fixa manda o tamanho atual de novo para o WINDOWPOSCHANGING tirar a sobra
    u.SetWindowPos(hwnd, 0, 0, 0, r.r - r.l, r.b - r.t, 0x0002 | 0x0004 | 0x0010 | 0x0020 | (0 if fixo else 0x0001))
    return hwnd


class BarraTitulo(tk.Canvas):
    """Topo da janela desenhado pelo Orion: título, arrastar, duplo clique maximiza, botões do Windows.
    Crie logo depois do Toplevel (antes de empacotar o resto) para ela ficar em cima."""
    ALT, LARG = 32, 46

    def __init__(self, top, bg=None, titulo="", minimizar=True, maximizar=True, altura=None):
        bg = bg or FUNDO
        if altura:
            self.ALT = altura
        super().__init__(top, height=self.ALT, bg=bg, highlightthickness=0, bd=0)
        self.top, self.bg = top, bg
        self.pack(side="top", fill="x")
        self.botoes = (["min"] if minimizar else []) + (["max"] if maximizar else []) + ["fechar"]
        self._sobre = None
        self._texto = self.create_text(14, self.ALT // 2, text=titulo, anchor="w", fill=TEXTO3, font=UI.fonte(9))
        self.hwnd = None
        top.update_idletasks()
        self._instalar()
        # o Tk recria a moldura (outra janela do Windows) ao mudar transient/resizable ou ao mostrar a janela
        top.bind("<Map>", lambda e: e.widget is top and self._instalar(), add="+")
        self.bind("<Configure>", lambda e: self._desenhar())
        top.bind("<Configure>", lambda e: e.widget is top and self._desenhar(), add="+")
        self.bind("<Motion>", lambda e: self._passar(self._botao_em(e.x)))
        self.bind("<Leave>", lambda e: self._passar(None))
        self.bind("<ButtonPress-1>", self._apertar)
        self.bind("<ButtonRelease-1>", self._soltar)
        self.bind("<Double-Button-1>", lambda e: self._botao_em(e.x) is None and self._alternar())
        self.bind("<ButtonRelease-3>", self._menu_sistema)

    def _instalar(self):
        try:
            h = ctypes.windll.user32.GetParent(self.top.winfo_id())
            if h and h != self.hwnd:
                self.hwnd = _sem_barra_do_windows(self.top)
        except Exception:
            pass

    def titulo(self, texto):
        self.itemconfigure(self._texto, text=texto)

    def cor(self, bg):
        """Troca a cor de fundo (o tema mudou)."""
        self.bg = bg
        self.configure(bg=bg)
        self._desenhar()

    def _botao_em(self, x):
        i = (self.winfo_width() - x) // self.LARG
        return self.botoes[len(self.botoes) - 1 - i] if 0 <= i < len(self.botoes) and x < self.winfo_width() else None

    def _desenhar(self):
        self.delete("bt")
        w, zoom = self.winfo_width(), self.top.state() == "zoomed"
        glifo = {"min": "", "max": "" if zoom else "", "fechar": ""}
        for i, b in enumerate(reversed(self.botoes)):
            x1 = w - i * self.LARG
            if b == self._sobre:
                cor = "#c42b1c" if b == "fechar" else orion_tema.mistura(self.bg, "#ffffff", 0.08)
                self.create_rectangle(x1 - self.LARG, 0, x1, self.ALT, fill=cor, outline="", tags="bt")
            self.create_text(x1 - self.LARG / 2, self.ALT / 2, text=glifo[b], font=(UI.icones, 8),
                             fill="#ffffff" if b == self._sobre else TEXTO2, tags="bt")

    def _passar(self, b):
        if b != self._sobre:
            self._sobre = b
            self._desenhar()

    def _apertar(self, e):
        self._apertado = self._botao_em(e.x)
        if self._apertado is None and self.hwnd:
            # o próprio Windows arrasta: Snap, Aero Shake e mover entre monitores continuam funcionando
            # Postar, não SendMessage: o Windows entra no laço de arrastar e o Tk chama Python lá dentro; se
            # isso acontecer ainda dentro deste clique (Python já ativo), o Python aborta e o Orion fecha.
            ctypes.windll.user32.ReleaseCapture()
            ctypes.windll.user32.PostMessageW(self.hwnd, 0x00A1, 2, 0)      # WM_NCLBUTTONDOWN, HTCAPTION

    def _soltar(self, e):
        b = self._botao_em(e.x)
        if b is None or b != getattr(self, "_apertado", None):
            return
        if b == "fechar":
            # SC_CLOSE: passa pelo WM_DELETE_WINDOW da janela, igual ao X do Windows
            ctypes.windll.user32.PostMessageW(self.hwnd, 0x0112, 0xF060, 0) if self.hwnd else self.top.destroy()
        elif b == "min":
            self.top.iconify()
        else:
            self._alternar()

    def _alternar(self):
        if "max" in self.botoes:
            self.top.state("normal" if self.top.state() == "zoomed" else "zoomed")

    def _menu_sistema(self, e):
        if not self.hwnd or self._botao_em(e.x):
            return
        # 0x0313 (o que o Windows usa para o menu da barra de título), postado: o laço do menu roda fora do Python
        ctypes.windll.user32.PostMessageW(self.hwnd, 0x0313, 0, (e.y_root & 0xFFFF) << 16 | (e.x_root & 0xFFFF))


# ============================================================
#  DIÁLOGO DE CONFIRMAÇÃO (estilo Windows 11)
# ============================================================
def confirmar(pai, titulo, texto, so_ok=False, acento="#8fd3ff", sim="Sim, liberar"):
    d = tk.Toplevel(pai)
    d.title("Mintaka")
    d.configure(bg=CARTAO)
    d.resizable(False, False)
    d.transient(pai)
    BarraTitulo(d, bg=CARTAO, titulo="Mintaka", minimizar=False, maximizar=False)
    d.grab_set()
    resultado = {"ok": False}
    tk.Label(d, text=titulo, bg=CARTAO, fg=TEXTO, font=UI.titulo(16), anchor="w").pack(
        fill="x", padx=24, pady=(22, 8))
    tk.Label(d, text=texto, bg=CARTAO, fg=TEXTO2, font=UI.fonte(10), justify="left", anchor="w",
             wraplength=440).pack(fill="x", padx=24, pady=(0, 20))
    rodape = tk.Frame(d, bg=FUNDO)
    rodape.pack(fill="x")

    def fim(ok):
        resultado["ok"] = ok
        d.destroy()

    if so_ok:
        Botao(rodape, "OK", lambda: fim(True), acento=acento, largura=10).pack(side="right", padx=24, pady=16)
    else:
        Botao(rodape, "Cancelar", lambda: fim(False), largura=10).pack(side="right", padx=(8, 24), pady=16)
        Botao(rodape, sim, lambda: fim(True), acento=acento).pack(side="right", pady=16)
    d.update_idletasks()
    x = pai.winfo_rootx() + (pai.winfo_width() - d.winfo_width()) // 2
    y = pai.winfo_rooty() + (pai.winfo_height() - d.winfo_height()) // 3
    d.geometry(f"+{max(0, x)}+{max(0, y)}")
    d.wait_window()
    return resultado["ok"]
