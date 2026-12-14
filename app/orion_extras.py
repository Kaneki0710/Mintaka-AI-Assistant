"""
Mais recursos do Orion (v0.3.2):
agenda, listas, cronômetro, encomendas, WhatsApp, e-mail, notificações do Windows, "bom dia",
cotação de moedas, OBS, organizar pastas, atualização automática, personalidade, webcam,
resumir links/vídeos/PDFs, modo tradutor, instalar programas, conversas antigas,
avisos automáticos e reconhecer a voz do dono.

O jarvis.py registra tudo daqui (FUNCOES, FERRAMENTAS, GRUPOS, SIMPLES, REGRAS, comando_local).
Tudo que é pesado (OBS, webcam, PDF, YouTube) só é importado quando for usado.
"""
import base64
import ctypes
import datetime
import fnmatch
import html
import io
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

import config

SEM_JANELA = getattr(subprocess, "CREATE_NO_WINDOW", 0)
API_RELEASES = "https://api.github.com/repos/Kaneki0710/Mintaka-AI-Assistant/releases"


def _J():
    return sys.modules.get("jarvis") or sys.modules["__main__"]


def _R():
    return _J().RECURSOS


def _f(nome, desc, props, obrig):
    return {"type": "function", "function": {
        "name": nome, "description": desc,
        "parameters": {"type": "object", "properties": props, "required": obrig}}}


def _norm(t):
    return re.sub(r"\s+", " ", _J()._normalizar(str(t or ""))).strip()


def _sem_acento(t):
    """Minúsculas e sem acento, mas mantendo / - : . * (o _norm troca tudo isso por espaço)."""
    import unicodedata
    t = unicodedata.normalize("NFD", str(t or "").lower())
    return "".join(c for c in t if unicodedata.category(c) != "Mn").strip()


def _dados(nome):
    return _J().DADOS / nome


def _ler(nome, padrao):
    return _J().carregar_json(_dados(nome), padrao)


def _gravar(nome, valor):
    _J().salvar_json(_dados(nome), valor)


def _baixar(url, timeout=12, cabecalhos=None):
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (Mintaka)", **(cabecalhos or {})})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def _garantir(modulo, pacote):
    """Importa um pacote; se não tiver, instala na hora (só na primeira vez que o recurso é usado)."""
    import importlib
    try:
        return importlib.import_module(modulo)
    except ImportError:
        pass
    exe = sys.executable
    if exe.lower().endswith("pythonw.exe"):
        exe = exe[:-5] + ".exe"                       # pythonw não mostra erros do pip
    _J().log(f"instalando {pacote} (primeiro uso)")
    r = subprocess.run([exe, "-m", "pip", "install", "--disable-pip-version-check", "-q", pacote],
                       capture_output=True, timeout=600, creationflags=SEM_JANELA)
    if r.returncode != 0:
        _J().log(f"pip {pacote} falhou: {r.stderr.decode(errors='replace')[-400:]}")
        raise RuntimeError(f"não consegui instalar o {pacote}")
    importlib.invalidate_caches()
    return importlib.import_module(modulo)


def _apertar(*vks):
    """Aperta e solta teclas (códigos virtuais do Windows)."""
    u = ctypes.windll.user32
    for vk in vks:
        u.keybd_event(vk, 0, 0, 0)
    for vk in reversed(vks):
        u.keybd_event(vk, 0, 2, 0)


def _titulo_da_frente():
    u = ctypes.windll.user32
    h = u.GetForegroundWindow()
    buf = ctypes.create_unicode_buffer(512)
    u.GetWindowTextW(h, buf, 512)
    return h, buf.value


def _exe_da_frente():
    u, k = ctypes.windll.user32, ctypes.windll.kernel32
    pid = ctypes.c_ulong()
    u.GetWindowThreadProcessId(u.GetForegroundWindow(), ctypes.byref(pid))
    h = k.OpenProcess(0x1000, False, pid.value)
    if not h:
        return ""
    try:
        buf = ctypes.create_unicode_buffer(1024)
        n = ctypes.c_ulong(1024)
        if k.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(n)):
            return Path(buf.value).name.lower()
    finally:
        k.CloseHandle(h)
    return ""


# ============================================================
#  DATAS ("hoje", "amanhã", "sexta", "25/12")
# ============================================================
DIAS_SEMANA = ["segunda", "terca", "quarta", "quinta", "sexta", "sabado", "domingo"]
NOMES_DIAS = ["segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo"]


def _dia(texto):
    """Converte o jeito falado num dia. Vazio = hoje. None se não entender."""
    hoje = datetime.date.today()
    d = _sem_acento(texto)
    if not d or d in ("hoje", "hj"):
        return hoje
    if "depois de amanha" in d:
        return hoje + datetime.timedelta(days=2)
    if "amanha" in d:
        return hoje + datetime.timedelta(days=1)
    if "ontem" in d:
        return hoje - datetime.timedelta(days=1)
    m = re.search(r"(\d{4})-(\d{2})-(\d{2})", d)
    if m:
        return datetime.date(int(m.group(1)), int(m.group(2)), int(m.group(3)))
    m = re.search(r"\b(\d{1,2})/(\d{1,2})(?:/(\d{2,4}))?", d)
    if m:
        ano = int(m.group(3)) if m.group(3) else hoje.year
        ano += 2000 if ano < 100 else 0
        try:
            dia = datetime.date(ano, int(m.group(2)), int(m.group(1)))
        except ValueError:
            return None
        if not m.group(3) and dia < hoje:
            dia = dia.replace(year=hoje.year + 1)
        return dia
    m = re.search(r"\bdia (\d{1,2})\b", d)
    if m:
        n = int(m.group(1))
        try:
            dia = hoje.replace(day=n)
        except ValueError:
            return None
        if dia < hoje:
            mes = hoje.month % 12 + 1
            dia = dia.replace(year=hoje.year + (hoje.month == 12), month=mes)
        return dia
    for i, nome in enumerate(DIAS_SEMANA):
        if nome in d:
            falta = (i - hoje.weekday()) % 7
            if falta == 0 and ("que vem" in d or "proxima" in d):
                falta = 7
            return hoje + datetime.timedelta(days=falta)
    return None


def _hora(texto):
    """Lê o horário falado. Devolve (time, certo); certo=False quando "2" pode ser 2h ou 14h."""
    t = _sem_acento(texto)
    if re.search(r"meio[ -]?dia", t):
        return datetime.time(12, 0), True
    if re.search(r"meia[ -]?noite", t):
        return datetime.time(0, 0), True
    m = re.search(r"(\d{1,2})\s*(?:[:h]\s*(\d{2}))?", t)
    if not m:
        return None, False
    h, mi = int(m.group(1)), int(m.group(2) or 0)
    if h > 23 or mi > 59:
        return None, False
    tarde = re.search(r"\b(da|de|a) (tarde|noite)\b|\bpm\b", t)
    manha = re.search(r"\b(da|de) (manha|madrugada)\b|\bam\b", t)
    if tarde and h < 12:
        h += 12
    return datetime.time(h, mi), bool(tarde or manha or h == 0 or h >= 12)


def _falar_dia(d):
    hoje = datetime.date.today()
    if d == hoje:
        return "hoje"
    if d == hoje + datetime.timedelta(days=1):
        return "amanhã"
    if 0 < (d - hoje).days < 7:
        return NOMES_DIAS[d.weekday()]
    return d.strftime("%d/%m")


# ============================================================
#  AGENDA
# ============================================================
_trava = threading.Lock()


def _mesmo_compromisso(a, b):
    a, b = _norm(a), _norm(b)
    return a == b or (min(len(a), len(b)) >= 4 and (a in b or b in a))


def _avisar(titulo, dia, hora, avisar_antes):
    try:
        antes = max(0, int(float(avisar_antes or 0)))
    except (TypeError, ValueError):
        antes = 15
    if not hora:
        return ""
    alvo = datetime.datetime.combine(dia, hora) - datetime.timedelta(minutes=antes)
    minutos = (alvo - datetime.datetime.now()).total_seconds() / 60
    if minutos <= 0.5:
        return ""
    texto = f"{titulo} " + ("agora" if antes == 0 else f"daqui a {antes} minutos")
    _R().criar_lembrete(texto, em_minutos=minutos)
    return " Te aviso antes." if antes else " Te aviso na hora."


def agenda_adicionar(titulo, data="", horario="", avisar_antes=15):
    """Marca um compromisso. Nunca grava no passado; mesmo compromisso no mesmo dia não duplica (atualiza a hora)."""
    titulo = str(titulo or "").strip()
    if not titulo:
        return "Não entendi o compromisso."
    dia = _dia(data)
    if dia is None:
        return "Não entendi o dia. Pergunte o dia ao usuário."
    if dia < datetime.date.today():
        return "Esse dia já passou. Pergunte ao usuário qual dia ele quis dizer."
    hora, certo = _hora(horario) if horario else (None, True)
    if horario and hora is None:
        return "Não entendi o horário. Pergunte a hora ao usuário."
    agora = datetime.datetime.now()
    if hora and datetime.datetime.combine(dia, hora) <= agora:
        tarde = datetime.time(hora.hour + 12, hora.minute) if not certo and hora.hour < 12 else None
        if tarde and datetime.datetime.combine(dia, tarde) > agora:
            hora = tarde                                   # "às 2" e já passou das 2h da manhã: 14h
        elif certo and not _sem_acento(data):
            dia += datetime.timedelta(days=1)              # "às 9h" sem dia e já passou: amanhã
        else:
            return (f"{hora:%H:%M} de {_falar_dia(dia)} já passou. NÃO SALVEI. Pergunte ao usuário o dia e a hora "
                    "certos.")
    txt_hora = hora.strftime("%H:%M") if hora else ""
    quando = f"{_falar_dia(dia)}" + (f" às {txt_hora}" if hora else "")
    with _trava:
        ag = _ler("agenda.json", [])
        corte = (datetime.date.today() - datetime.timedelta(days=30)).isoformat()
        ag = [e for e in ag if e["dia"] >= corte]          # guarda só o último mês do que já passou
        igual = next((e for e in ag if e["dia"] == dia.isoformat() and _mesmo_compromisso(e["titulo"], titulo)), None)
        if igual and (igual["hora"] == txt_hora or not hora):
            return f"{igual['titulo']} {quando} já estava na agenda."
        if igual:
            antigo = igual["titulo"]
            igual["hora"] = txt_hora
        else:
            ag.append({"titulo": titulo, "dia": dia.isoformat(), "hora": txt_hora})
        ag.sort(key=lambda e: (e["dia"], e["hora"]))
        _gravar("agenda.json", ag)
    if igual:
        _R().cancelar_lembrete(antigo)
        titulo = antigo
    aviso = _avisar(titulo, dia, hora, avisar_antes)
    _J().log(f"agenda: {titulo} em {dia} {txt_hora}")
    if igual:
        return f"{titulo} já estava na agenda; mudei para {quando}.{aviso}"
    return f"Marquei {titulo} {quando}.{aviso}"


def agenda_ver(data="hoje"):
    d = _norm(data)
    ag = _ler("agenda.json", [])
    hoje = datetime.date.today()
    if "semana" in d or "proximos" in d or "tudo" in d or "todos" in d:
        ini, fim, nome = hoje, hoje + datetime.timedelta(days=7), "nos próximos 7 dias"
    else:
        dia = _dia(data) or hoje
        ini = fim = dia
        nome = _falar_dia(dia)
    itens = [e for e in ag if ini.isoformat() <= e["dia"] <= fim.isoformat()]
    if not itens:
        return f"Nada na agenda {nome}."
    partes = []
    for e in itens[:10]:
        dia = datetime.date.fromisoformat(e["dia"])
        txt = e["titulo"] + (f" às {e['hora']}" if e["hora"] else "")
        partes.append(txt if ini == fim else f"{_falar_dia(dia)}: {txt}")
    return f"Agenda {nome}: " + "; ".join(partes) + "."


def _tirar(escolher):
    """Tira da agenda os compromissos que escolher(e) aceitar (e os avisos deles). Devolve quantos tirou."""
    with _trava:
        ag = _ler("agenda.json", [])
        sai = [e for e in ag if escolher(e)]
        if sai:
            _gravar("agenda.json", [e for e in ag if e not in sai])
    for e in sai:
        _R().cancelar_lembrete(e["titulo"])
    _J().log(f"agenda: tirei {len(sai)} compromisso(s)")
    return len(sai)


def _filtro(trecho="", data=""):
    """Escolhe compromissos por trecho do nome e/ou dia. Devolve (função, nome do dia) ou (None, erro)."""
    t = _norm(trecho)
    dia = None
    if _sem_acento(data) not in ("", "tudo", "toda", "todos", "inteira", "toda a agenda"):
        dia = _dia(data)
        if dia is None:
            return None, "Não entendi o dia. Pergunte o dia ao usuário."
    return (lambda e: (not t or t in _norm(e["titulo"])) and (not dia or e["dia"] == dia.isoformat())), dia


def agenda_remover(trecho, data="", confirmado=False):
    if not _norm(trecho):
        return "Qual compromisso? Diga parte do nome."
    escolher, dia = _filtro(trecho, data)
    if escolher is None:
        return dia
    achados = [e for e in _ler("agenda.json", []) if escolher(e)]
    if not achados:
        return "Não achei esse compromisso na agenda."
    feito = lambda: f"Tirei {_tirar(escolher)} da agenda."  # noqa: E731
    if len(achados) == 1:
        _tirar(escolher)
        return f"Tirei {achados[0]['titulo']} da agenda."
    nomes = ", ".join(e["titulo"] for e in achados[:4])
    pedir = _J()._confirmar(f"agenda-rem:{_norm(trecho)}:{dia}", f"Achei {len(achados)}: {nomes}. Tiro todos?",
                            confirmado, executar=feito, cancelado="Ok, deixei a agenda como estava.")
    return pedir or feito()


def agenda_limpar(data="tudo", confirmado=False):
    """Apaga a agenda inteira ou de um dia (pede confirmação antes)."""
    escolher, dia = _filtro("", data)
    if escolher is None:
        return dia
    n = sum(1 for e in _ler("agenda.json", []) if escolher(e))
    nome = f"de {_falar_dia(dia)}" if dia else "inteira"
    if not n:
        return f"A agenda {nome} já está vazia."
    feito = lambda: f"Limpei a agenda {nome}: tirei {_tirar(escolher)} compromisso(s)."  # noqa: E731
    pedir = _J()._confirmar(f"agenda-limpar:{dia}", f"Apago {n} compromisso{'s' if n > 1 else ''} da agenda {nome}?",
                            confirmado, executar=feito, cancelado="Ok, não apaguei nada da agenda.")
    return pedir or feito()


# ============================================================
#  LISTAS (compras, tarefas...)
# ============================================================
def _nome_lista(lista):
    n = _norm(lista or "compras")
    n = re.sub(r"^(a |lista de |lista do |lista da |minha lista de |lista )", "", n).strip() or "compras"
    if n in ("mercado", "supermercado", "feira"):
        n = "compras"
    if n in ("afazeres", "coisas pra fazer", "coisas para fazer", "pendencias", "to do", "todo"):
        n = "tarefas"
    return n


def _itens(texto):
    partes = re.split(r",|;|\be\b|\n", str(texto or ""))
    return [p.strip(" .") for p in partes if p.strip(" .")]


def lista_adicionar(itens, lista="compras"):
    nome = _nome_lista(lista)
    novos = _itens(itens)
    if not novos:
        return "O que coloco na lista?"
    with _trava:
        listas = _ler("listas.json", {})
        atual = listas.setdefault(nome, [])
        ja = {_norm(i) for i in atual}
        adicionados = [i for i in novos if _norm(i) not in ja]
        atual.extend(adicionados)
        _gravar("listas.json", listas)
    if not adicionados:
        return f"Isso já estava na lista de {nome}."
    return f"Coloquei {', '.join(adicionados)} na lista de {nome}."


def lista_ver(lista=""):
    listas = _ler("listas.json", {})
    if not lista:
        if not listas:
            return "Você não tem nenhuma lista ainda."
        return "Suas listas: " + "; ".join(f"{k} ({len(v)} itens)" for k, v in listas.items()) + "."
    nome = _nome_lista(lista)
    itens = listas.get(nome) or []
    if not itens:
        return f"A lista de {nome} está vazia."
    return f"Lista de {nome}: " + ", ".join(itens) + "."


def lista_remover(itens, lista="compras"):
    nome = _nome_lista(lista)
    with _trava:
        listas = _ler("listas.json", {})
        atual = listas.get(nome) or []
        if _norm(itens) in ("tudo", "todos", "todos os itens", "a lista toda", "limpa", "limpar"):
            listas[nome] = []
            _gravar("listas.json", listas)
            return f"Limpei a lista de {nome}." if atual else f"A lista de {nome} já estava vazia."
        tirar = [_norm(i) for i in _itens(itens)]
        fica = [i for i in atual if not any(t and (t in _norm(i) or _norm(i) in t) for t in tirar)]
        listas[nome] = fica
        _gravar("listas.json", listas)
    tirados = len(atual) - len(fica)
    return f"Tirei {tirados} ite{'ns' if tirados > 1 else 'm'} da lista de {nome}." if tirados else "Não achei isso na lista."


# ============================================================
#  CRONÔMETRO
# ============================================================
CRONO = {"inicio": None, "parado": None}


def _falar_tempo(seg):
    seg = int(seg)
    h, r = divmod(seg, 3600)
    m, s = divmod(r, 60)
    partes = []
    if h:
        partes.append(f"{h} hora{'s' if h > 1 else ''}")
    if m:
        partes.append(f"{m} minuto{'s' if m > 1 else ''}")
    if s or not partes:
        partes.append(f"{s} segundo{'s' if s != 1 else ''}")
    return " e ".join(partes)


def cronometro(acao="ver"):
    a = _norm(acao)
    agora = time.time()
    if a.startswith(("inici", "comec", "liga", "zera", "reinic")):
        CRONO.update(inicio=agora, parado=None)
        return "Cronômetro valendo."
    if CRONO["inicio"] is None:
        return "O cronômetro não está ligado. Quer que eu comece?"
    total = (CRONO["parado"] or agora) - CRONO["inicio"]
    if a.startswith(("para", "pare", "desl", "termin", "acab")):
        CRONO["parado"] = CRONO["parado"] or agora
        return f"Parei o cronômetro em {_falar_tempo(total)}."
    return f"{'Ficou em' if CRONO['parado'] else 'Já passaram'} {_falar_tempo(total)}."


# ============================================================
#  ENCOMENDAS
# ============================================================
def rastrear_encomenda(codigo="", apelido=""):
    salvos = _ler("encomendas.json", {})
    cod = re.sub(r"[^A-Za-z0-9]", "", str(codigo or "")).upper()
    if cod:
        if not 8 <= len(cod) <= 30:
            return "Esse código não parece de rastreio. Peça para ele soletrar ou copiar o código."
        salvos[cod] = apelido or salvos.get(cod, "")
        _gravar("encomendas.json", salvos)
        alvos = [cod]
    else:
        alvos = list(salvos)[-3:]
        if not alvos:
            return "Não tenho nenhum código de rastreio salvo. Peça o código ao usuário."
    respostas = []
    for c in alvos:
        nome = salvos.get(c) or c
        r = _J().buscar_na_internet(f"Rastreamento da encomenda dos Correios (ou transportadora) com código {c}: qual "
                                    "a situação mais recente e onde está? Responda em 1 frase curta.")
        respostas.append(f"{nome}: {r}" if len(alvos) > 1 else r)
    return " ".join(respostas)


def esquecer_encomenda(codigo_ou_apelido="todas"):
    salvos = _ler("encomendas.json", {})
    t = _norm(codigo_ou_apelido)
    if t in ("todas", "tudo", "todos"):
        fica = {}
    else:
        fica = {k: v for k, v in salvos.items() if t not in _norm(k) and t not in _norm(v)}
    _gravar("encomendas.json", fica)
    return "Pronto, parei de acompanhar." if len(fica) < len(salvos) else "Não achei essa encomenda."


# ============================================================
#  WHATSAPP
# ============================================================
def _numero(numero):
    n = re.sub(r"\D", "", str(numero or ""))
    if len(n) in (10, 11):                     # DDD + número brasileiro
        n = "55" + n
    return n if 12 <= len(n) <= 15 else ""


def salvar_contato(nome, numero):
    n = _numero(numero)
    if not n:
        return "Esse número não parece válido. Peça com DDD (ex: 11 91234-5678)."
    contatos = _ler("contatos.json", {})
    contatos[_norm(nome)] = {"nome": str(nome).strip().title(), "numero": n}
    _gravar("contatos.json", contatos)
    return f"Salvei o contato {str(nome).strip().title()}."


def _achar_contato(nome):
    contatos = _ler("contatos.json", {})
    t = _norm(nome)
    if t in contatos:
        return contatos[t]
    achados = [c for k, c in contatos.items() if t and (t in k or k in t)]
    return achados[0] if len(achados) == 1 else None


def listar_contatos():
    contatos = _ler("contatos.json", {})
    if not contatos:
        return "Nenhum contato salvo ainda."
    return "Contatos salvos: " + ", ".join(c["nome"] for c in contatos.values()) + "."


def _enviar_zap(contato, mensagem):
    url = f"whatsapp://send?phone={contato['numero']}&text={urllib.parse.quote(mensagem)}"
    try:
        os.startfile(url)
        app = True
    except OSError:
        import webbrowser
        webbrowser.open(f"https://web.whatsapp.com/send?phone={contato['numero']}&text={urllib.parse.quote(mensagem)}")
        app = False
    # espera a conversa abrir com o texto pronto e aperta Enter, só se o WhatsApp estiver na frente
    fim = time.time() + (12 if app else 25)
    while time.time() < fim:
        time.sleep(0.5)
        _, titulo = _titulo_da_frente()
        exe = _exe_da_frente()
        if "whatsapp" in titulo.lower() or "whatsapp" in exe:
            time.sleep(2.5 if app else 6)
            _, titulo = _titulo_da_frente()
            if "whatsapp" in titulo.lower() or "whatsapp" in _exe_da_frente():
                _apertar(0x0D)
                _J().log(f"whatsapp: mensagem enviada para {contato['nome']}")
                return f"Mandei para {contato['nome']}."
            break
    return f"Abri a conversa com {contato['nome']} com a mensagem pronta, é só apertar Enter."


def mandar_whatsapp(contato, mensagem, confirmado=False):
    c = _achar_contato(contato)
    if not c:
        return (f"Não tenho o número de {contato}. PERGUNTE o número ao usuário, salve com salvar_contato e "
                "depois mande.")
    mensagem = str(mensagem or "").strip()
    if not mensagem:
        return "Qual a mensagem?"
    chave = f"zap:{c['numero']}:{hash(mensagem)}"
    msg = _J()._confirmar(chave, f"Mando para {c['nome']}: {mensagem}?", confirmado,
                          executar=lambda: _enviar_zap(c, mensagem), cancelado="Ok, não mandei.")
    return msg or _enviar_zap(c, mensagem)


# ============================================================
#  E-MAIL (só leitura, pelo IMAP)
# ============================================================
SERVIDORES_IMAP = {"gmail.com": "imap.gmail.com", "googlemail.com": "imap.gmail.com",
                   "yahoo.com": "imap.mail.yahoo.com", "yahoo.com.br": "imap.mail.yahoo.com",
                   "outlook.com": "outlook.office365.com", "hotmail.com": "outlook.office365.com",
                   "live.com": "outlook.office365.com", "icloud.com": "imap.mail.me.com",
                   "uol.com.br": "imap.uol.com.br", "bol.com.br": "imap.bol.com.br",
                   "terra.com.br": "imap.terra.com.br"}


class _BLOB(ctypes.Structure):
    _fields_ = [("cbData", ctypes.c_ulong), ("pbData", ctypes.POINTER(ctypes.c_char))]


def _dpapi(dados, proteger):
    """Criptografa/descriptografa com a proteção do Windows (só a sua conta neste PC consegue abrir)."""
    c32, k32 = ctypes.windll.crypt32, ctypes.windll.kernel32
    buf = ctypes.create_string_buffer(dados, len(dados))
    entrada, saida = _BLOB(len(dados), ctypes.cast(buf, ctypes.POINTER(ctypes.c_char))), _BLOB()
    fn = c32.CryptProtectData if proteger else c32.CryptUnprotectData
    if not fn(ctypes.byref(entrada), None, None, None, None, 0, ctypes.byref(saida)):
        raise OSError("DPAPI falhou")
    try:
        return ctypes.string_at(saida.pbData, saida.cbData)
    finally:
        k32.LocalFree(saida.pbData)


def _proteger(texto):
    if not texto:
        return ""
    try:
        return "dpapi:" + base64.b64encode(_dpapi(texto.encode("utf-8"), True)).decode()
    except Exception:
        return texto                                   # fora do Windows: fica como está


def _revelar(valor):
    if not str(valor or "").startswith("dpapi:"):
        return valor or ""
    try:
        return _dpapi(base64.b64decode(valor[6:]), False).decode("utf-8")
    except Exception:
        return ""


SEGREDOS = {"senha"}


def integracoes():
    d = _ler("integracoes.json", {})
    for grupo in d.values():
        if isinstance(grupo, dict):
            for k in SEGREDOS & set(grupo):
                grupo[k] = _revelar(grupo[k])
    return d


def salvar_integracao(nome, **valores):
    d = _ler("integracoes.json", {})
    for k, v in valores.items():
        d.setdefault(nome, {})[k] = _proteger(v) if k in SEGREDOS else v
    _gravar("integracoes.json", d)


def _decodificar(valor):
    import email.header
    partes = []
    for texto, cod in email.header.decode_header(valor or ""):
        if isinstance(texto, bytes):
            texto = texto.decode(cod or "utf-8", errors="replace")
        partes.append(texto)
    return "".join(partes).strip()


def _texto_do_email(msg):
    corpo = ""
    for parte in msg.walk() if msg.is_multipart() else [msg]:
        tipo = parte.get_content_type()
        if tipo in ("text/plain", "text/html") and "attachment" not in str(parte.get("Content-Disposition", "")):
            try:
                bruto = parte.get_payload(decode=True) or b""
                txt = bruto.decode(parte.get_content_charset() or "utf-8", errors="replace")
            except Exception:
                continue
            if tipo == "text/html":
                txt = _sem_html(txt)
            corpo = txt
            if tipo == "text/plain":
                break
    return re.sub(r"\s+", " ", corpo).strip()


def ler_emails(quantos=5, so_nao_lidos=True, de=""):
    import email
    import email.utils
    import imaplib
    cfg = integracoes().get("email") or {}
    end, senha = cfg.get("endereco", ""), cfg.get("senha", "")
    if not end or not senha:
        return ("O e-mail ainda não está configurado. Diga ao usuário para abrir Configurações > Integrações e "
                "colocar o e-mail e uma senha de app.")
    dominio = end.split("@")[-1].lower()
    host = cfg.get("servidor") or SERVIDORES_IMAP.get(dominio, "imap." + dominio)
    try:
        quantos = max(1, min(10, int(quantos or 5)))
    except (TypeError, ValueError):
        quantos = 5
    try:
        with imaplib.IMAP4_SSL(host, timeout=20) as m:
            m.login(end, senha)
            m.select("INBOX", readonly=True)            # só lê: não marca nada como lido
            criterio = ["UNSEEN"] if so_nao_lidos else ["ALL"]
            if de:
                criterio += ["FROM", f'"{str(de).replace(chr(34), "")}"']
            _, ids = m.search(None, *criterio)
            lista = ids[0].split()
            total = len(lista)
            if not lista:
                return "Nenhum e-mail não lido." if so_nao_lidos else "Não achei e-mails."
            itens = []
            for i in reversed(lista[-quantos:]):
                _, dados = m.fetch(i, "(BODY.PEEK[]<0.30000>)")
                bruto = next((d[1] for d in dados if isinstance(d, tuple)), b"")
                msg = email.message_from_bytes(bruto)
                remetente = email.utils.parseaddr(_decodificar(msg.get("From")))
                quem = remetente[0] or remetente[1]
                itens.append(f"De {quem} | Assunto: {_decodificar(msg.get('Subject')) or '(sem assunto)'} | "
                             f"{_texto_do_email(msg)[:220]}")
    except imaplib.IMAP4.error as e:
        return f"Erro: o servidor recusou o login ({e}). Confira o e-mail e a senha de app nas Configurações."
    except Exception as e:
        return f"Erro: não consegui ler os e-mails agora ({e})."
    cab = f"{total} e-mail{'s' if total > 1 else ''} {'não lido' + ('s' if total > 1 else '') if so_nao_lidos else ''}"
    return (cab.strip() + ". Resuma falando quem mandou e do que se trata, destacando o que parece importante:\n"
            + "\n".join(f"{n + 1}) {t}" for n, t in enumerate(itens)))


# ============================================================
#  NOTIFICAÇÕES DO WINDOWS
# ============================================================
APPS_CONHECIDOS = (("whatsapp", "WhatsApp"), ("discord", "Discord"), ("telegram", "Telegram"), ("teams", "Teams"),
                   ("outlook", "Outlook"), ("msedge", "Edge"), ("microsoftedge", "Edge"), ("chrome", "Chrome"),
                   ("spotify", "Spotify"), ("steam", "Steam"), ("instagram", "Instagram"), ("mail", "E-mail"),
                   ("calendar", "Calendário"), ("xbox", "Xbox"), ("firefox", "Firefox"), ("slack", "Slack"))


def _nome_app(primario):
    p = (primario or "").lower()
    for chave, nome in APPS_CONHECIDOS:
        if chave in p:
            return nome
    base = re.split(r"[!_]", primario or "app")[0].split(".")[-1].split("\\")[-1]
    return re.sub(r"\.exe$", "", base, flags=re.I) or "um app"


_NOTIF_MARCA = [None]


def _notificacoes(desde_id=0, limite=20):
    """Lê o banco de notificações do Windows (uma cópia, para não travar o original)."""
    banco = Path(os.environ.get("LOCALAPPDATA", "")) / "Microsoft" / "Windows" / "Notifications" / "wpndatabase.db"
    if not banco.exists():
        return []
    try:
        marca = tuple(os.stat(str(banco) + suf).st_mtime_ns if os.path.exists(str(banco) + suf) else 0
                      for suf in ("", "-wal"))
    except OSError:
        marca = None
    if desde_id and marca is not None and marca == _NOTIF_MARCA[0]:
        return []                                    # nada mudou desde a última olhada: nem copia
    _NOTIF_MARCA[0] = marca
    import sqlite3
    tmp = Path(tempfile.mkdtemp(prefix="orion_notif_"))
    try:
        for suf in ("", "-wal", "-shm"):
            origem = Path(str(banco) + suf)
            if origem.exists():
                shutil.copy2(origem, tmp / ("n.db" + suf))
        con = sqlite3.connect(str(tmp / "n.db"))
        try:
            linhas = con.execute(
                "SELECT n.Id, n.ArrivalTime, h.PrimaryId, n.Payload FROM Notification n "
                "LEFT JOIN NotificationHandler h ON n.HandlerId = h.RecordId "
                "WHERE n.Type = 'toast' AND n.Id > ? ORDER BY n.Id DESC LIMIT ?", (desde_id, limite)).fetchall()
        finally:
            con.close()
    except Exception as e:
        _J().log(f"notificações: {e!r}")
        return []
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    saida = []
    for nid, chegada, primario, payload in linhas:
        try:
            if isinstance(payload, bytes):
                payload = payload.decode("utf-8", errors="replace")
            textos = [t.text.strip() for t in ET.fromstring(payload).iter("text") if t.text and t.text.strip()]
        except Exception:
            continue
        if not textos:
            continue
        try:
            quando = datetime.datetime(1601, 1, 1) + datetime.timedelta(microseconds=int(chegada) // 10)
            quando = quando.replace(tzinfo=datetime.timezone.utc).astimezone().replace(tzinfo=None)
        except Exception:
            quando = None
        saida.append({"id": nid, "app": _nome_app(primario), "texto": " — ".join(textos[:3])[:240],
                      "quando": quando})
    return saida


def ler_notificacoes(quantas=5):
    try:
        quantas = max(1, min(10, int(quantas or 5)))
    except (TypeError, ValueError):
        quantas = 5
    corte = datetime.datetime.now() - datetime.timedelta(hours=24)
    itens = [n for n in _notificacoes(limite=40) if not n["quando"] or n["quando"] >= corte][:quantas]
    if not itens:
        return "Nenhuma notificação nas últimas 24 horas."
    return "Notificações recentes: " + " | ".join(
        f"{n['app']}" + (f" ({n['quando']:%H:%M})" if n["quando"] else "") + f": {n['texto']}" for n in itens)


# ============================================================
#  BOM DIA (resumo do dia)
# ============================================================
def bom_dia():
    J, R = _J(), _R()
    h = datetime.datetime.now().hour
    saud = "Bom dia" if 4 <= h < 12 else "Boa tarde" if h < 18 else "Boa noite"
    nome = config.SEU_NOME or ""
    partes = [f"{saud}{', ' + nome if nome else ''}. Hoje é {NOMES_DIAS[datetime.date.today().weekday()]}, "
              f"{datetime.date.today():%d/%m}."]
    resultado = {}

    def pegar(chave, fn):
        try:
            resultado[chave] = fn()
        except Exception as e:
            J.log(f"bom dia/{chave}: {e!r}")
    fios = [threading.Thread(target=pegar, args=a, daemon=True) for a in
            (("clima", R.clima), ("noticias", R.noticias), ("emails", lambda: ler_emails(5)
                                                             if (integracoes().get("email") or {}).get("senha") else ""))]
    for f in fios:
        f.start()
    for f in fios:
        f.join(12)
    cl = resultado.get("clima") or ""
    if cl and not cl.startswith(("Não", "Erro")):
        frases = cl.split(". ")
        partes.append(". ".join(frases[:2]).rstrip(".") + ".")
    ag = agenda_ver("hoje")
    partes.append(ag if not ag.startswith("Nada") else "Agenda livre hoje.")
    hoje = datetime.date.today().isoformat()
    lemb = [x for x in J.carregar_json(J.DADOS / "lembretes.json", []) if x["quando"].startswith(hoje)]
    if lemb:
        partes.append(f"Você tem {len(lemb)} lembrete{'s' if len(lemb) > 1 else ''} para hoje.")
    em = resultado.get("emails") or ""
    m = re.match(r"(\d+) e-mail", em)
    if m:
        partes.append(f"Tem {m.group(1)} e-mail{'s' if int(m.group(1)) > 1 else ''} não lido{'s' if int(m.group(1)) > 1 else ''}.")
    no = resultado.get("noticias") or ""
    if no.startswith("Manchetes"):
        manchetes = no.split(": ", 1)[1].split(" | ")[:3]
        partes.append("Nas notícias: " + "; ".join(manchetes) + ".")
    return " ".join(partes)


# ============================================================
#  COTAÇÃO DE MOEDAS
# ============================================================
MOEDAS = {"dolar": "USD", "dolares": "USD", "usd": "USD", "euro": "EUR", "euros": "EUR", "eur": "EUR",
          "libra": "GBP", "libras": "GBP", "peso argentino": "ARS", "pesos argentinos": "ARS", "iene": "JPY",
          "ienes": "JPY", "bitcoin": "BTC", "bitcoins": "BTC", "btc": "BTC", "ethereum": "ETH",
          "dolar canadense": "CAD", "dolar australiano": "AUD", "franco suico": "CHF", "yuan": "CNY",
          "peso mexicano": "MXN", "peso chileno": "CLP", "real": "BRL", "reais": "BRL"}
NOMES_MOEDA = {"USD": "dólar", "EUR": "euro", "GBP": "libra", "ARS": "peso argentino", "JPY": "iene",
               "BTC": "bitcoin", "ETH": "ethereum", "CAD": "dólar canadense", "AUD": "dólar australiano",
               "CHF": "franco suíço", "CNY": "yuan", "MXN": "peso mexicano", "CLP": "peso chileno"}


def _reais(v):
    s = f"{v:,.2f}".replace(",", "X").replace(".", ",").replace("X", ".")
    return f"R$ {s}"


def cotacao(moeda="dolar", valor=0):
    t = _norm(moeda)
    codigos = []
    for nome in sorted(MOEDAS, key=len, reverse=True):
        if re.search(rf"\b{nome}\b", t) and MOEDAS[nome] != "BRL" and MOEDAS[nome] not in codigos:
            codigos.append(MOEDAS[nome])
            t = t.replace(nome, " ")
    if not codigos:
        codigos = [c for c in re.findall(r"\b[a-z]{3}\b", t.upper().lower()) if c.upper() in NOMES_MOEDA][:3]
        codigos = [c.upper() for c in codigos] or ["USD"]
    try:
        d = json.loads(_baixar("https://economia.awesomeapi.com.br/json/last/" + ",".join(f"{c}-BRL" for c in codigos)))
    except Exception as e:
        return f"Não consegui ver a cotação agora ({e})."
    partes = []
    try:
        valor = float(str(valor or 0).replace(",", "."))
    except ValueError:
        valor = 0
    for c in codigos:
        q = d.get(f"{c}BRL")
        if not q:
            continue
        preco, var = float(q["bid"]), float(q.get("pctChange") or 0)
        nome = NOMES_MOEDA.get(c, c)
        txt = f"O {nome} está {_reais(preco)}"
        if abs(var) >= 0.05:
            txt += f", {'subiu' if var > 0 else 'caiu'} {abs(var):.1f}% hoje".replace(".", ",")
        if valor:
            txt += f". {valor:g} {nome}{'s' if valor != 1 and not nome.endswith('s') else ''} dá {_reais(valor * preco)}"
        partes.append(txt + ".")
    return " ".join(partes) or "Não achei essa moeda."


# ============================================================
#  OBS (gravar, replay, cenas, live)
# ============================================================
def _abrir_obs():
    for base in (os.environ.get("ProgramFiles", r"C:\Program Files"), os.environ.get("ProgramFiles(x86)", "")):
        exe = Path(base or "") / "obs-studio" / "bin" / "64bit" / "obs64.exe"
        if exe.exists():
            subprocess.Popen([str(exe), "--disable-shutdown-check"], cwd=str(exe.parent))   # OBS precisa da pasta dele
            return True
    steam = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Steam" / "steamapps" / "common" / \
        "OBS Studio" / "bin" / "64bit" / "obs64.exe"
    if steam.exists():
        subprocess.Popen([str(steam)], cwd=str(steam.parent))
        return True
    return False


def _obs_rodando():
    r = subprocess.run(["tasklist", "/FI", "IMAGENAME eq obs64.exe", "/NH"], capture_output=True, timeout=10,
                       creationflags=SEM_JANELA)
    return b"obs64.exe" in r.stdout.lower()


def _obs_cliente(abrir=True):
    obsws = _garantir("obsws_python", "obsws-python")
    cfg = integracoes().get("obs") or {}
    porta, senha = int(cfg.get("porta") or 4455), cfg.get("senha") or ""
    abriu = False
    if not _obs_rodando():
        if not abrir:
            raise RuntimeError("O OBS não está aberto.")
        if not _abrir_obs():
            raise RuntimeError("Não achei o OBS instalado.")
        abriu = True
    ultimo = None
    for _ in range(20 if abriu else 2):
        try:
            return obsws.ReqClient(host="localhost", port=porta, password=senha, timeout=4)
        except Exception as e:
            ultimo = e
            time.sleep(1)
    msg = str(ultimo or "")
    if "auth" in msg.lower() or "4009" in msg:
        raise RuntimeError("A senha do WebSocket do OBS está errada. Arrume em Configurações > Integrações.")
    raise RuntimeError("O OBS não deixou eu conectar. No OBS: Ferramentas > Configurações do servidor WebSocket > "
                       "marque Ativar e coloque a mesma senha nas Configurações do Mintaka > Integrações.")


def _achar_nome(nomes, pedido):
    p = _norm(pedido)
    for n in nomes:
        if _norm(n) == p:
            return n
    achados = [n for n in nomes if p and (p in _norm(n) or _norm(n) in p)]
    return achados[0] if achados else None


def obs(acao, valor="", confirmado=False):
    a = _norm(acao)
    try:
        cli = _obs_cliente(abrir=a not in ("status", "parar_gravacao", "parar_live", "cenas"))
    except Exception as e:
        return f"Não consegui falar com o OBS: {e}"
    try:
        if a == "gravar":
            if cli.get_record_status().output_active:
                return "Já está gravando."
            cli.start_record()
            return "Gravando."
        if a == "parar_gravacao":
            if not cli.get_record_status().output_active:
                return "Não estava gravando."
            r = cli.stop_record()
            caminho = getattr(r, "output_path", "") or ""
            return "Parei a gravação" + (f", salvei como {Path(caminho).name}." if caminho else ".")
        if a == "pausar":
            cli.pause_record()
            return "Gravação pausada."
        if a == "retomar":
            cli.resume_record()
            return "Gravação continuando."
        if a == "replay_ligar":
            cli.start_replay_buffer()
            return "Replay ligado: quando acontecer algo legal, é só pedir para salvar o replay."
        if a == "replay_salvar":
            try:
                cli.save_replay_buffer()
            except Exception:
                cli.start_replay_buffer()
                return "O replay estava desligado; liguei agora. A partir de agora dá para salvar."
            return "Replay salvo."
        if a == "live":
            msg = _J()._confirmar("obs:live", "Vou começar a transmissão ao vivo. Posso?", confirmado,
                                  executar=lambda: (cli.start_stream(), "Live começou.")[1], cancelado="Ok, sem live.")
            if msg:
                return msg
            cli.start_stream()
            return "Live começou."
        if a == "parar_live":
            cli.stop_stream()
            return "Live encerrada."
        if a == "cenas":
            nomes = [c["sceneName"] for c in cli.get_scene_list().scenes]
            return "Cenas do OBS: " + ", ".join(reversed(nomes)) + "."
        if a == "cena":
            nomes = [c["sceneName"] for c in cli.get_scene_list().scenes]
            nome = _achar_nome(nomes, valor)
            if not nome:
                return f"Não achei a cena {valor}. As cenas são: {', '.join(reversed(nomes))}."
            cli.set_current_program_scene(nome)
            return f"Cena {nome}."
        if a in ("mutar", "desmutar"):
            nomes = [i["inputName"] for i in cli.get_input_list().inputs]
            nome = _achar_nome(nomes, valor or "mic")
            if not nome:
                return f"Não achei a fonte {valor}. As fontes são: {', '.join(nomes)}."
            cli.set_input_mute(nome, a == "mutar")
            return f"{nome} {'mutado' if a == 'mutar' else 'com som'}."
        if a == "status":
            g, s = cli.get_record_status(), cli.get_stream_status()
            partes = ["gravando" + (f" há {g.output_timecode.split('.')[0]}" if g.output_active else "")
                      if g.output_active else "sem gravar",
                      "ao vivo" if s.output_active else "sem live"]
            return "OBS: " + ", ".join(partes) + "."
    except Exception as e:
        return f"O OBS recusou: {e}"
    finally:
        try:
            cli.disconnect()
        except Exception:
            pass
    return "Não conheço essa ação do OBS."


# ============================================================
#  ORGANIZAR PASTAS
# ============================================================
TIPOS = {
    "Imagens": {".jpg", ".jpeg", ".png", ".gif", ".bmp", ".webp", ".svg", ".ico", ".heic", ".tif", ".tiff", ".psd", ".raw"},
    "Vídeos": {".mp4", ".mkv", ".avi", ".mov", ".wmv", ".webm", ".flv", ".m4v"},
    "Músicas": {".mp3", ".wav", ".flac", ".m4a", ".ogg", ".aac", ".wma", ".opus"},
    "PDFs": {".pdf"},
    "Documentos": {".doc", ".docx", ".odt", ".rtf", ".txt", ".md", ".epub"},
    "Planilhas": {".xls", ".xlsx", ".xlsm", ".csv", ".ods"},
    "Apresentações": {".ppt", ".pptx", ".odp"},
    "Compactados": {".zip", ".rar", ".7z", ".tar", ".gz", ".iso"},
    "Instaladores": {".exe", ".msi", ".msix", ".appx"},
    "Código": {".py", ".java", ".js", ".ts", ".html", ".css", ".json", ".c", ".cpp", ".cs", ".php", ".sql", ".bat",
               ".ps1", ".xml", ".yml", ".yaml"},
    "Fontes": {".ttf", ".otf", ".woff", ".woff2"},
    "Torrents": {".torrent"},
}
MESES = ["Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro", "Outubro",
         "Novembro", "Dezembro"]
NUNCA_MOVER = {"desktop.ini", "thumbs.db", ".ds_store"}


def _tipo(p):
    ext = p.suffix.lower()
    return next((nome for nome, exts in TIPOS.items() if ext in exts), "Outros")


def _plano(pasta, criterio, regras, resto, incluir_subpastas):
    arquivos = []
    if incluir_subpastas:
        for raiz, dirs, nomes in os.walk(pasta):
            dirs[:] = [d for d in dirs if not d.startswith(".") and d.lower() not in _J().PULAR_PASTAS
                       and (Path(raiz) / d).resolve() != _J().RAIZ.resolve()]
            arquivos += [Path(raiz) / n for n in nomes]
    else:
        arquivos = [p for p in pasta.iterdir() if p.is_file()]
    plano = []
    for p in arquivos:
        nome = p.name.lower()
        if nome in NUNCA_MOVER or nome.startswith(("~$", ".")) or p.suffix.lower() in (".lnk", ".url", ".tmp",
                                                                                        ".crdownload", ".part"):
            continue                                   # atalhos, temporários e downloads pela metade ficam
        try:
            if os.stat(p).st_file_attributes & 0x6:    # oculto ou de sistema
                continue
        except (AttributeError, OSError):
            pass
        destino = None
        for r in regras:
            padrao = _sem_acento(r.get("padrao") or r.get("contem") or "")
            if not padrao or not r.get("destino"):
                continue
            alvo = _sem_acento(p.name)
            if (("*" in padrao or "?" in padrao) and fnmatch.fnmatch(alvo, padrao)) or \
               ("*" not in padrao and "?" not in padrao and (padrao in alvo or alvo.endswith("." + padrao.lstrip(".")))):
                destino = str(r["destino"]).strip().strip("/\\")
                break
        if destino is None:
            c = criterio if not regras else (resto or "ficar")
            if c == "ficar":
                continue
            if c == "extensao":
                destino = (p.suffix.lstrip(".").upper() or "Sem extensão")
            elif c in ("data", "mes"):
                d = datetime.datetime.fromtimestamp(p.stat().st_mtime)
                destino = f"{d.year}-{d.month:02d} {MESES[d.month - 1]}"
            elif c == "ano":
                destino = str(datetime.datetime.fromtimestamp(p.stat().st_mtime).year)
            elif c == "letra":
                destino = (p.stem[:1].upper() if p.stem[:1].isalpha() else "#")
            else:
                destino = _tipo(p)
        destino = re.sub(r'[<>:"|?*]', "", destino).strip(" .") or "Outros"
        alvo_pasta = pasta / destino
        if p.parent == alvo_pasta:
            continue                                   # já está no lugar
        plano.append((p, alvo_pasta))
    return plano


def _livre(destino):
    if not destino.exists():
        return destino
    for n in range(2, 1000):
        cand = destino.with_name(f"{destino.stem} ({n}){destino.suffix}")
        if not cand.exists():
            return cand
    raise FileExistsError(destino)


def _executar_plano(pasta, plano):
    J = _J()
    feitos, erros, criadas = [], 0, []
    for origem, alvo_pasta in plano:
        try:
            if not alvo_pasta.exists():
                alvo_pasta.mkdir(parents=True)
                criadas.append(str(alvo_pasta))
            final = _livre(alvo_pasta / origem.name)
            shutil.move(str(origem), str(final))
            feitos.append([str(origem), str(final)])
        except Exception as e:
            erros += 1
            J.log(f"organizar: não movi {origem}: {e!r}")
    J.salvar_json(J.ARQ_MOVIDOS, {"tipo": "organizar", "movimentos": feitos, "criadas": criadas, "pasta": str(pasta)})
    J.log(f"organizar: {len(feitos)} arquivos em {pasta}, {erros} erros")
    pastas = len({Path(b).parent for _, b in feitos})
    msg = f"Pronto, organizei {len(feitos)} arquivo{'s' if len(feitos) != 1 else ''} em {pastas} pasta{'s' if pastas != 1 else ''}."
    if erros:
        msg += f" {erros} estavam em uso e ficaram onde estavam."
    return msg + " Se não gostar, é só pedir para desfazer."


def organizar_pasta(pasta, criterio="tipo", regras=None, resto="ficar", incluir_subpastas=False, confirmado=False):
    J = _J()
    try:
        p = J._resolver(pasta)
    except PermissionError:
        return (f"Erro: a pasta '{pasta}' não está nas pastas liberadas. Use procurar_pasta_no_pc e adicionar_pasta "
                "(com a confirmação) e depois organize.")
    if not p.is_dir():
        return f"Não achei a pasta '{pasta}'. Use procurar_pasta_no_pc para achar o caminho."
    if J.RAIZ == p or J.RAIZ in p.parents:
        return "Por segurança não organizo a pasta do próprio Mintaka."
    criterio = _norm(criterio or "tipo")
    criterio = {"tipos": "tipo", "extensoes": "extensao", "mes": "data", "meses": "data", "datas": "data",
                "anos": "ano", "nome": "letra", "letras": "letra"}.get(criterio, criterio)
    if criterio not in ("tipo", "extensao", "data", "ano", "letra"):
        criterio = "tipo"
    if isinstance(regras, str):
        try:
            regras = json.loads(regras)
        except Exception:
            regras = []
    regras = [r for r in (regras or []) if isinstance(r, dict)]
    resto = _norm(resto or "ficar")
    resto = resto if resto in ("ficar", "tipo", "extensao", "data", "ano", "letra") else "ficar"
    plano = _plano(p, criterio, regras, resto, bool(incluir_subpastas))
    if not plano:
        return "Essa pasta já está organizada desse jeito, não tem nada para mover."
    contagem = {}
    for _, alvo in plano:
        contagem[alvo.name] = contagem.get(alvo.name, 0) + 1
    resumo = ", ".join(f"{n} ({q})" for n, q in sorted(contagem.items(), key=lambda x: -x[1])[:6])
    if len(contagem) > 6:
        resumo += f" e mais {len(contagem) - 6}"
    pergunta = (f"Vou mover {len(plano)} arquivos de {J._lugar(p)} para {len(contagem)} pasta"
                f"{'s' if len(contagem) > 1 else ''}: {resumo}. Nada é apagado. Posso?")
    chave = f"organizar:{p}:{criterio}:{json.dumps(regras, sort_keys=True)}:{resto}:{incluir_subpastas}"
    msg = J._confirmar(chave, pergunta, confirmado,
                       executar=lambda: _executar_plano(p, _plano(p, criterio, regras, resto, bool(incluir_subpastas))),
                       cancelado="Ok, deixei a pasta como estava.")
    return msg or _executar_plano(p, plano)


def desfazer_organizacao(u):
    """Chamado pelo desfazer_arquivo do jarvis quando a última ação foi organizar uma pasta."""
    J = _J()
    voltaram, ficaram = 0, 0
    for de, para in reversed(u.get("movimentos") or []):
        de, para = Path(de), Path(para)
        if para.exists() and not de.exists():
            de.parent.mkdir(parents=True, exist_ok=True)
            shutil.move(str(para), str(de))
            voltaram += 1
        else:
            ficaram += 1
    for pasta in u.get("criadas") or []:
        try:
            Path(pasta).rmdir()                   # só remove se ficou vazia
        except OSError:
            pass
    J.salvar_json(J.ARQ_MOVIDOS, {})
    msg = f"Desfeito: {voltaram} arquivo{'s' if voltaram != 1 else ''} voltaram para o lugar."
    return msg + (f" {ficaram} não deu para voltar (mudaram de lugar ou já existe outro com o mesmo nome)." if ficaram else "")


# ============================================================
#  ATUALIZAÇÃO AUTOMÁTICA
# ============================================================
def _versao(v):
    m = re.match(r"v?(\d+)\.(\d+)\.(\d+)(?:-(alpha|beta|rc)\.?(\d+)?)?", str(v or "").strip().lower())
    if not m:
        return (0, 0, 0, 0, 0)
    fase = {"alpha": 0, "beta": 1, "rc": 2}.get(m.group(4), 3)
    return (int(m.group(1)), int(m.group(2)), int(m.group(3)), fase, int(m.group(5) or 0))


def _ultima_versao():
    lista = json.loads(_baixar(API_RELEASES + "?per_page=10", cabecalhos={"Accept": "application/vnd.github+json"}))
    lista = [r for r in lista if not r.get("draft")]
    if not lista:
        return None
    return max(lista, key=lambda r: _versao(r.get("tag_name")))


_CONFERIDA = {"quando": 0.0, "nova": None}      # última conferida que deu certo (a página Sobre mostra)


def procurar_versao_nova():
    """A versão do GitHub, se for mais nova que esta; senão None. Sem internet, dá erro (quem chama trata)."""
    r = _ultima_versao()
    nova = r if r and _versao(r["tag_name"]) > _versao(_J().CAMINHOS.VERSAO) else None
    _CONFERIDA.update(quando=time.time(), nova=nova)
    return nova


def verificar_atualizacao():
    try:
        r = procurar_versao_nova()
    except Exception as e:
        return f"Não consegui ver se tem versão nova agora ({e})."
    atual = _J().CAMINHOS.VERSAO
    if not r:
        return f"Você já está na versão mais nova, a {atual}."
    return f"Tem versão nova: {r['tag_name'].lstrip('v')} (você está na {atual}). Quer que eu atualize?"


def _instalar_atualizacao(r):
    J = _J()
    # a versão também traz o instalador só do Viewer: esse não serve para atualizar o Orion
    asset = next((a for a in r.get("assets", []) if a["name"].lower().endswith(".exe") and "viewer" not in a["name"].lower()), None)
    if not asset:
        return "A versão nova não tem instalador para baixar. Abra o GitHub do Mintaka para baixar."
    destino = Path(tempfile.gettempdir()) / asset["name"]
    try:
        dados = _baixar(asset["browser_download_url"], timeout=120)
    except Exception as e:
        return f"Não consegui baixar a atualização ({e})."
    if len(dados) < 100_000 or dados[:2] != b"MZ" or (asset.get("size") and len(dados) != asset["size"]):
        return "O download da atualização veio incompleto. Tenta de novo daqui a pouco."
    destino.write_bytes(dados)
    J.log(f"atualização {r['tag_name']} baixada: {destino}")
    os.startfile(str(destino))
    return f"Baixei a versão {r['tag_name'].lstrip('v')} e abri o instalador. É só clicar em Atualizar; suas configurações ficam."


def atualizar_orion(confirmado=False):
    try:
        r = procurar_versao_nova()
    except Exception as e:
        return f"Não consegui ver as versões agora ({e})."
    if not r:
        return f"Você já está na versão mais nova, a {_J().CAMINHOS.VERSAO}."
    msg = _J()._confirmar("atualizar", f"Baixo e instalo a versão {r['tag_name'].lstrip('v')} agora?", confirmado,
                          executar=lambda: _instalar_atualizacao(r), cancelado="Ok, fica para depois.")
    return msg or _instalar_atualizacao(r)


# ============================================================
#  PERSONALIDADE E VOZ
# ============================================================
PERSONALIDADES = {
    "padrao": ("Padrão", "Confiante, humor seco ocasional."),
    "jarvis": ("Jarvis", "Mordomo britânico elegante: educado, espirituoso, chama o usuário de senhor, ironia fina."),
    "serio": ("Sério", "Profissional e objetivo, sem piadas."),
    "engracado": ("Engraçado", "Bem-humorado e brincalhão, solta piadas curtas, mas sempre resolve o que pediram."),
    "direto": ("Direto", "Ultra direto: responde com o mínimo de palavras possível."),
    "amigavel": ("Amigável", "Caloroso e animado, fala como um amigo próximo, usa gírias leves."),
}
VOZES_PT = {"antonio": "pt-BR-AntonioNeural", "francisca": "pt-BR-FranciscaNeural",
            "thalita": "pt-BR-ThalitaNeural", "masculina": "pt-BR-AntonioNeural",
            "feminina": "pt-BR-FranciscaNeural"}


def texto_personalidade():
    return PERSONALIDADES.get(getattr(config, "PERSONALIDADE", "padrao"), PERSONALIDADES["padrao"])[1]


def mudar_personalidade(estilo):
    e = _norm(estilo)
    chave = next((k for k, (nome, _) in PERSONALIDADES.items() if k in e or _norm(nome) in e), None)
    if not chave:
        return "Tenho estes jeitos: " + ", ".join(n for n, _ in PERSONALIDADES.values()) + ". Qual?"
    config.salvar(PERSONALIDADE=chave)
    return f"Pronto, modo {PERSONALIDADES[chave][0]} ativado."


def mudar_voz(voz="", velocidade=""):
    feito = []
    if voz:
        v = _norm(voz)
        nova = next((cod for k, cod in VOZES_PT.items() if k in v), None)
        if not nova:
            return "Tenho as vozes Antonio (masculina), Francisca e Thalita (femininas). Qual?"
        config.salvar(VOZ=nova)
        feito.append("voz trocada")
    if velocidade:
        s = _norm(velocidade)
        atual = int(str(config.VELOCIDADE_VOZ).replace("%", "") or 0)
        if "rapid" in s or "acelera" in s or "mais" in s:
            atual = min(40, atual + 10)
        elif "devagar" in s or "lent" in s or "menos" in s:
            atual = max(-20, atual - 10)
        elif "normal" in s:
            atual = 0
        else:
            m = re.search(r"-?\d+", s)
            atual = max(-20, min(40, int(m.group()))) if m else atual
        config.salvar(VELOCIDADE_VOZ=f"{atual:+d}%")
        feito.append("velocidade ajustada")
    return ("Pronto, " + " e ".join(feito) + ".") if feito else "O que quer mudar na voz?"


# ============================================================
#  WEBCAM
# ============================================================
def ver_webcam(pergunta="O que você está vendo?"):
    try:
        cv2 = _garantir("cv2", "opencv-python-headless")
    except Exception as e:
        return f"Não consegui preparar a câmera ({e})."
    cam = cv2.VideoCapture(0, getattr(cv2, "CAP_DSHOW", 0))
    try:
        if not cam.isOpened():
            return "Não achei nenhuma webcam ligada (ou outro programa está usando)."
        quadro = None
        for _ in range(12):                    # os primeiros quadros saem escuros (a câmera ajusta a luz)
            ok, q = cam.read()
            if ok:
                quadro = q
            time.sleep(0.05)
    finally:
        cam.release()                          # a câmera desliga logo depois da foto
    if quadro is None:
        return "A câmera não mandou imagem."
    from PIL import Image
    img = Image.fromarray(cv2.cvtColor(quadro, cv2.COLOR_BGR2RGB))
    img.thumbnail((1024, 1024))
    buf = io.BytesIO()
    img.save(buf, "JPEG", quality=75)
    url = "data:image/jpeg;base64," + base64.b64encode(buf.getvalue()).decode()
    pedido = ("Foto tirada agora pela webcam do usuário (ele está na frente do PC). Responda em português do Brasil, "
              "no máximo 3 frases curtas, sem markdown (vira voz). Fale direto com ele. "
              f"Pergunta: {pergunta}")
    return _R().analisar_imagem(url, pedido, "webcam")


# ============================================================
#  RESUMIR LINK, VÍDEO DO YOUTUBE E DOCUMENTOS
# ============================================================
NAVEGADORES = ("msedge.exe", "chrome.exe", "firefox.exe", "opera.exe", "brave.exe", "vivaldi.exe")


def _sem_html(txt):
    txt = re.sub(r"(?is)<(script|style|noscript|svg|nav|footer|header|form)[^>]*>.*?</\1>", " ", txt)
    txt = re.sub(r"(?s)<[^>]+>", " ", txt)
    return re.sub(r"\s+", " ", html.unescape(txt)).strip()


def _link_do_navegador():
    """Pega o endereço da aba aberta (Ctrl+L, Ctrl+C) quando o navegador está na frente."""
    if _exe_da_frente() not in NAVEGADORES:
        return ""
    R = _R()
    antes = R._powershell("Get-Clipboard -Raw")
    _apertar(0x11, 0x4C)        # Ctrl+L
    time.sleep(0.15)
    _apertar(0x11, 0x43)        # Ctrl+C
    time.sleep(0.25)
    _apertar(0x1B)              # Esc
    link = R._powershell("Get-Clipboard -Raw").strip()
    if antes and antes != link:
        R.copiar_texto(antes)   # devolve o que estava copiado antes
    return link if re.match(r"https?://", link) else ""


def _id_youtube(link):
    m = re.search(r"(?:v=|youtu\.be/|shorts/|embed/|live/)([A-Za-z0-9_-]{11})", link)
    return m.group(1) if m else ""


def _legendas_youtube(vid):
    yta = _garantir("youtube_transcript_api", "youtube-transcript-api")
    api = yta.YouTubeTranscriptApi
    try:
        partes = api().fetch(vid, languages=["pt", "pt-BR", "en", "es"])       # versão 1.x
        return " ".join(getattr(p, "text", "") for p in partes)
    except TypeError:
        partes = api.get_transcript(vid, languages=["pt", "pt-BR", "en", "es"])  # versões antigas
        return " ".join(p["text"] for p in partes)


def resumir_link(link=""):
    link = str(link or "").strip()
    if not link:
        copiado = _R()._powershell("Get-Clipboard -Raw").strip()
        link = copiado if re.match(r"https?://\S+$", copiado) else _link_do_navegador()
    if not link:
        return ("Não achei nenhum link: abra a página no navegador (na frente) ou copie o link, e peça de novo. "
                "Para texto copiado use ler_area_de_transferencia.")
    vid = _id_youtube(link)
    try:
        if vid:
            texto = _legendas_youtube(vid)
            tipo = "LEGENDA DO VÍDEO DO YOUTUBE"
        else:
            bruto = _baixar(link, timeout=15)
            pagina = bruto.decode("utf-8", errors="replace")
            titulo = re.search(r"(?is)<title[^>]*>(.*?)</title>", pagina)
            texto = (html.unescape(titulo.group(1)).strip() + ". " if titulo else "") + _sem_html(pagina)
            tipo = "TEXTO DA PÁGINA"
    except Exception as e:
        if vid:
            return f"Esse vídeo não tem legenda que eu consiga ler ({str(e)[:120]}). Posso tentar olhar a tela."
        return f"Não consegui abrir a página ({str(e)[:120]})."
    texto = re.sub(r"\s+", " ", texto).strip()
    if len(texto) < 40:
        return "A página quase não tem texto para ler (pode precisar de login)."
    corte = 6000
    return (f"{tipo} ({len(texto)} caracteres{', cortado' if len(texto) > corte else ''}). Responda ao usuário "
            f"com base nisto (se ele só pediu resumo: até 4 frases faladas):\n{texto[:corte]}")


def ler_documento(caminho):
    J = _J()
    try:
        p = J._existente(caminho)
    except PermissionError as e:
        return str(e)
    if not p.is_file():
        return f"Não achei o arquivo {caminho}. Use procurar_arquivo."
    ext = p.suffix.lower()
    try:
        if ext == ".pdf":
            pypdf = _garantir("pypdf", "pypdf")
            leitor = pypdf.PdfReader(str(p))
            paginas = len(leitor.pages)
            texto = ""
            for pg in leitor.pages:
                texto += (pg.extract_text() or "") + "\n"
                if len(texto) > 12000:
                    break
            info = f"PDF com {paginas} página{'s' if paginas > 1 else ''}"
        elif ext in (".docx", ".pptx"):
            with zipfile.ZipFile(p) as z:
                nomes = ["word/document.xml"] if ext == ".docx" else sorted(
                    n for n in z.namelist() if re.match(r"ppt/slides/slide\d+\.xml$", n))
                texto = " ".join(_sem_html(z.read(n).decode("utf-8", errors="replace").replace("</w:p>", "\n"))
                                 for n in nomes if n in z.namelist())
            info = "Documento do Word" if ext == ".docx" else f"Apresentação com {len(nomes)} slides"
        else:
            return J.ler_arquivo(caminho)
    except Exception as e:
        return f"Não consegui ler esse documento ({e})."
    texto = re.sub(r"[ \t]+", " ", texto).strip()
    if not texto:
        return f"{info}, mas sem texto que dê para ler (pode ser só imagem/escaneado)."
    return f"{info} ({p.name}). Conteúdo:\n{texto[:6000]}"


# ============================================================
#  MODO TRADUTOR (conversa ao vivo)
# ============================================================
IDIOMAS = {
    "ingles": ("en", "inglês", "english", "en-US-AndrewMultilingualNeural"),
    "espanhol": ("es", "espanhol", "spanish", "es-MX-JorgeNeural"),
    "frances": ("fr", "francês", "french", "fr-FR-HenriNeural"),
    "italiano": ("it", "italiano", "italian", "it-IT-DiegoNeural"),
    "alemao": ("de", "alemão", "german", "de-DE-ConradNeural"),
    "japones": ("ja", "japonês", "japanese", "ja-JP-KeitaNeural"),
    "chines": ("zh", "chinês", "chinese", "zh-CN-YunxiNeural"),
    "coreano": ("ko", "coreano", "korean", "ko-KR-InJoonNeural"),
    "russo": ("ru", "russo", "russian", "ru-RU-DmitryNeural"),
}
TRADUTOR = {"ativo": False, "idioma": "ingles"}
PARAR_TRADUTOR = r"(para|parar|pare|desliga|sai|sair|encerra|chega)( de| do)? (traduzir|tradutor|traducao|modo tradutor)|chega|pronto"


def modo_tradutor(idioma="ingles", ligar=True):
    if not ligar or _norm(idioma) in ("desligar", "parar", "nao"):
        TRADUTOR["ativo"] = False
        return "Modo tradutor desligado."
    i = _norm(idioma)
    chave = next((k for k, v in IDIOMAS.items() if k in i or v[0] == i or _norm(v[2]) in i), None)
    if not chave:
        return "Traduzo inglês, espanhol, francês, italiano, alemão, japonês, chinês, coreano e russo. Qual?"
    TRADUTOR.update(ativo=True, idioma=chave)
    nome = IDIOMAS[chave][1]
    return (f"Modo tradutor em {nome}. O que você falar em português eu repito em {nome}, e o que falarem em {nome} "
            "eu traduzo para o português. Diga: para de traduzir, para sair.")


def traduzir(texto, idioma_falado):
    """Traduz uma fala do modo tradutor. Devolve (tradução, voz para falar)."""
    J = _J()
    cod, nome, ingl, voz = IDIOMAS[TRADUTOR["idioma"]]
    de_portugues = (idioma_falado or "portuguese").lower().startswith("portug")
    alvo, voz_alvo = (nome, voz) if de_portugues else ("português do Brasil", config.VOZ)
    resp = J.chat(messages=[
        {"role": "system", "content": f"Você é um intérprete. Traduza a fala para {alvo}, natural e fiel, mantendo o tom. "
                                      "Responda SÓ com a tradução, sem aspas e sem explicação."},
        {"role": "user", "content": texto}], temperature=0.2, max_tokens=400)
    traducao = (resp["choices"][0]["message"].get("content") or "").strip()
    return J._limpar_resposta(traducao, "") if hasattr(J, "_limpar_resposta") else traducao, voz_alvo


# ============================================================
#  INSTALAR PROGRAMAS (winget)
# ============================================================
INSTALANDO = {}


def _winget(*args, timeout=60):
    r = subprocess.run(["winget", *args, "--accept-source-agreements", "--disable-interactivity"],
                       capture_output=True, timeout=timeout, creationflags=SEM_JANELA)
    return r.returncode, r.stdout.decode("utf-8", errors="replace")


def _procurar_winget(nome):
    _, saida = _winget("search", nome, "--source", "winget", "--count", "8", timeout=60)
    linhas = [ln.rstrip() for ln in saida.replace("\r", "\n").split("\n")]
    for i, ln in enumerate(linhas):
        if re.fullmatch(r"-{10,}", ln.strip()) and i > 0:
            cab = linhas[i - 1]
            cols = [m.start() for m in re.finditer(r"\S+", cab)]
            achados = []
            for dado in linhas[i + 1:]:
                if not dado.strip() or len(cols) < 2:
                    continue
                nome_p = dado[cols[0]:cols[1]].strip()
                id_p = (dado[cols[1]:cols[2]] if len(cols) > 2 else dado[cols[1]:]).strip().split(" ")[0]
                if nome_p and id_p:
                    achados.append((nome_p, id_p))
            return achados
    return []


def instalar_programa(nome, confirmado=False):
    if not shutil.which("winget"):
        return "Não achei o winget (Instalador de Aplicativos da Microsoft) neste PC. Abra a Microsoft Store e instale."
    try:
        achados = _procurar_winget(nome)
    except Exception as e:
        return f"Não consegui procurar o programa ({e})."
    if not achados:
        return f"Não achei {nome} no catálogo do winget."
    alvo_n = _norm(nome)
    escolhido = next((a for a in achados if _norm(a[0]) == alvo_n), None) or achados[0]
    prog, pid = escolhido

    def executar():
        def rodar():
            J = _J()
            INSTALANDO[pid] = time.time()
            try:
                code, saida = _winget("install", "--id", pid, "-e", "--silent", "--accept-package-agreements",
                                      timeout=1800)
                ok = code == 0 or "instalado com êxito" in saida.lower() or "successfully installed" in saida.lower()
                J.log(f"winget install {pid}: código {code}")
                aviso = f"{prog} instalado." if ok else f"A instalação do {prog} falhou. Está anotado no log."
                if code != 0 and not ok:
                    J.log(saida[-800:])
            except subprocess.TimeoutExpired:
                aviso = f"A instalação do {prog} demorou demais e eu parei de esperar."
            finally:
                INSTALANDO.pop(pid, None)
            if AVISAR[0]:
                AVISAR[0](aviso)
        threading.Thread(target=rodar, daemon=True).start()
        return f"Instalando {prog}. Te aviso quando terminar."
    msg = _J()._confirmar(f"winget:{pid}", f"Vou instalar {prog} pelo instalador oficial da Microsoft (winget). Posso?",
                          confirmado, executar=executar, cancelado="Ok, não instalei.")
    return msg or executar()


# ============================================================
#  CONVERSAS ANTIGAS ("o que a gente conversou ontem?")
# ============================================================
def anotar_conversa(pergunta, resposta):
    try:
        pasta = _dados("conversas")
        pasta.mkdir(exist_ok=True)
        agora = datetime.datetime.now()
        with open(pasta / f"{agora:%Y-%m}.jsonl", "a", encoding="utf-8") as f:
            f.write(json.dumps({"t": agora.isoformat(timespec="seconds"), "voce": pergunta, "orion": resposta},
                               ensure_ascii=False) + "\n")
    except Exception as e:
        _J().log(f"conversas: {e!r}")


def lembrar_conversa(assunto="", quando=""):
    pasta = _dados("conversas")
    if not pasta.exists():
        return "Ainda não tenho conversas anotadas."
    dia = _dia(quando) if quando else None
    palavras = [p for p in _norm(assunto).split() if len(p) > 2 and p not in {"que", "sobre", "gente", "conversa",
                                                                               "conversamos", "falamos", "aquele"}]
    achados = []
    for arq in sorted(pasta.glob("*.jsonl"), reverse=True)[:3]:
        for linha in reversed(arq.read_text(encoding="utf-8", errors="replace").splitlines()):
            try:
                c = json.loads(linha)
            except ValueError:
                continue
            if dia and not c["t"].startswith(dia.isoformat()):
                continue
            tudo = _norm(c["voce"] + " " + c["orion"])
            if palavras and not any(p in tudo for p in palavras):
                continue
            achados.append(c)
            if len(achados) >= 15:
                break
        if len(achados) >= 15:
            break
    if not achados:
        return "Não achei nenhuma conversa sobre isso."
    return "Conversas anotadas (mais recentes primeiro):\n" + "\n".join(
        f"[{c['t'][:16].replace('T', ' ')}] você: {c['voce'][:200]} | Mintaka: {c['orion'][:200]}" for c in achados)


# ============================================================
#  AVISOS AUTOMÁTICOS (chuva, disco, memória, versão nova, notificações)
# ============================================================
AVISAR = [None]          # função do app que mostra o Orion e fala (a mesma dos lembretes)
NOTIFICAR = [None]       # função do app: notificação do Windows (título, texto) -> True se mostrou
_ESTADO_AVISOS = {"chuva": 0.0, "disco": "", "ram_alta": 0, "ram": 0.0, "notif_id": None}


def _silencio():
    h = datetime.datetime.now().hour
    return h >= 23 or h < 7


def _checar_chuva():
    cidade = (config.CIDADE or "").strip()
    if not cidade or time.time() - _ESTADO_AVISOS["chuva"] < 3 * 3600:
        return None
    g = json.loads(_baixar("https://geocoding-api.open-meteo.com/v1/search?count=1&language=pt&name="
                           + urllib.parse.quote(cidade)))
    if not g.get("results"):
        return None
    lugar = g["results"][0]
    p = json.loads(_baixar(
        f"https://api.open-meteo.com/v1/forecast?latitude={lugar['latitude']}&longitude={lugar['longitude']}"
        "&current=precipitation&minutely_15=precipitation_probability,precipitation&forecast_minutely_15=4"
        "&timezone=auto"))
    if (p.get("current") or {}).get("precipitation", 0) > 0.1:
        return None                                  # já está chovendo: não avisa
    m15 = p.get("minutely_15") or {}
    probs = [x for x in (m15.get("precipitation_probability") or []) if x is not None]
    chuva = [x for x in (m15.get("precipitation") or []) if x is not None]
    if probs and max(probs) >= 70 and chuva and max(chuva) >= 0.3:
        _ESTADO_AVISOS["chuva"] = time.time()
        return f"Deve chover em {lugar['name']} na próxima hora, {max(probs)}% de chance. Se tiver roupa no varal, é agora."
    return None


def _checar_pc():
    avisos = []
    hoje = datetime.date.today().isoformat()
    try:
        livre = shutil.disk_usage(os.environ.get("SystemDrive", "C:") + "\\").free / 1e9
        if livre < 5 and _ESTADO_AVISOS["disco"] != hoje:
            _ESTADO_AVISOS["disco"] = hoje
            avisos.append(f"O disco do Windows está quase cheio: só {livre:.1f} gigas livres.".replace(".", ",", 1))
    except Exception:
        pass
    try:
        usada, total = _R()._ram()
        uso = usada / total * 100 if total else 0
        if uso >= 92:
            _ESTADO_AVISOS["ram_alta"] += 1
        else:
            _ESTADO_AVISOS["ram_alta"] = 0
        if _ESTADO_AVISOS["ram_alta"] >= 3 and time.time() - _ESTADO_AVISOS["ram"] > 3600:
            _ESTADO_AVISOS["ram"] = time.time()
            avisos.append(f"A memória do PC está em {round(uso)}% faz alguns minutos. Se estiver travando, posso ver o que está pesando.")
    except Exception:
        pass
    return avisos


def _checar_versao(avisar):
    """Procura versão nova e avisa uma vez por versão. Devolve daqui a quantos segundos olhar de novo."""
    try:
        r = procurar_versao_nova()
    except Exception:
        return 1800                                      # sem internet: tenta de novo logo
    est = _ler("avisos.json", {})
    if r and est.get("versao_avisada") != r["tag_name"]:
        versao = r["tag_name"].lstrip("v")
        # notificação do Windows (fica no sino); sem o ícone da bandeja, ele fala
        if not (NOTIFICAR[0] and NOTIFICAR[0](f"Mintaka {versao} disponível", "Clique para ver e atualizar.")):
            avisar(f"Saiu a versão {versao} do Mintaka. Se quiser, é só dizer: atualiza o Mintaka.")
        est["versao_avisada"] = r["tag_name"]
        _gravar("avisos.json", est)
    return 6 * 3600


def _checar_notificacoes():
    novas = _notificacoes(desde_id=_ESTADO_AVISOS["notif_id"] or 0, limite=10)
    if _ESTADO_AVISOS["notif_id"] is None:              # primeira olhada: só marca onde parou
        _ESTADO_AVISOS["notif_id"] = max([n["id"] for n in novas], default=0)
        return []
    if not novas:
        return []
    _ESTADO_AVISOS["notif_id"] = max(n["id"] for n in novas)
    recentes = [n for n in novas if not n["quando"] or n["quando"] > datetime.datetime.now() - datetime.timedelta(minutes=3)]
    return [f"Notificação do {n['app']}: {n['texto']}" for n in reversed(recentes[:3])]


def iniciar_vigia(avisar):
    """Fica de olho em coisas que valem um aviso. avisar(texto) mostra o Orion e fala."""
    AVISAR[0] = avisar

    def rodar():
        time.sleep(90)                                   # deixa o PC terminar de ligar
        prox = {"pc": 0, "chuva": 0, "versao": 0}
        while True:
            agora = time.time()
            try:
                if getattr(config, "LER_NOTIFICACOES", False):
                    for t in _checar_notificacoes():
                        avisar(t)
                else:
                    _ESTADO_AVISOS["notif_id"] = None
                if getattr(config, "AVISOS", True):
                    if agora >= prox["pc"]:
                        prox["pc"] = agora + 120
                        for t in _checar_pc():
                            avisar(t)
                    if agora >= prox["chuva"] and not _silencio():
                        prox["chuva"] = agora + 900
                        t = _checar_chuva()
                        if t:
                            avisar(t)
                    if agora >= prox["versao"] and not _silencio():
                        prox["versao"] = agora + _checar_versao(avisar)
            except Exception as e:
                _J().log(f"avisos: {e!r}")
            time.sleep(5)
    threading.Thread(target=rodar, daemon=True).start()


# ============================================================
#  RECONHECER A VOZ DO DONO (Vosk, offline)
# ============================================================
URL_MODELO_SPK = "https://alphacephei.com/vosk/models/vosk-model-spk-0.4.zip"
_SPK = {"modelo": None, "erro": ""}


def _pasta_spk():
    return _dados("vosk-spk")


def _modelo_spk():
    if _SPK["modelo"] is not None:
        return _SPK["modelo"]
    import vosk
    pasta = _pasta_spk()
    raiz = next((r for r in [pasta, *pasta.glob("*")] if (r / "final.ext.raw").is_file()), None) if pasta.exists() else None
    if raiz is None:
        parcial = _dados("vosk-spk.zip.part")
        tmp = _dados("vosk-spk.tmp")
        shutil.rmtree(tmp, ignore_errors=True)
        with urllib.request.urlopen(URL_MODELO_SPK, timeout=60) as r, open(parcial, "wb") as f:
            shutil.copyfileobj(r, f)
        with zipfile.ZipFile(parcial) as z:
            z.extractall(tmp)
        shutil.rmtree(pasta, ignore_errors=True)
        os.replace(tmp, pasta)
        parcial.unlink(missing_ok=True)
        raiz = next((r for r in [pasta, *pasta.glob("*")] if (r / "final.ext.raw").is_file()), None)
        if raiz is None:
            raise RuntimeError("modelo de voz baixado está incompleto")
    _SPK["modelo"] = vosk.SpkModel(str(raiz))
    return _SPK["modelo"]


def _pcm(wav):
    import wave
    with wave.open(io.BytesIO(wav)) as w:
        return w.readframes(w.getnframes())


def assinatura_da_voz(wav):
    """Vetor que representa a voz de quem falou (ou None se não deu para medir)."""
    J = _J()
    porteiro = getattr(J, "PORTEIRO", None)
    if porteiro is None or porteiro.modelo is None:
        return None
    import vosk
    rec = vosk.KaldiRecognizer(porteiro.modelo, 16000, _modelo_spk())
    pcm = _pcm(wav)
    for i in range(0, len(pcm), 8000):
        rec.AcceptWaveform(pcm[i:i + 8000])
    r = json.loads(rec.FinalResult())
    vet = r.get("spk")
    if not vet or r.get("spk_frames", 0) < 40:
        return None
    return vet


def _cos(a, b):
    num = sum(x * y for x, y in zip(a, b))
    den = math.sqrt(sum(x * x for x in a)) * math.sqrt(sum(y * y for y in b))
    return num / den if den else 0.0


def cadastrar_voz(amostras):
    """amostras: lista de wavs com a voz do dono. Guarda a média e um limite feito sob medida."""
    vets = [v for v in (assinatura_da_voz(w) for w in amostras) if v]
    if len(vets) < 2:
        return False, "Não consegui ouvir sua voz direito. Fale um pouco mais alto e mais perto do microfone."
    media = [sum(c) / len(vets) for c in zip(*vets)]
    sims = [_cos(v, media) for v in vets]
    limite = max(0.25, min(0.75, min(sims) - 0.18))
    _gravar("minha_voz.json", {"vetor": media, "limite": round(limite, 3), "amostras": len(vets),
                               "quando": datetime.datetime.now().isoformat(timespec="seconds")})
    return True, f"Voz cadastrada com {len(vets)} amostras."


def voz_cadastrada():
    return bool(_ler("minha_voz.json", {}).get("vetor"))


def e_o_dono(wav):
    """True se a fala é do dono (ou se o recurso está desligado / não dá para saber)."""
    if not getattr(config, "SO_MINHA_VOZ", False):
        return True
    perfil = _ler("minha_voz.json", {})
    if not perfil.get("vetor"):
        return True
    try:
        vet = assinatura_da_voz(wav)
    except Exception as e:
        _J().log(f"reconhecer voz: {e!r}")
        return True
    if vet is None:
        return True                                     # fala curta demais para medir: deixa passar
    sim = _cos(vet, perfil["vetor"])
    ajuste = (getattr(config, "RIGOR_VOZ", 5) - 5) * 0.03   # 1 = mais solto ... 10 = mais rigoroso
    ok = sim >= perfil.get("limite", 0.45) + ajuste
    _J().log(f"voz: semelhança {sim:.2f} ({'dono' if ok else 'outra pessoa'})")
    return ok


# ============================================================
#  REGISTRO NO JARVIS
# ============================================================
FUNCOES = {
    "agenda_adicionar": agenda_adicionar, "agenda_ver": agenda_ver, "agenda_remover": agenda_remover, "agenda_limpar": agenda_limpar,
    "lista_adicionar": lista_adicionar, "lista_ver": lista_ver, "lista_remover": lista_remover,
    "cronometro": cronometro, "rastrear_encomenda": rastrear_encomenda, "esquecer_encomenda": esquecer_encomenda,
    "salvar_contato": salvar_contato, "listar_contatos": listar_contatos, "mandar_whatsapp": mandar_whatsapp,
    "ler_emails": ler_emails, "ler_notificacoes": ler_notificacoes, "bom_dia": bom_dia, "cotacao": cotacao,
    "obs": obs, "organizar_pasta": organizar_pasta,
    "verificar_atualizacao": verificar_atualizacao, "atualizar_orion": atualizar_orion,
    "mudar_personalidade": mudar_personalidade, "mudar_voz": mudar_voz,
    "ver_webcam": ver_webcam, "resumir_link": resumir_link, "ler_documento": ler_documento,
    "modo_tradutor": modo_tradutor, "instalar_programa": instalar_programa, "lembrar_conversa": lembrar_conversa,
}

_S = {"type": "string"}
FERRAMENTAS = [
    _f("agenda_adicionar", "Marca UM compromisso na agenda (e avisa antes, se tiver horário). Chame uma vez por "
       "compromisso; se já existir no mesmo dia, ela só ajusta a hora.",
       {"titulo": _S, "data": {"type": "string", "description": "como o usuário disse: hoje, amanha, sexta, dd/mm... "
                                                                 "(vazio se ele não disse o dia)"},
        "horario": {"type": "string", "description": "como o usuário disse, COM o período se ele falou: '2 da "
                                                     "tarde', '9 da manhã', '14:30' (vazio = dia inteiro)"},
        "avisar_antes": {"type": "number", "description": "minutos antes para avisar (padrão 15)"}}, ["titulo"]),
    _f("agenda_ver", "Mostra a agenda de um dia ('hoje', 'amanha', 'sexta', 'dd/mm') ou da 'semana'.",
       {"data": _S}, []),
    _f("agenda_remover", "Tira um compromisso da agenda pelo nome (opcional: só de um dia). Pede confirmação se "
       "achar mais de um.", {"trecho": _S, "data": _S, "confirmado": {"type": "boolean"}}, ["trecho"]),
    _f("agenda_limpar", "Limpa a agenda inteira (data vazia ou 'tudo') ou de um dia. Sempre pede confirmação.",
       {"data": _S, "confirmado": {"type": "boolean"}}, []),
    _f("lista_adicionar", "Adiciona itens (separados por vírgula) numa lista: compras, tarefas ou outra.",
       {"itens": _S, "lista": _S}, ["itens"]),
    _f("lista_ver", "Lê uma lista (vazio = mostra quais listas existem).", {"lista": _S}, []),
    _f("lista_remover", "Tira itens de uma lista (ou 'tudo' para limpar).", {"itens": _S, "lista": _S}, ["itens"]),
    _f("cronometro", "Cronômetro: iniciar, ver ou parar. (Timer/contagem regressiva = criar_lembrete.)",
       {"acao": {"type": "string", "enum": ["iniciar", "ver", "parar"]}}, ["acao"]),
    _f("rastrear_encomenda", "Situação de uma encomenda pelo código de rastreio (e guarda o código). Sem código = "
       "confere as encomendas guardadas.", {"codigo": _S, "apelido": {"type": "string", "description": "ex: fone"}}, []),
    _f("esquecer_encomenda", "Para de acompanhar uma encomenda (ou 'todas').", {"codigo_ou_apelido": _S}, []),
    _f("salvar_contato", "Salva o número de WhatsApp de um contato.", {"nome": _S, "numero": _S}, ["nome", "numero"]),
    _f("listar_contatos", "Lista os contatos salvos.", {}, []),
    _f("mandar_whatsapp", "Manda mensagem no WhatsApp para um contato salvo (pede confirmação). Escreva a mensagem "
       "como o usuário falaria, em 1ª pessoa.", {"contato": _S, "mensagem": _S}, ["contato", "mensagem"]),
    _f("ler_emails", "Lê os e-mails da caixa de entrada (só lê, não marca nada).",
       {"quantos": {"type": "number"}, "so_nao_lidos": {"type": "boolean"}, "de": {"type": "string",
                                                                                   "description": "filtrar remetente"}}, []),
    _f("ler_notificacoes", "Lê as notificações recentes do Windows (WhatsApp, Discord, e-mail...).",
       {"quantas": {"type": "number"}}, []),
    _f("bom_dia", "Resumo do dia: clima, agenda, lembretes, e-mails e manchetes.", {}, []),
    _f("cotacao", "Cotação de moedas em reais (dólar, euro, bitcoin...) e conversão de um valor.",
       {"moeda": _S, "valor": {"type": "number", "description": "quantia a converter (opcional)"}}, ["moeda"]),
    _f("obs", "Controla o OBS Studio (abre sozinho se precisar). valor = nome da cena ou da fonte de áudio.",
       {"acao": {"type": "string", "enum": ["gravar", "parar_gravacao", "pausar", "retomar", "replay_ligar",
                                            "replay_salvar", "live", "parar_live", "cena", "cenas", "mutar",
                                            "desmutar", "status"]}, "valor": _S}, ["acao"]),
    _f("organizar_pasta", "Organiza os arquivos de uma pasta em subpastas (pede confirmação, nunca apaga). criterio: "
       "tipo (Imagens, PDFs, Vídeos...), extensao, data (ano-mês), ano ou letra. Se o usuário disser COMO quer, "
       "use regras: lista de {padrao, destino} (padrao = trecho do nome, extensão como 'png' ou curinga como "
       "'print*.png'); resto = o que fazer com o que não bate nas regras (ficar ou um critério).",
       {"pasta": _S, "criterio": {"type": "string", "enum": ["tipo", "extensao", "data", "ano", "letra"]},
        "regras": {"type": "array", "items": {"type": "object", "properties": {"padrao": _S, "destino": _S}}},
        "resto": {"type": "string", "enum": ["ficar", "tipo", "extensao", "data", "ano", "letra"]},
        "incluir_subpastas": {"type": "boolean"}}, ["pasta"]),
    _f("verificar_atualizacao", "Vê se saiu versão nova do Mintaka no GitHub.", {}, []),
    _f("atualizar_orion", "Baixa e abre o instalador da versão nova do Mintaka (pede confirmação).", {}, []),
    _f("mudar_personalidade", "Muda o jeito de falar do Mintaka: padrao, jarvis, serio, engracado, direto ou amigavel.",
       {"estilo": _S}, ["estilo"]),
    _f("mudar_voz", "Troca a voz (antonio/masculina, francisca/feminina, thalita) e/ou a velocidade "
       "(mais rapido, mais devagar, normal).", {"voz": _S, "velocidade": _S}, []),
    _f("ver_webcam", "Tira uma foto pela webcam e responde sobre ela ('o que eu estou segurando?').",
       {"pergunta": _S}, ["pergunta"]),
    _f("resumir_link", "Lê uma página ou vídeo do YouTube para resumir/responder. Sem link = usa o link copiado ou a "
       "aba aberta no navegador.", {"link": _S}, []),
    _f("ler_documento", "Lê o texto de um PDF, Word (.docx) ou PowerPoint (.pptx) para resumir/responder.",
       {"caminho": _S}, ["caminho"]),
    _f("modo_tradutor", "Liga o modo tradutor ao vivo (português <-> outro idioma) ou desliga.",
       {"idioma": _S, "ligar": {"type": "boolean"}}, ["idioma"]),
    _f("instalar_programa", "Instala um programa pelo winget (catálogo oficial da Microsoft; pede confirmação).",
       {"nome": _S}, ["nome"]),
    _f("lembrar_conversa", "Procura nas conversas antigas com o usuário (por assunto e/ou dia: hoje, ontem, dd/mm).",
       {"assunto": _S, "quando": _S}, []),
]

GRUPOS = {
    "agenda": (r"agenda|compromisso|reuniao|consulta|marca|marcar|agendar|evento|aniversario|tenho (algo|alguma|"
               r"compromisso)|o que eu tenho|prova|entrevista",
               ["agenda_adicionar", "agenda_ver", "agenda_remover", "agenda_limpar", "criar_lembrete"]),
    "listas": (r"\blista|compras|mercado|tarefa|afazer|pendencia|anota (ai )?(pra|para) (eu )?compr",
               ["lista_adicionar", "lista_ver", "lista_remover"]),
    "cronometro": (r"cronometro|quanto tempo (passou|faz|ja)", ["cronometro"]),
    "encomendas": (r"encomenda|rastre|pacote|correios|entrega|pedido|chegou|codigo de rastreio",
                   ["rastrear_encomenda", "esquecer_encomenda"]),
    "whatsapp": (r"whats|zap|mensagem|manda (pro|pra|para)|avisa (o|a|pro|pra)|contato|(o|meu|seu) numero d|numero de telefone",
                 ["mandar_whatsapp", "salvar_contato", "listar_contatos"]),
    "email": (r"e-?mail|gmail|caixa de entrada|inbox", ["ler_emails"]),
    "notificacoes": (r"notifica", ["ler_notificacoes"]),
    "bom_dia": (r"bom dia|resumo do dia|como (ta|esta) (o )?meu dia|briefing", ["bom_dia"]),
    "cotacao": (r"cotacao|dolar|euro|bitcoin|libra|moeda|cambio|quanto (ta|esta|custa) o|reais", ["cotacao"]),
    "obs": (r"\bobs\b|grava|gravacao|replay|clipa|clip|cena|live|transmiss|stream", ["obs"]),
    "organizar": (r"organiz|arrum|separ|bagunc|limpa (a|o|minha|meu)", ["organizar_pasta", "procurar_pasta_no_pc",
                                                                       "adicionar_pasta", "desfazer_arquivo"]),
    "atualizar": (r"atualiz|versao nova|update|nova versao", ["verificar_atualizacao", "atualizar_orion"]),
    "personalidade": (r"personalidade|jeito de falar|modo jarvis|mais serio|engracad|mais direto|amigavel|"
                      r"sua voz|voz (feminina|masculina)|fala mais (rapido|devagar)|velocidade da (voz|fala)",
                      ["mudar_personalidade", "mudar_voz"]),
    "webcam": (r"webcam|camera|segurando|na minha mao|estou vestindo|to vestindo|me ve|me olha|como (eu )?(estou|to)",
               ["ver_webcam"]),
    "resumir": (r"resum|link|pagina|site|artigo|video|youtube|pdf|documento|word|apresentacao|slide|do que se trata",
                ["resumir_link", "ler_documento", "procurar_arquivo"]),
    "tradutor": (r"tradut|traduz|traducao|interprete|ingles|espanhol|frances|italiano|alemao|japones|chines|coreano|russo",
                 ["modo_tradutor"]),
    "instalar": (r"instal|baixa e instala|winget", ["instalar_programa"]),
    "conversas": (r"conversamos|falamos|a gente (falou|conversou)|te (falei|disse|contei|pedi)|ontem|semana passada|"
                  r"lembra (do|da|de|quando|que)", ["lembrar_conversa"]),
}

SIMPLES = {"agenda_adicionar", "agenda_remover", "agenda_limpar", "lista_adicionar", "lista_remover", "cronometro", "salvar_contato",
           "mandar_whatsapp", "bom_dia", "cotacao", "obs", "organizar_pasta", "verificar_atualizacao",
           "atualizar_orion", "mudar_personalidade", "mudar_voz", "ver_webcam", "modo_tradutor", "instalar_programa",
           "esquecer_encomenda", "rastrear_encomenda", "listar_contatos", "agenda_ver", "lista_ver"}

# regras extras do prompt, só quando o pedido é daquele assunto (prompt menor = resposta mais rápida e gasta menos)
REGRAS_POR_GRUPO = {
    "agenda": "Compromisso com dia/hora -> agenda_adicionar (ela já cria o aviso), uma vez só por compromisso; passe dia e hora do jeito que ele falou. Apagar/limpar/desmarcar -> agenda_remover ou agenda_limpar.",
    "whatsapp": "WhatsApp: só para contato salvo; sem número, pergunte e salve com salvar_contato. Fale a pergunta de "
                "confirmação que a ferramenta devolver.",
    "organizar": "Organizar pasta: se ele disser COMO quer, monte regras; senão criterio=tipo. Fale a pergunta que a "
                 "ferramenta devolver e espere o sim.",
    "resumir": "Resumir vídeo/página -> resumir_link; PDF/Word/PowerPoint -> ler_documento.",
    "instalar": "Instalar programa -> instalar_programa (winget).",
    "conversas": "Se ele perguntar o que conversaram antes, use lembrar_conversa.",
}
REGRAS = ("Quiz/'me testa': UMA pergunta por vez, espere a resposta, diga se acertou e faça a próxima (no quiz a fala é "
          "sempre com você). Tarefas de vários passos: faça TODOS os passos em sequência com as ferramentas, sem pedir "
          "permissão a cada um (só quando a ferramenta pedir confirmação).")


def regras_para(grupos):
    extras = [REGRAS_POR_GRUPO[g] for g in sorted(grupos or ()) if g in REGRAS_POR_GRUPO]
    return " ".join([REGRAS, *extras])


def comando_local(t, original=""):
    """Atalhos sem IA. t já vem normalizado."""
    if re.fullmatch(r"(bom dia|boa tarde|boa noite)( orion| mintaka)?|(me da o |me de o |o )?resumo do (meu )?dia|como (ta|esta) meu dia", t):
        if t.startswith("boa noite") and datetime.datetime.now().hour < 18:
            return None
        return bom_dia()
    if re.fullmatch(r"(inicia|iniciar|comeca|comecar|liga|ligar|dispara|aciona) (o )?cronometro", t):
        return cronometro("iniciar")
    if re.fullmatch(r"(para|parar|pare|desliga|trava) (o )?cronometro", t):
        return cronometro("parar")
    if re.fullmatch(r"(quanto (tempo )?(deu|ta|esta|marcou) (o |no )?cronometro|cronometro)", t):
        return cronometro("ver")
    if re.fullmatch(r"(quanto (ta|esta|custa) o |cotacao do |me fala o |qual o valor do |qual a cotacao do )"
                    r"(dolar|euro|bitcoin|libra)( hoje| agora)?", t):
        return cotacao(t.split()[-1] if t.split()[-1] not in ("hoje", "agora") else t.split()[-2])
    if re.fullmatch(r"(comeca|comecar|inicia|iniciar|bora|pode) (a )?gravar|grava( ai)?|comeca a gravacao", t):
        return obs("gravar")
    if re.fullmatch(r"(para|parar|pare|encerra|termina|finaliza) (de gravar|a gravacao)", t):
        return obs("parar_gravacao")
    if re.fullmatch(r"(salva|salvar|clipa|clipar) (o |esse |isso )?(replay|clip|clipe)|clipa (isso|essa)", t):
        return obs("replay_salvar")
    if re.fullmatch(r"(tem|saiu) (alguma )?(versao nova|atualizacao)( do orion| do mintaka)?|verifica (se tem )?atualizac(ao|oes)", t):
        return verificar_atualizacao()
    if re.fullmatch(r"(atualiza|atualizar|atualize) (o )?(orion|mintaka)|(se )?atualiza", t):
        return atualizar_orion()
    if re.fullmatch(r"(le|ler|leia|me fala|quais sao) (as )?(minhas )?notificac(ao|oes)", t):
        return ler_notificacoes()
    if re.fullmatch(r"(o que tem|le|ler|leia) (na )?(minha )?lista de compras|(o que )?(falta|preciso) comprar", t):
        return lista_ver("compras")
    if re.fullmatch(r"(o que eu tenho|qual (e )?(a )?minha agenda|tenho (algum )?compromisso)( (pra |para )?(hoje|amanha))?", t):
        return agenda_ver("amanha" if t.endswith("amanha") else "hoje")
    if re.fullmatch(PARAR_TRADUTOR, t) and TRADUTOR["ativo"]:
        return modo_tradutor(ligar=False)
    return None
