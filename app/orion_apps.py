"""Os programas instalados no PC, para abrir pelo nome falado (mesmo com o nome saindo meio errado da transcrição).

Junta a lista do config.py, os atalhos do Menu Iniciar e da Área de Trabalho e os apps da Loja da Microsoft.
"""
import json
import os
import re
import subprocess
import sys
import threading
import time
from difflib import SequenceMatcher
from pathlib import Path

import config
import orion_caminhos as CAMINHOS

ARQ_LOJA = CAMINHOS.DADOS / "apps_loja.json"          # apps da Loja (pedir ao Windows demora ~1 s)
ARQ_APELIDOS = CAMINHOS.DADOS / "apps_apelidos.json"  # o que ele entendeu -> o app certo (você confirmou uma vez)
VALIDADE = 300                                        # segundos até olhar o Menu Iniciar de novo

CERTEZA = 0.92           # daqui para cima abre direto
EXATO = 0.93             # nome certo, pedaço do nome ou mesmo som (sem isso, "abre a porta" abria o jogo Portal)
PARECIDO = 0.70          # daqui para cima pergunta "você quis dizer X?"

# jeitos de falar -> como aparece no Menu Iniciar (só vale se estiver instalado)
APELIDOS = {
    "vscode": ["visual studio code", "vs code"], "vs code": ["visual studio code"], "code": ["visual studio code", "vs code"],
    "visual studio": ["visual studio code", "vs code"], "visa studio code": ["visual studio code", "vs code"],
    "visual studio code": ["vs code"],
    "zap": ["whatsapp"], "whats": ["whatsapp"], "zapzap": ["whatsapp"], "wpp": ["whatsapp"],
    "navegador": ["microsoft edge", "google chrome", "firefox"], "edge": ["microsoft edge"],
    "explorador": ["explorador de arquivos"], "meus arquivos": ["explorador de arquivos"],
    "task manager": ["gerenciador de tarefas"], "gerenciador": ["gerenciador de tarefas"],
    "notepad": ["bloco de notas"], "bloco de nota": ["bloco de notas"], "calculador": ["calculadora"],
    "obs": ["obs studio"], "prompt": ["prompt de comando"], "cmd": ["prompt de comando"],
}
_FORA = re.compile(r"\b(uninstall|desinstal\w*|remover|readme|leia ?me|help|ajuda|manual|documentation|documentacao|"
                   r"release notes|website|web site|license|licenca|faqs?|module docs|setup|repair)\b")
_VAZIAS = {"o", "a", "os", "as", "do", "da", "de", "meu", "minha", "app", "aplicativo", "programa", "jogo", "um", "uma"}

_TRAVA = threading.Lock()
_APPS = {"quando": 0.0, "lista": []}                  # lista: (nome normalizado, nome bonito, alvo)


def _J():
    return sys.modules.get("jarvis") or sys.modules["__main__"]


def _norm(t):
    return " ".join(_J()._normalizar(t).split())


def _som(t):
    """Compacta pelo som, do jeito que um brasileiro fala: "estim" = "steam", "kalkulador" = "calculador"."""
    t = re.sub(r"[^a-z0-9]", "", t)
    for de, para in (("ph", "f"), ("sh", "x"), ("ch", "x"), ("th", "t"), ("ck", "c"), ("qu", "c"), ("ee", "i"),
                     ("ea", "i"), ("oo", "u"), ("ai", "e"), ("ay", "e"), ("ou", "o"), ("k", "c"), ("q", "c"),
                     ("y", "i"), ("w", "u"), ("z", "s"), ("h", "")):
        t = t.replace(de, para)
    t = re.sub(r"(.)\1+", r"\1", t)
    return re.sub(r"^s(?=[bcdfgklmnpqrtv])", "es", t)


def nota(falado, nome):
    """0 a 1: o quanto o que ele ouviu parece com o nome do app. Os dois já normalizados."""
    a, b = falado.replace(" ", ""), nome.replace(" ", "")
    if not a or not b:
        return 0.0
    if a == b:
        return 1.0
    pa, pb = falado.split(), nome.split()
    if len(a) >= 3 and all(p in pb for p in pa):             # "chrome" em "google chrome"
        return 0.95 - 0.004 * len(pb)
    if len(pb) >= 2 and len(b) >= 6 and all(p in pa for p in pb) and len(pa) <= len(pb) + 1:
        return 0.93
    if min(len(a), len(b)) < 4:
        return 0.0
    if len(pa) >= 2 and all(any(p == w or (len(p) >= 5 and SequenceMatcher(None, p, w).ratio() >= 0.85) for w in pb)
                            for p in pa):                    # "amd adrenaline" em "amd software adrenalin edition"
        return 0.93
    sa, sb = _som(a), _som(b)
    if sa == sb:
        return 0.93
    r = max(SequenceMatcher(None, a, b).ratio(), SequenceMatcher(None, sa, sb).ratio())
    if a[:3] == b[:3]:
        r += 0.05
    if abs(len(a) - len(b)) > max(len(a), len(b)) * 0.4:
        r -= 0.15
    return min(r, 0.92)


# ---------- montar a lista ----------
def _pastas_de_atalhos():
    menu = r"Microsoft\Windows\Start Menu\Programs"
    candidatas = [Path(os.path.expandvars(r"%ProgramData%")) / menu, Path(os.path.expandvars(r"%APPDATA%")) / menu]
    area = config.PASTAS.get("area de trabalho")
    soltas = [Path(area)] if area else []
    soltas.append(Path(os.path.expandvars(r"%PUBLIC%")) / "Desktop")
    return candidatas, soltas


def _atalhos():
    achados = []
    menus, soltas = _pastas_de_atalhos()
    for pasta in menus + soltas:
        if not pasta.is_dir():
            continue
        for raiz, dirs, arqs in os.walk(pasta):
            if pasta in soltas:
                dirs[:] = []
            for nome in arqs:
                base, ext = os.path.splitext(nome)
                if ext.lower() in (".lnk", ".url", ".appref-ms"):
                    achados.append((base, os.path.join(raiz, nome)))
    return achados


def _loja(atualizar=False):
    """Apps da Loja da Microsoft (não têm arquivo de atalho). Guarda em disco porque o PowerShell demora."""
    if not atualizar:
        try:
            return [tuple(x) for x in json.loads(ARQ_LOJA.read_text(encoding="utf-8"))]
        except (OSError, ValueError):
            return []
    r = subprocess.run(
        ["powershell", "-NoProfile", "-Command",
         "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | Where-Object { $_.AppID -like '*!*' } | "
         "Select-Object Name, AppID | ConvertTo-Json -Compress"],
        capture_output=True, timeout=40, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    dados = json.loads(r.stdout.decode("utf-8", "replace") or "[]")
    dados = [dados] if isinstance(dados, dict) else dados
    apps = [(d["Name"], "shell:AppsFolder\\" + d["AppID"]) for d in dados if d.get("Name")]
    ARQ_LOJA.write_text(json.dumps(apps, ensure_ascii=False), encoding="utf-8")
    return apps


def _montar():
    vistos, lista = set(), []
    for nome, alvo in [(k, None) for k in config.PROGRAMAS] + _atalhos() + _loja():
        n = _norm(nome)
        if not n or n in vistos or _FORA.search(n):
            continue
        vistos.add(n)
        lista.append((n, nome, alvo))
    return lista


def lista(nova=False):
    with _TRAVA:
        if nova or not _APPS["lista"] or time.time() - _APPS["quando"] > VALIDADE:
            _APPS.update(lista=_montar(), quando=time.time())
        return _APPS["lista"]


def preparar():
    """Roda uma vez em segundo plano quando o Orion abre."""
    try:
        _loja(atualizar=True)
        lista(nova=True)
    except Exception as e:
        _J().log(f"apps instalados: {e!r}")


def testar_com(nomes):
    """Só para os testes: troca a lista pelos programas do config mais estes nomes."""
    _APPS.update(quando=time.time() + 1e9,
                 lista=[(_norm(k), k, None) for k in config.PROGRAMAS] + [(_norm(k), k, v) for k, v in nomes.items()])


# ---------- procurar e abrir ----------
def _limpar(nome):
    palavras = _norm(nome).split()
    uteis = [p for p in palavras if p not in _VAZIAS]
    return " ".join(uteis or palavras)


def achar(nome):
    """(nota, (nome normalizado, nome bonito, alvo)) do app mais parecido, ou (0, None)."""
    falado = _limpar(nome)
    if not falado:
        return 0.0, None
    apps = lista()
    aprendido = _J().carregar_json(ARQ_APELIDOS, {}).get(falado)
    for opcao in [aprendido, falado, *APELIDOS.get(falado, [])]:
        certo = next((a for a in apps if opcao and a[0] == _norm(opcao)), None)
        if certo:
            return 1.0, certo
    melhor, melhor_nota = None, 0.0
    for a in apps:
        n = nota(falado, a[0])
        if n > melhor_nota:
            melhor, melhor_nota = a, n
    return melhor_nota, melhor


def aprender(falado, app):
    J = _J()
    dados = J.carregar_json(ARQ_APELIDOS, {})
    dados[_limpar(falado)] = app[1]
    J.salvar_json(ARQ_APELIDOS, dados)


def _abrir_do_config(chave):
    """Programa da lista do config.py. Devolve False se o caminho escrito lá não existe neste PC."""
    cmd = os.path.expandvars(config.PROGRAMAS[chave])
    if os.path.exists(cmd):
        os.startfile(cmd)
        return True
    exe = re.match(r"([A-Za-z]:\\.+?\.exe)", cmd)
    if exe and not os.path.exists(exe.group(1)):
        return False
    subprocess.Popen(cmd, shell=True)
    return True


def abrir(app):
    """Abre de verdade. Devolve a frase para falar."""
    n, bonito, alvo = app
    try:
        if alvo is None:
            chave = next(k for k in config.PROGRAMAS if _norm(k) == n)
            if not _abrir_do_config(chave):
                outros = [a for a in lista() if a[2]]
                certo = max(outros, key=lambda a: nota(n, a[0]), default=None)
                for opcao in APELIDOS.get(n, []):
                    certo = next((a for a in outros if a[0] == opcao), certo)
                if not certo or nota(n, certo[0]) < CERTEZA and certo[0] not in APELIDOS.get(n, []):
                    return f"Não achei o {bonito} instalado neste PC."
                alvo = certo[2]
        if alvo and alvo.startswith("shell:"):
            subprocess.Popen(["explorer.exe", alvo])
        elif alvo:
            os.startfile(alvo)
        return f"Abrindo {bonito}."
    except Exception as e:
        return f"Erro ao abrir {bonito}: {e}"
