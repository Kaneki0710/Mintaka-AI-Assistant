"""
Monta os dois instaladores: o do Orion (com a caixinha do Viewer) e o só do Viewer.

    python build_instalador.py [--saida PASTA]

1. Lê as versões (app/orion_caminhos.py e viewer/Cargo.toml) e os nomes (nomes.h)
2. Compila a barra e o Viewer (cargo) e o instalador.c duas vezes (precisa do Zig: pip install ziglang)
3. Gruda no final de cada .exe os arquivos: app/, barra/, ferramentas/, plugins/, Orion.exe, LEIA-ME.md e o Viewer
   (a pasta dados/ do usuário NUNCA entra: o instalador nunca mexe nela)
Resultado (na pasta principal ou em --saida): Instalar-<nome do app>-v<versao>.exe e <nome do Viewer>-Instalar-v<versao>.exe
"""
import argparse
import os
import re
import struct
import subprocess
import sys
from pathlib import Path

AQUI = Path(__file__).resolve().parent
RAIZ = AQUI.parent                       # pasta do repositório / do Orion
INCLUIR = ["app", "barra", "ferramentas", "plugins", "Orion.exe", "LEIA-ME.md"]
OFICIAIS = {"monitor_sistema"}           # plugins que vão no instalador (os temas já são do Orion, em barra/temas)
VIEWER = {"orion_viewer.exe": "viewer/target/release/orion_viewer.exe", "ffmpeg.exe": "viewer/ffmpeg/ffmpeg.exe",
          "FFMPEG_LICENCA.txt": "viewer/ffmpeg/FFMPEG_LICENCA.txt"}
PULAR = {"__pycache__", "dados", "_versao_antiga", "src", "target", ".cargo", ".ruff_cache"}


def versao():
    texto = (RAIZ / "app" / "orion_caminhos.py").read_text(encoding="utf-8")
    return re.search(r'VERSAO\s*=\s*"([^"]+)"', texto).group(1)


def versao_viewer():
    return re.search(r'^version\s*=\s*"([^"]+)"', (RAIZ / "viewer" / "Cargo.toml").read_text(encoding="utf-8"), re.M).group(1)


def nome(chave):
    return re.search(rf'^#define {chave} L"([^"]+)"', (AQUI / "nomes.h").read_text(encoding="utf-8"), re.M).group(1)


def arquivos():
    for item in INCLUIR:
        p = RAIZ / item
        if p.is_file():
            yield p
        elif p.is_dir():
            for f in sorted(p.rglob("*")):
                partes = f.relative_to(RAIZ).parts
                # plugins: só os que vêm com o Orion (os da loja instalados aqui não vão no instalador)
                if partes[0] == "plugins" and len(partes) > 2 and partes[1] not in OFICIAIS:
                    continue
                if f == RAIZ / "barra" / "orion_barra.exe":      # vai o que acabou de ser compilado (a da pasta pode estar em uso)
                    continue
                if f.is_file() and not (PULAR & set(partes)) and f.suffix not in (".pyc", ".log") and not f.name.endswith("_novo.exe"):
                    yield f
        else:
            sys.exit(f"Faltando: {p}")


def banner():
    """Céu do painel da esquerda do instalador, igual ao das Configurações (2x para telas com zoom).
    A constelação é desenhada pelo instalador por cima: ela acende conforme a instalação anda."""
    sys.path.insert(0, str(RAIZ / "app"))
    import orion_tema
    import orion_ui_widgets as ui
    T = orion_tema.TEMAS["gelo_dourado"]
    img = ui.ceu_imagem(T, 520, 1000, ui.paleta(T["acento"])["LATERAL"], (0.5, 0.4), 0.45, 60, (0.5, 0.4))
    img.save(AQUI / "banner.png", optimize=True)


def pacote(com_orion):
    """Arquivos grudados no .exe. Os do Viewer levam "@viewer\\" na frente (o instalador põe na pasta dele)."""
    lista = [(str(f.relative_to(RAIZ)).replace("/", "\\"), f) for f in arquivos()] if com_orion else []
    if com_orion:
        lista.append(("barra\\orion_barra.exe", RAIZ / "barra/target/release/orion_barra.exe"))
    lista += [("@viewer\\" + n, RAIZ / c) for n, c in VIEWER.items()]
    dados = bytearray(struct.pack("<I", len(lista)))
    for nome_arq, f in lista:
        rel, conteudo = nome_arq.encode("utf-16-le"), f.read_bytes()
        for p in (str(Path.home()), str(RAIZ)):              # nada de caminho deste PC no que vai para as pessoas
            if any(v.encode(c) in conteudo for v in (p, p.replace("\\", "/")) for c in ("utf-8", "utf-16-le")):
                sys.exit(f"{f} tem dentro um caminho deste computador")
        dados += struct.pack("<H", len(rel) // 2) + rel + struct.pack("<I", len(conteudo)) + conteudo
        print(f"  + {nome_arq}  ({len(conteudo):,} bytes)")
    return bytes(dados)


def compilar():
    """Barra e Viewer. O Rust grava nos .exe o caminho das bibliotecas, com o nome do usuário: troca por um neutro."""
    flags = "\x1f".join(f"--remap-path-prefix={p}={n}" for p, n in ((Path.home(), "~"), (RAIZ, "orion")))
    for pasta in ("barra", "viewer"):
        subprocess.run(["cargo", "build", "--release"], check=True, cwd=RAIZ / pasta, env={**os.environ, "CARGO_ENCODED_RUSTFLAGS": flags})


def montar(so_viewer, pasta):
    v, vv = versao(), versao_viewer()
    titulo, numero = (nome("NOME_VIEWER"), vv) if so_viewer else (nome("NOME"), v)
    print(f"\n{titulo} {numero}")
    base = AQUI / "instalador_base.exe"
    rc = ",".join((re.findall(r"\d+", numero) + ["0"] * 4)[:4])
    gerado = AQUI / "_gerado.h"          # para o .rc (o zig não repassa os -D para ele)
    gerado.write_text(f"#define SO_VIEWER {int(so_viewer)}\n#define VERSAO_RC {rc}\n", encoding="utf-8")
    subprocess.run([sys.executable, "-m", "ziglang", "cc", "-target", "x86_64-windows-gnu", "-O2", "-municode",
                    "-Wl,--subsystem,windows", f'-DVERSAO=L"{v}"', f'-DVERSAO_VIEWER=L"{vv}"', f"-DSO_VIEWER={int(so_viewer)}",
                    "-o", str(base), str(AQUI / "instalador.c"), str(AQUI / "instalador.rc"),
                    "-lole32", "-luuid", "-lshell32", "-lcomctl32", "-ladvapi32", "-lgdi32", "-luser32", "-lgdiplus", "-lshlwapi"], check=True, cwd=AQUI)
    gerado.unlink()
    p = pacote(not so_viewer)
    # o do Viewer não começa com "Instalar": o Orion até a 1.0.4 se atualiza com o primeiro .exe da lista
    t = titulo.replace(" ", "-")
    saida = pasta / (f"{t}-Instalar-v{numero}.exe" if so_viewer else f"Instalar-{t}-v{numero}.exe")
    saida.write_bytes(base.read_bytes() + p + struct.pack("<I", len(p)) + b"ORIONPK1")
    base.unlink()
    print(f"Pronto: {saida}  ({saida.stat().st_size / 1024:.0f} KB)")


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--saida", type=Path, default=RAIZ)
    pasta = a.parse_args().saida.resolve()
    pasta.mkdir(parents=True, exist_ok=True)
    compilar()
    banner()
    montar(False, pasta)
    montar(True, pasta)


if __name__ == "__main__":
    main()
