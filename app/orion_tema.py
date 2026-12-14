"""Temas e desenho da constelação do Orion (usado pelo app e pelas Configurações)."""
import config

TEMAS = {
    "gelo_dourado": dict(nome="Gelo e ouro", painel="#060a14", borda="#1a2a4a", neb=("#0e1e3d", "#132a52", "#241d3d"),
                         linha="#3e6fb3", estrela="#e6f2ff", quente="#ffc45e", fria="#9fd8ff",
                         acento="#8fd3ff", acento2="#ffc45e"),
    "nebulosa": dict(nome="Nebulosa", painel="#0b0612", borda="#3a1d4d", neb=("#2a0f3d", "#4a1650", "#163050"),
                     linha="#b061d6", estrela="#ffe6fa", quente="#ff8ad8", fria="#b9a4ff",
                     acento="#ff7ad9", acento2="#9d7bff"),
    "neon": dict(nome="Neon", painel="#03100b", borda="#0f3d2b", neb=("#062a1c", "#0a3d2a", "#08303a"),
                 linha="#1fc98a", estrela="#e0fff1", quente="#c6ff4d", fria="#39ffd1",
                 acento="#39ff9f", acento2="#00e0ff"),
    "supernova": dict(nome="Supernova", painel="#120604", borda="#4a1a0c", neb=("#3a1206", "#5a1c08", "#3d0f22"),
                      linha="#e0683a", estrela="#fff1de", quente="#ffd04d", fria="#ff8a5c",
                      acento="#ff7a3d", acento2="#ffd04d"),
}


def tema():
    return TEMAS.get(config.TEMA, TEMAS["gelo_dourado"])


def mistura(c1, c2, t):
    t = max(0.0, min(1.0, t))
    a = (int(c1[1:3], 16), int(c1[3:5], 16), int(c1[5:7], 16))
    b = (int(c2[1:3], 16), int(c2[3:5], 16), int(c2[5:7], 16))
    return "#%02x%02x%02x" % tuple(int(x + (y - x) * t) for x, y in zip(a, b))


# Constelação de Órion (x, y, tamanho, tipo) — y para baixo
ESTRELAS = [
    (0.02, -0.80, 1.6, "estrela"),   # Meissa (cabeça)
    (-0.42, -0.50, 3.0, "quente"),   # Betelgeuse
    (0.37, -0.43, 2.2, "estrela"),   # Bellatrix
    (-0.14, 0.05, 2.1, "cinto"),     # Alnitak
    (0.00, 0.00, 2.3, "cinto"),      # Alnilam
    (0.14, -0.05, 2.1, "cinto"),     # Mintaka
    (-0.32, 0.62, 2.1, "estrela"),   # Saiph
    (0.42, 0.56, 3.0, "fria"),       # Rigel
]
LINHAS = [(0, 1), (0, 2), (1, 3), (2, 5), (3, 4), (4, 5), (3, 6), (5, 7)]



def icone_imagem(tam=64):
    """Ícone do app (PIL) para a bandeja e a janela: o PNG pronto do tamanho pedido (os pequenos têm desenho próprio)."""
    from pathlib import Path
    from PIL import Image
    pasta = Path(__file__).resolve().parent / "icone"
    pronto = next((t for t in (16, 20, 24, 32, 40, 48, 64, 128) if t >= tam), 128)
    img = Image.open(pasta / f"{pronto}.png").convert("RGBA")
    return img if pronto == tam else img.resize((tam, tam), Image.LANCZOS)