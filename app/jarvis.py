"""
JARVIS — assistente de voz pessoal
IA: Groq (gratuito) | Voz: edge-tts | Memória: arquivos JSON locais
"""
import datetime
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import queue
import string
from collections import deque
from difflib import SequenceMatcher
import unicodedata
import time
import urllib.parse
import wave
import webbrowser
from pathlib import Path

import array
import math
import uuid
import urllib.request
import urllib.error

import orion_caminhos as CAMINHOS   # organiza as pastas (antes de ler qualquer configuração)
import config
import orion_apps as APPS
import orion_comandos as COMANDOS
import orion_rede as REDE
import orion_voz as VOZ_RAPIDA

PASTA = CAMINHOS.APP          # código
RAIZ = CAMINHOS.RAIZ          # pasta principal do Orion
DADOS = CAMINHOS.DADOS        # chaves, memória, configurações, log
ARQ_MEMORIA = DADOS / "memoria.json"
ARQ_HISTORICO = DADOS / "historico.json"
ARQ_PASTAS = DADOS / "pastas_extras.json"
ARQ_LOG = DADOS / "orion_log.txt"


def log(msg):
    """Guarda o que aconteceu em orion_log.txt (para achar problemas depois).
    Nunca passe aqui o texto de falas que não eram com o assistente: o usuário pediu para não guardar (2026-12-14)."""
    try:
        if ARQ_LOG.exists() and ARQ_LOG.stat().st_size > 1_000_000:
            ARQ_LOG.replace(DADOS / "orion_log_antigo.txt")
        with open(ARQ_LOG, "a", encoding="utf-8") as f:
            f.write(f"{datetime.datetime.now():%d/%m %H:%M:%S}  {msg}\n")
    except Exception:
        pass

CHAVE = os.getenv("GROQ_API_KEY", "").strip()
if (not CHAVE or CHAVE.startswith("cole")) and (DADOS / "chave.txt").exists():
    CHAVE = (DADOS / "chave.txt").read_text(encoding="utf-8").strip()
if not CHAVE or CHAVE.startswith("cole"):
    # Sem chave ainda (acabou de instalar): o app abre e pede a chave na tela "Vamos configurar o seu Orion".
    CHAVE = ""
    if sys.stdout is not None and __name__ == "__main__":
        print("\n[AVISO] Falta a chave do Groq: coloque em dados\\chave.txt ou nas Configurações.\n")

API = "https://api.groq.com/openai/v1"


class RateLimitError(Exception):
    pass


class APIError(Exception):
    pass


def _demorou(e):
    return isinstance(e, TimeoutError) or isinstance(getattr(e, "reason", None), TimeoutError) or "timed out" in str(e)


def _requisicao(caminho, corpo, tipo, base=None, chave=None, timeout=60):
    url = (base or API) + caminho
    cab = {"Authorization": f"Bearer {chave or CHAVE}", "Content-Type": tipo, "User-Agent": "jarvis/1.0"}
    try:
        try:
            return json.loads(REDE.postar(url, corpo, cab, timeout).decode("utf-8"))
        except (urllib.error.URLError, ConnectionError, TimeoutError, OSError) as e:
            if isinstance(e, urllib.error.HTTPError):
                raise
            if _demorou(e):                      # servidor lento: não insiste, quem chamou tenta outro modelo
                raise APIError(f"demorou mais de {timeout}s")
            time.sleep(0.7)                      # internet engasgou: tenta mais uma vez
            return json.loads(REDE.postar(url, corpo, cab, timeout).decode("utf-8"))
    except urllib.error.HTTPError as e:
        detalhe = e.read().decode("utf-8", "replace")
        if e.code == 429:
            raise RateLimitError(detalhe)
        raise APIError(f"HTTP {e.code}: {detalhe}")
    except urllib.error.URLError as e:
        raise APIError(f"Sem conexão: {e.reason}")
    except (ConnectionError, TimeoutError, OSError) as e:
        raise APIError(f"Sem conexão: {e!r}")


_AQUECIDO = [0.0]


def aquecer():
    """Abre as conexões (transcrição/IA e voz) enquanto a pessoa ainda está falando: a resposta sai mais rápido."""
    if time.time() - _AQUECIDO[0] < 1:
        return
    _AQUECIDO[0] = time.time()
    threading.Thread(target=REDE.aquecer, args=(API,), daemon=True).start()
    if config_tem_voz():
        VOZ_RAPIDA.aquecer()
    if INDICE.idade_minima() > 600:
        INDICE.preparar(list(_raizes().values()), 8)


FRASES_FIXAS = ["Pronto.", "Feito.", "Fechado.", "Minimizado.", "Maximizado.", "Volume aumentado.", "Volume diminuído.",
                "Som ligado.", "Pausei.", "Continuando.", "Próxima.", "Voltando.", "Abrindo o site.", "Luz noturna ligada.",
                "Luz noturna desligada.", "Ok, não mudei nada.", "Não entendi direito, pode repetir?"]


def preparar_em_segundo_plano():
    """Depois de abrir: conhece os programas instalados e os nomes dos arquivos, sem pressa e fora da tela."""
    def rodar():
        time.sleep(15)                       # deixa o Windows e o Orion terminarem de abrir
        APPS.preparar()
        INDICE.preparar(list(_raizes().values()), 8)
        if config_tem_voz():
            try:
                VOZ_RAPIDA.guardar(FRASES_FIXAS + [f"{config.NOME_ASSISTENTE} online."], config.VOZ, config.VELOCIDADE_VOZ)
            except Exception as e:
                log(f"frases prontas: {e!r}")
    threading.Thread(target=rodar, daemon=True).start()


def config_tem_voz():
    import importlib.util
    return importlib.util.find_spec("edge_tts") is not None


def _json_compacto(obj):
    """JSON sem espaços e com acentos de verdade (\\u00e7 vira ç): o mesmo pedido em menos tokens."""
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":")).encode("utf-8")


def _ler_chave(arquivo):
    p = DADOS / arquivo
    if p.exists():
        k = p.read_text(encoding="utf-8").strip()
        if k and not k.startswith("cole"):
            return k
    return ""


PROVEDORES = {
    "groq": ("https://api.groq.com/openai/v1", CHAVE),
    "gemini": ("https://generativelanguage.googleapis.com/v1beta/openai", _ler_chave("chave_gemini.txt")),
}
ESFRIANDO = {}          # modelo -> horário em que pode ser usado de novo
SEM_RACIOCINIO = set()  # modelos que não aceitam reasoning_effort
ULTIMO_MODELO = [None]


def _espera_do_erro(msg):
    m = re.search(r"try again in (?:(\d+)h)?(?:(\d+)m)?(?:([\d.]+)s)?", msg)
    if m and any(m.groups()):
        return int(m.group(1) or 0) * 3600 + int(m.group(2) or 0) * 60 + float(m.group(3) or 0)
    m = re.search(r'"retryDelay":\s*"(\d+)s"', msg)
    return float(m.group(1)) if m else 20.0


_INGLES = re.compile(r"\b(the|assistant|user|should|need|needs|just|probably|respond|maybe|let's|we|will|it|is|and|to)\b", re.I)


# 3+ pedaços seguidos sem letra nem número ("… ... { ) )"): o modelo degenerou daqui pra frente
_LIXO = re.compile(r"(?:\s*(?:\.{2,}|…|[{}()\[\]<>\"'|\\/~^`*_=+-]+)){3,}")


def _cortar_lixo(texto):
    """Corta a resposta onde ela vira lixo (reticências e símbolos em sequência) e tira espaços estranhos."""
    texto = re.sub(r"[  -​  　﻿]", " ", texto)
    m = _LIXO.search(texto)
    if m:
        texto = texto[:m.start()].rstrip(" ,;:-")
        if texto and texto[-1] not in ".!?":
            texto += "."
    texto = re.sub(r"(?:\s*(?:\.{3,}|…)){2,}", "…", texto)      # "… … ..." que sobrou vira um só
    texto = re.sub(r"[ \t]+", " ", texto)
    texto = re.sub(r"\n\s*\n+", "\n", texto).strip()
    return texto if re.search(r"[A-Za-zÀ-ÿ0-9]", texto) else ""


def _limpar_resposta(texto, modelo=""):
    """Tira 'pensamentos' em inglês que alguns modelos deixam vazar na resposta."""
    original = texto.strip()
    texto = re.sub(r"<think>.*?</think>", "", texto, flags=re.S)
    texto = _cortar_lixo(texto)
    frases = [f.strip() for f in re.split(r"(?<=[.!?])\s*(?=[A-ZÀ-Ú])|\n+", texto) if f.strip()]
    boas = []
    for f in frases:
        palavras = f.split()
        if palavras and len(_INGLES.findall(f)) / len(palavras) > 0.2:
            continue
        boas.append(f)
    # tira pedaços cortados que se repetem depois ("Abrindo o Etern" ... "Abrindo o Eternum, senhor.")
    boas = [f for i, f in enumerate(boas)
            if not any(g.startswith(f.rstrip(".!?, ")) and g != f for g in boas[i + 1:])]
    limpo = " ".join(boas).strip()
    if limpo != original:
        log(f"resposta limpa ({modelo}): {original!r} -> {limpo!r}")
    return limpo


MODELO_LEVE = ("groq", "openai/gpt-oss-20b")


def chat(_leve=False, _limpar=True, **dados):
    """Tenta os modelos em ordem. Se um bater o limite, passa para o próximo na hora.
    _leve=True: pergunta simples, começa pelo modelo menor (sobra mais cota do grande para o resto)."""
    ordem = list(config.MODELOS)
    if _leve and MODELO_LEVE in ordem:
        ordem.remove(MODELO_LEVE)
        ordem.insert(0, MODELO_LEVE)
    for _ in range(2):
        agora = time.time()
        for provedor, modelo in ordem:
            base, chave = PROVEDORES.get(provedor, (None, ""))
            if not chave or ESFRIANDO.get(modelo, 0) > agora:
                continue
            corpo = {**dados, "model": modelo}
            prazo = 45 if (dados.get("max_tokens") or 0) > 1000 else 20     # código pode demorar mais
            if modelo not in SEM_RACIOCINIO:
                corpo["reasoning_effort"] = "low"
            try:
                r = _requisicao("/chat/completions", _json_compacto(corpo), "application/json", base, chave,
                                timeout=prazo)
            except RateLimitError as e:
                espera = max(_espera_do_erro(str(e)), 5)
                ESFRIANDO[modelo] = time.time() + espera
                txt = str(e)
                tipo = ("por DIA" if "per day" in txt or "TPD" in txt or "RPD" in txt else
                        "por MINUTO" if "per minute" in txt or "TPM" in txt or "RPM" in txt else "")
                log(f"limite {tipo} no {modelo}: libera em {espera:.0f}s")
                print(f"   ⏳ {modelo} no limite, trocando de modelo...")
                continue
            except APIError as e:
                txt = str(e).lower()
                if "reasoning" in txt and modelo not in SEM_RACIOCINIO:
                    SEM_RACIOCINIO.add(modelo)
                    try:
                        corpo.pop("reasoning_effort", None)
                        r = _requisicao("/chat/completions", _json_compacto(corpo), "application/json", base, chave,
                                        timeout=prazo)
                    except RateLimitError as e2:
                        ESFRIANDO[modelo] = time.time() + max(_espera_do_erro(str(e2)), 5)
                        continue
                    except APIError:
                        ESFRIANDO[modelo] = time.time() + 3600
                        continue
                else:
                    print(f"   ⚠ {modelo} falhou ({str(e)[:120]}), tentando outro...")
                    log(f"{modelo} falhou: {str(e)[:160]}")
                    ESFRIANDO[modelo] = time.time() + (3600 if "404" in txt or "not found" in txt else
                                                       90 if "demorou" in txt else 30)
                    continue
            log(f"modelo: {modelo}")
            if ULTIMO_MODELO[0] != modelo:
                print(f"   🧠 usando {provedor}: {modelo}")
                ULTIMO_MODELO[0] = modelo
            msg = r["choices"][0]["message"]
            if msg.get("content") and _limpar:     # a limpeza é para a voz
                msg["content"] = _limpar_resposta(msg["content"], modelo)
            return r
        # todos no limite: espera o que libera primeiro, se for rápido
        livres = [t for m, t in ESFRIANDO.items()]
        espera = (min(livres) - time.time()) if livres else 0
        if espera > 20:
            log(f"todos os modelos no limite (~{int(espera)}s)")
            raise RateLimitError(f"todos os modelos no limite (~{int(espera)}s)")
        print(f"   ⏳ todos os modelos no limite, esperando {max(espera, 1):.0f}s...")
        time.sleep(max(espera, 1))
    raise RateLimitError("todos os modelos no limite")


# ============================================================
#  MEMÓRIA
# ============================================================
def carregar_json(arq, padrao):
    if not arq.exists():
        return padrao
    try:
        return json.loads(arq.read_text(encoding="utf-8"))
    except Exception:
        # arquivo estragado: guarda uma cópia antes de seguir, para nunca perder a memória sem querer
        try:
            arq.replace(arq.with_name(f"{arq.stem}.corrompido_{int(time.time())}{arq.suffix}"))
        except Exception:
            pass
        return padrao


def salvar_json(arq, dados):
    """Grava num arquivo temporário e troca no final: se o PC desligar no meio, o original fica inteiro."""
    tmp = arq.with_name(arq.name + ".tmp")
    tmp.write_text(json.dumps(dados, ensure_ascii=False, indent=2), encoding="utf-8")
    os.replace(tmp, arq)


memoria = carregar_json(ARQ_MEMORIA, [])          # lista de fatos sobre você
historico = carregar_json(ARQ_HISTORICO, [])      # últimas mensagens da conversa


# regras que só vão para a IA quando o pedido é daquele assunto (prompt menor = gasta menos tokens)
REGRAS_GRUPO = {
    "janelas": "Programa já aberto -> focar janela. Só feche janelas se ele pedir claro.",
    "sistema": "Configurações do PC: use a ferramenta que FAZ a mudança; abrir_configuracao só para o que não tem "
               "ferramenta. NÃO mexa em firewall, antivírus, contas, drivers, registro ou segurança (ofereça abrir a "
               "página). Desligar/reiniciar/suspender: desligar_pc.",
    "ajustes": "Foco, brilho, bluetooth, extensões, ocultos, modo de jogo, mouse, tempo de tela, bloquear: "
               "ajustar_windows e FAÇA.",
    "codigo": "Código: escreva arquivos completos; teste com executar_codigo e, se der erro, corrija e rode de novo "
              "(no máximo 2 vezes). Programa com input/Scanner: janela=true. Rode o arquivo que acabou de criar. "
              "Na voz só resuma, NUNCA leia código.",
    "arquivos": "Arquivos: na busca passe só o nome (pode ser aproximado) e use o caminho exatamente como veio. Ache "
                "com procurar_arquivo antes de mover/copiar/renomear/apagar. Leia antes de editar. Apagar = Lixeira "
                "com confirmação. Exe: confirme antes de abrir.",
    "lembretes": "Lembretes/timers: criar_lembrete (em_minutos ou horario).",
    "transferencia": "Texto copiado: ler_area_de_transferencia; se pedirem traduzir/resumir/corrigir, faça e copie com "
                     "copiar_texto, dizendo só que copiou.",
    "noticias": "Notícias: resuma 3 manchetes em uma frase cada.",
    "log": "Existe o arquivo orion_log.txt na pasta do programa com tudo que você ouviu e fez.",
}
COM_PASTAS = {"arquivos", "pastas", "codigo", "organizar", "resumir", "scripts"}


def prompt_sistema(grupos=None):
    grupos = set(grupos or ())
    _d = datetime.datetime.now()
    agora = f"{EXTRAS.NOMES_DIAS[_d.weekday()]} {_d:%d/%m/%Y %H:%M} (24h)"
    fatos = "; ".join(memoria) or "(nada)"
    partes = [
        f'Você é {config.NOME_ASSISTENTE}, assistente de voz (estilo Jarvis) no PC Windows do usuário; chame-o de '
        f'"{config.SEU_NOME or "senhor"}". Seu app é o {CAMINHOS.NOME} {CAMINHOS.VERSAO} (antes se chamava Orion), código aberto no GitHub '
        f'(para o link use repositorio_do_orion).',
        f"Fale pt-BR, curto (1-2 frases), sem markdown/emojis: vira voz. {EXTRAS.texto_personalidade()} Agora: {agora}.",
        f"Memória do usuário: {fatos}",
        "Regras: fato pessoal duradouro ou \"lembra que\" -> salvar_memoria. Faça TODAS as ações pedidas na frase. "
        "NUNCA diga que fez algo se a ferramenta respondeu que não conseguiu: fale o que deu errado. "
        "Perguntas: responda você mesmo; se for atual ou incerto, buscar_na_internet. Ferramenta que pede confirmação: "
        "fale a pergunta que ela devolver e espere o sim na próxima fala; \"NÃO FEITO\" -> pergunte antes de repetir. "
        "Não fale caminhos inteiros. A fala vem de transcrição automática e pode ter palavra trocada (\"abri o estim\" = "
        "abre o Steam): entenda a intenção e faça; nome de programa vai para a ferramenta como você ouviu.",
        "Se a fala claramente NÃO for com você (conversa com outra pessoa), responda só: IGNORAR" if PODE_IGNORAR
        else "A fala é com você (acabou de te chamar): nunca responda IGNORAR.",
    ]
    partes += [REGRAS_GRUPO[g] for g in sorted(grupos) if g in REGRAS_GRUPO]
    partes += [REGRAS_GRUPO_EXTRA[g] for g in sorted(grupos) if g in REGRAS_GRUPO_EXTRA]
    if grupos & COM_PASTAS:
        partes.append(f"Pastas liberadas: {', '.join(_raizes())}. Para LIBERAR outra pasta: adicionar_pasta (com confirmação). Para CRIAR uma pasta: criar_pasta.")
    partes.append(EXTRAS.regras_para(grupos))
    return "\n".join(partes)


# ============================================================
#  AÇÕES NO PC (ferramentas que a IA pode chamar)
# ============================================================
def salvar_memoria(fato):
    fato = fato.strip()
    if fato and fato not in memoria:
        memoria.append(fato)
        salvar_json(ARQ_MEMORIA, memoria)
    return "Anotado."


def esquecer_memoria(trecho):
    t = trecho.lower()
    removidos = [f for f in memoria if t in f.lower()]
    for f in removidos:
        memoria.remove(f)
    salvar_json(ARQ_MEMORIA, memoria)
    return "Esquecido." if removidos else "Não achei nada com esse trecho na memória."


def abrir_programa(nome):
    """Abre um programa instalado, mesmo com o nome meio errado. Se não tiver certeza, pergunta antes."""
    nota, app = APPS.achar(nome)
    if nota >= APPS.CERTEZA:
        return APPS.abrir(app)

    de_plugin = next((p["nome"] for p, _ in PLUGINS.apps()
                      if len(nome.split()) > 1 and APPS.nota(" ".join(_normalizar(nome).split()),
                                                             " ".join(_normalizar(p["nome"]).split())) >= APPS.CERTEZA), None)
    if de_plugin:                                     # programa que veio de um plugin (ex.: Orion Viewer)
        return abrir_programa_de_plugin(de_plugin)
    if nota >= APPS.PARECIDO:
        def confirmar_parecido():
            APPS.aprender(nome, app)                  # da próxima vez já abre direto
            return APPS.abrir(app)
        return _confirmar(f"app:{app[0]}", f"Quer que eu abra o {app[1]}?", False, confirmar_parecido,
                          "Ok, não abri nada.")
    solto = _programa_solto(nome)
    if solto:
        return abrir_arquivo(str(solto))              # executável fora do Menu Iniciar: sempre pede confirmação
    return f"Não achei nenhum programa parecido com '{nome}' neste PC."


def _programa_solto(nome):
    """Um .exe ou atalho nas pastas liberadas (jogos e programas que não se instalam)."""
    alvo = _alvo_da_busca(nome)
    if len(alvo) < 3:
        return None
    achados = [(n, c) for n, c in _varrer(list(_raizes().values()), alvo, 0.72, 8, 8)
               if Path(c).suffix.lower() in (".exe", ".lnk")]
    return Path(achados[0][1]) if achados else None


def abrir_ou_focar(nome):
    """Se o programa já está aberto, traz para a frente; senão abre."""
    nota, app = APPS.achar(nome)
    if app and nota >= APPS.CERTEZA:
        try:
            j = _achar_janela(app[0], parecido=0)
            # uma aba do navegador com o nome do programa no título não é o programa aberto
            so_aba = j and j[2] in ("msedge", "chrome", "firefox", "opera", "brave") and j[2].removeprefix("ms") not in app[0]
            if j and not so_aba and controlar_janela("focar", app[0]) == "Pronto.":
                return f"{app[1][:1].upper() + app[1][1:]} já estava aberto, trouxe para frente."
        except Exception:
            pass
    return abrir_programa(nome)


def abrir_site(url):
    if not url.startswith(("http://", "https://")):
        url = "https://" + url
    webbrowser.open(url)
    return "Abrindo o site."


MODELOS_BUSCA = ["openai/gpt-oss-20b", "openai/gpt-oss-120b"]   # têm busca na web embutida no Groq


def buscar_na_internet(pergunta):
    """Pesquisa na internet (pelo próprio Groq, sem abrir navegador) e devolve a resposta pronta para falar."""
    base, chave = PROVEDORES.get("groq", (None, ""))
    if not chave:
        return "Não consigo pesquisar sem a chave do Groq."
    agora = datetime.datetime.now().strftime("%d/%m/%Y %H:%M")
    msgs = [{"role": "system", "content": (
        f"Hoje é {agora}. Pesquise na web e responda em português do Brasil, em no máximo 3 frases curtas, "
        "sem markdown, sem links e sem citar fontes entre colchetes (a resposta será falada em voz alta). "
        f"Usuário em {config.CIDADE or 'Brasil'}.")},
        {"role": "user", "content": pergunta}]
    for modelo in MODELOS_BUSCA:
        if ESFRIANDO.get(modelo, 0) > time.time():
            continue
        try:
            r = _requisicao("/chat/completions", json.dumps({
                "model": modelo, "messages": msgs, "tools": [{"type": "browser_search"}], "tool_choice": "auto",
                "reasoning_effort": "low", "max_tokens": 1500, "temperature": 0.3}).encode("utf-8"),
                "application/json", base, chave)
            texto = _limpar_resposta(r["choices"][0]["message"].get("content") or "", modelo)
            texto = re.sub(r"【[^】]*】|\[\d+\]|https?://\S+", "", texto).strip()
            if texto:
                log(f"busca na internet ({modelo}): {pergunta[:80]}")
                return texto
        except RateLimitError as e:
            ESFRIANDO[modelo] = time.time() + max(_espera_do_erro(str(e)), 5)
        except Exception as e:
            log(f"busca na internet falhou ({modelo}): {str(e)[:500]}")
    return "Não consegui pesquisar agora. Se quiser, abro a pesquisa no navegador."


def repositorio_do_orion(abrir=False):
    """Link do código do próprio Orion: copia para a área de transferência (e abre, se pedir)."""
    url = CAMINHOS.REPOSITORIO
    try:
        subprocess.run(["powershell", "-NoProfile", "-Command", "Set-Clipboard -Value $env:ORION_URL"], timeout=15,
                       env={**os.environ, "ORION_URL": url}, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        copiado = True
    except Exception:
        copiado = False
    if abrir:
        webbrowser.open(url)
        return "Abri o meu repositório no GitHub."
    return ("Meu código fica no GitHub: Kaneki0710 barra Mintaka AI Assistant."
            + (" Copiei o link, é só colar." if copiado else ""))


def pesquisar_web(consulta, onde="google"):
    q = urllib.parse.quote_plus(consulta)
    urls = {
        "google": f"https://www.google.com/search?q={q}",
        "youtube": f"https://www.youtube.com/results?search_query={q}",
    }
    webbrowser.open(urls.get(onde, urls["google"]))
    return f"Pesquisando '{consulta}' no {onde}."


def _volume_do_windows(nivel=None, mudo=None):
    """Põe o volume num nível exato (0-100) e/ou liga/desliga o mudo, direto no Windows (sem apertar teclas).
    Devolve o volume atual."""
    import ctypes
    from ctypes import wintypes

    def guid(t):
        return (ctypes.c_ubyte * 16).from_buffer_copy(uuid.UUID(t).bytes_le)

    def chamar(obj, indice, *args):
        """Chama um método da interface COM pela posição dele na tabela."""
        tabela = ctypes.cast(obj, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
        tipos = [ctypes.c_void_p if not isinstance(a, (ctypes.c_float, ctypes.c_int, wintypes.DWORD)) else type(a) for a in args]
        r = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, *tipos)(tabela[indice])(obj, *args)
        if r < 0:
            raise OSError(f"volume: erro {r & 0xFFFFFFFF:08X}")

    ole = ctypes.OleDLL("ole32")
    iniciou = ctypes.windll.ole32.CoInitializeEx(None, 0) in (0, 1)
    abertos = []
    try:
        enum, aparelho, vol = ctypes.c_void_p(), ctypes.c_void_p(), ctypes.c_void_p()
        ole.CoCreateInstance(guid("BCDE0395-E52F-467C-8E3D-C4579291692E"), None, 23,
                             guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), ctypes.byref(enum))
        abertos.append(enum)
        chamar(enum, 4, ctypes.c_int(0), ctypes.c_int(1), ctypes.addressof(aparelho))       # saída de som padrão
        abertos.append(aparelho)
        iid = guid("5CDF2C82-841E-4546-9722-0CF74078229A")
        chamar(aparelho, 3, ctypes.addressof(iid), wintypes.DWORD(23), None, ctypes.addressof(vol))
        abertos.append(vol)
        if nivel is not None:
            chamar(vol, 7, ctypes.c_float(max(0, min(100, nivel)) / 100), None)
        if mudo is not None:
            chamar(vol, 14, ctypes.c_int(1 if mudo else 0), None)
        agora = ctypes.c_float()
        chamar(vol, 9, ctypes.addressof(agora))
        return round(agora.value * 100)
    finally:
        for obj in reversed(abertos):
            chamar(obj, 2)                                                                  # Release
        if iniciou:
            ctypes.windll.ole32.CoUninitialize()


def controlar_volume(acao, passos=5, nivel=None):
    if acao == "definir" or (nivel is not None and acao != "mudo"):
        nivel = max(0, min(100, int(float(nivel if nivel is not None else 50))))
        _volume_do_windows(nivel, mudo=False if nivel else None)
        return f"Volume em {nivel}%."
    if acao == "desmutar":
        _volume_do_windows(mudo=False)
        return "Som ligado."
    import pyautogui
    teclas = {"aumentar": "volumeup", "diminuir": "volumedown", "mudo": "volumemute"}
    tecla = teclas.get(acao)
    if not tecla:
        return "Ação inválida."
    pyautogui.press(tecla, presses=1 if acao == "mudo" else max(1, min(int(passos), 50)))
    return {"aumentar": "Volume aumentado.", "diminuir": "Volume diminuído.", "mudo": "Feito."}[acao]


def rodar_script(nome):
    caminho = config.SCRIPTS.get(nome.lower().strip())
    if not caminho:
        for k, v in config.SCRIPTS.items():
            if nome.lower() in k:
                caminho = v
                break
    if not caminho or not os.path.exists(caminho):
        # não é um script cadastrado: se for um arquivo de código das pastas liberadas, roda ele
        try:
            p = _existente(nome)
            if p.is_file() and p.suffix.lower() in (".py", ".java", ".js"):
                return executar_codigo(str(p), janela=True)
        except Exception:
            pass
        return f"Script '{nome}' não encontrado. Disponíveis: {', '.join(config.SCRIPTS) or 'nenhum'}"
    subprocess.Popen([sys.executable, caminho], cwd=os.path.dirname(caminho),
                     creationflags=getattr(subprocess, "CREATE_NEW_CONSOLE", 0))
    return f"Script '{nome}' iniciado."


# ---------- Janelas (Windows, via ctypes) ----------
APELIDOS_JANELA = {
    "vs code": "code", "vscode": "code", "visual studio code": "code",
    "explorador": "explorer", "explorador de arquivos": "explorer", "pastas": "explorer",
    "navegador": "msedge", "edge": "msedge", "microsoft edge": "msedge", "google": "chrome", "spotify": "spotify",
}


def _win():
    import ctypes
    from ctypes import wintypes
    u = ctypes.WinDLL("user32", use_last_error=True)
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    u.GetForegroundWindow.restype = wintypes.HWND
    k.GetConsoleWindow.restype = wintypes.HWND
    return ctypes, wintypes, u, k


def _exe_da_janela(hwnd):
    ctypes, wintypes, u, k = _win()
    pid = wintypes.DWORD()
    u.GetWindowThreadProcessId(wintypes.HWND(hwnd), ctypes.byref(pid))
    h = k.OpenProcess(0x1000, False, pid.value)
    if not h:
        return ""
    try:
        buf = ctypes.create_unicode_buffer(512)
        n = wintypes.DWORD(512)
        if k.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(n)):
            return Path(buf.value).stem.lower()
        return ""
    finally:
        k.CloseHandle(h)


def _janelas():
    """Lista (hwnd, titulo, exe) das janelas visíveis, da mais recente para a mais antiga."""
    ctypes, wintypes, u, k = _win()
    console = k.GetConsoleWindow() or 0
    res = []
    PROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    def cb(hwnd, _):
        if hwnd and hwnd != console and u.IsWindowVisible(hwnd):
            n = u.GetWindowTextLengthW(hwnd)
            if n > 0:
                buf = ctypes.create_unicode_buffer(n + 1)
                u.GetWindowTextW(hwnd, buf, n + 1)
                titulo = buf.value
                oculta = ctypes.c_int(0)
                try:
                    ctypes.windll.dwmapi.DwmGetWindowAttribute(
                        wintypes.HWND(hwnd), 14, ctypes.byref(oculta), ctypes.sizeof(oculta))
                except Exception:
                    pass
                if titulo and titulo not in ("Program Manager", "ORION_OVERLAY") and not oculta.value:
                    res.append((hwnd, titulo, _exe_da_janela(hwnd)))
        return True

    u.EnumWindows(PROC(cb), 0)
    return res


def _achar_janela(nome, parecido=0.72):
    lista = _janelas()
    if not lista:
        return None
    alvo = (nome or "").lower().strip()
    if alvo in ("", "atual", "esta", "essa", "ativa", "janela atual"):
        _, _, u, k = _win()
        fg = u.GetForegroundWindow()
        for j in lista:
            if j[0] == fg:
                return j
        return lista[0]
    alvo = re.sub(r"^(o|a|os|as|do|da|no|na|janela( do| da)?|programa)\s+", "", _normalizar(alvo)).strip()
    alvo = APELIDOS_JANELA.get(alvo, alvo)
    for j in lista:  # primeiro pelo nome do programa
        if alvo == j[2] or alvo in j[2]:
            return j
    for j in lista:  # depois pelo título
        if alvo in _normalizar(j[1]):
            return j
    c = _compacto(alvo)          # "vscode", "visual studio code", "whats app"...
    if len(c) >= 3:
        for j in lista:
            if c in _compacto(j[2]) or c in _compacto(j[1]):
                return j
    if not parecido:
        return None
    # todas as palavras aparecem no título, mesmo escritas um pouco diferente ("AMD Adrenaline" = "AMD Software: Adrenalin")
    partes = [p for p in alvo.split() if len(p) >= 3]
    if len(partes) >= 2:
        for j in lista:
            titulo = _normalizar(j[1]).split() + [j[2]]
            if all(any(p == w or (len(p) >= 5 and SequenceMatcher(None, p, w).ratio() >= 0.85) for w in titulo) for p in partes):
                return j
    # nome parecido (o Whisper escreve "eterno" para Eternum, "discórdia" para Discord...)
    if len(c) >= 4:
        import difflib
        melhor, nota = None, 0.0
        for j in lista:
            for nome in [j[2], *_normalizar(j[1]).split()]:
                n = _compacto(nome)
                if len(n) < 3:
                    continue
                r = difflib.SequenceMatcher(None, c, n).ratio()
                if n[:4] == c[:4]:
                    r += 0.1                      # começa igual: bem provável que seja ele
                if r > nota:
                    melhor, nota = j, r
        if nota >= parecido:
            log(f"janela parecida: '{nome_original_log(alvo)}' -> {melhor[2]} ({nota:.2f})")
            return melhor
    return None


def nome_original_log(t):
    return str(t)[:40]


def listar_janelas():
    lista = _janelas()
    if not lista:
        return "Nenhuma janela aberta."
    return "Janelas abertas: " + "; ".join(f"{t} ({e})" for _, t, e in lista[:20])


def controlar_janela(acao, janela="atual"):
    try:
        ctypes, wintypes, u, k = _win()
    except Exception:
        return "Controle de janelas só funciona no Windows."
    # fechar a janela errada é pior: exige nome mais parecido
    j = _achar_janela(janela, 0.82 if acao == "fechar" else 0.72)
    if not j:
        return f"Não achei janela com '{janela}'. {listar_janelas()}"
    hwnd, titulo, _ = j
    h = wintypes.HWND(hwnd)
    if acao == "focar":
        if u.IsIconic(h):
            u.ShowWindow(h, 9)
        u.keybd_event(0x12, 0, 0, 0)        # truque do ALT: o Windows deixa trocar o foco
        u.SetForegroundWindow(h)
        u.keybd_event(0x12, 0, 2, 0)
    elif acao == "minimizar":
        u.ShowWindow(h, 6)
    elif acao == "maximizar":
        u.ShowWindow(h, 3)
        u.SetForegroundWindow(h)
    elif acao == "restaurar":
        u.ShowWindow(h, 9)
    elif acao == "fechar":
        u.PostMessageW(h, 0x0010, 0, 0)     # WM_CLOSE (como clicar no X)
    else:
        return "Ação inválida."
    frases = {"focar": "Pronto.", "minimizar": "Minimizado.", "maximizar": "Maximizado.",
              "restaurar": "Restaurado.", "fechar": "Fechado."}
    print(f"   🪟 {acao}: {titulo}")
    return frases[acao]


# ---------- Monitores (igual Win + Shift + setas) ----------
def _monitores():
    """Lista (handle, área útil, é_principal, área total) dos monitores, da esquerda para a direita."""
    ctypes, wintypes, u, k = _win()

    class MONITORINFO(ctypes.Structure):
        _fields_ = [("cbSize", wintypes.DWORD), ("rcMonitor", wintypes.RECT),
                    ("rcWork", wintypes.RECT), ("dwFlags", wintypes.DWORD)]

    lista = []
    PROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HMONITOR, wintypes.HDC,
                              ctypes.POINTER(wintypes.RECT), wintypes.LPARAM)

    def cb(hm, hdc, rc, lp):
        mi = MONITORINFO()
        mi.cbSize = ctypes.sizeof(mi)
        u.GetMonitorInfoW(hm, ctypes.byref(mi))
        w, m = mi.rcWork, mi.rcMonitor
        lista.append((int(hm or 0), (w.left, w.top, w.right, w.bottom), bool(mi.dwFlags & 1),
                      (m.left, m.top, m.right, m.bottom)))
        return True

    u.EnumDisplayMonitors(None, None, PROC(cb), 0)
    lista.sort(key=lambda m: (m[1][0], m[1][1]))
    return lista


def mover_janela_monitor(janela="atual", destino="proximo"):
    try:
        _win()
    except Exception:
        return "Isso só funciona no Windows."
    j = _achar_janela(janela)
    if not j:
        return f"Não achei janela com '{janela}'. {listar_janelas()}"
    return _mover_hwnd(j[0], j[1], destino)


def _monitor_da_janela(h, mons):
    ctypes, wintypes, u, k = _win()
    u.MonitorFromWindow.restype = wintypes.HMONITOR
    u.MonitorFromWindow.argtypes = [wintypes.HWND, wintypes.DWORD]
    hm = int(u.MonitorFromWindow(h, 2) or 0)
    return next((i for i, m in enumerate(mons) if m[0] == hm), 0)


def _escolher_monitor(destino, atual, mons):
    d = _normalizar(str(destino)).strip()
    numeros = {"um": 1, "primeiro": 1, "dois": 2, "segundo": 2, "tres": 3, "terceiro": 3}
    numero = re.search(r"\d+", d)
    principal = next((i for i, m in enumerate(mons) if m[2]), 0)
    if numero:
        return max(0, min(len(mons) - 1, int(numero.group()) - 1))
    if any(p in d for p in ("principal", "primario", "main")):
        return principal
    if "outro" in d:
        return (atual + 1) % len(mons) if len(mons) > 2 else 1 - atual
    if any(p in d for p in ("secundario", "segundo")):
        if not mons[atual][2] and len(mons) == 2:
            return atual                                   # já está no secundário
        return next((i for i, m in enumerate(mons) if not m[2] and i != atual), (atual + 1) % len(mons))
    if "esquerd" in d:
        return (atual - 1) % len(mons)
    for nome, n in numeros.items():
        if re.search(rf"\b{nome}\b", d) and n <= len(mons):
            return n - 1
    return (atual + 1) % len(mons)                     # direita / próximo


def _mover_hwnd(hwnd, titulo, destino="proximo"):
    """Move uma janela específica para outro monitor e confere se ela chegou mesmo.

    1º jeito: muda a posição salva da janela (o que o Windows usa para maximizar/restaurar).
    2º jeito: restaura e move com SetWindowPos.
    3º jeito: o atalho do próprio Windows (Win+Shift+setas) com a janela em foco.
    """
    ctypes, wintypes, u, k = _win()
    h = wintypes.HWND(hwnd)
    antigo = None
    try:                                     # pixels reais de cada monitor (zoom diferente em cada um)
        u.SetThreadDpiAwarenessContext.restype = ctypes.c_void_p
        u.SetThreadDpiAwarenessContext.argtypes = [ctypes.c_void_p]
        antigo = u.SetThreadDpiAwarenessContext(ctypes.c_void_p(-4))
    except Exception:
        pass
    try:
        mons = _monitores()
        if len(mons) < 2:
            return "Só tem um monitor ligado."
        atual = _monitor_da_janela(h, mons)
        alvo = _escolher_monitor(destino, atual, mons)
        if alvo == atual:
            return "A janela já está nesse monitor."
        nome = "principal" if mons[alvo][2] else ("secundário" if len(mons) == 2 else f"{alvo + 1}")

        class WINDOWPLACEMENT(ctypes.Structure):
            _fields_ = [("length", wintypes.UINT), ("flags", wintypes.UINT), ("showCmd", wintypes.UINT),
                        ("ptMinPosition", wintypes.POINT), ("ptMaxPosition", wintypes.POINT),
                        ("rcNormalPosition", wintypes.RECT)]

        wp = WINDOWPLACEMENT()
        wp.length = ctypes.sizeof(wp)
        u.GetWindowPlacement(h, ctypes.byref(wp))
        maximizada = wp.showCmd == 3 or bool(u.IsZoomed(h))

        # posição salva vem em "coordenadas da área de trabalho" (relativas à área útil do principal)
        princ = next(m for m in mons if m[2])
        dx, dy = princ[1][0] - princ[3][0], princ[1][1] - princ[3][1]
        r = wp.rcNormalPosition
        sl, st, sr, sb = r.left + dx, r.top + dy, r.right + dx, r.bottom + dy
        ox, oy, ox2, oy2 = mons[atual][1]
        nx, ny, nx2, ny2 = mons[alvo][1]
        larg, alt = max(200, sr - sl), max(150, sb - st)
        larg2, alt2 = min(larg, nx2 - nx), min(alt, ny2 - ny)
        fx = (sl - ox) / ((ox2 - ox) - larg) if (ox2 - ox) > larg else 0.5
        fy = (st - oy) / ((oy2 - oy) - alt) if (oy2 - oy) > alt else 0.5
        x = nx + int(max(0, min(1, fx)) * max(0, (nx2 - nx) - larg2))
        y = ny + int(max(0, min(1, fy)) * max(0, (ny2 - ny) - alt2))

        def chegou():
            time.sleep(0.15)
            return _monitor_da_janela(h, mons) == alvo

        # 1) posição salva + mostrar de novo (maximizada continua maximizada, agora no outro monitor)
        wp.rcNormalPosition = wintypes.RECT(x - dx, y - dy, x - dx + larg2, y - dy + alt2)
        wp.flags = 0
        wp.showCmd = 3 if maximizada else 4               # 4 = normal sem roubar o foco
        if maximizada:
            u.ShowWindow(h, 4)                            # sai do maximizado antes, senão alguns apps ignoram
        u.SetWindowPlacement(h, ctypes.byref(wp))
        ok = chegou()

        # 2) restaura e move na marra
        if not ok:
            u.ShowWindow(h, 9)
            u.SetWindowPos(h, None, x, y, larg2, alt2, 0x0004 | 0x0010)
            if maximizada:
                u.ShowWindow(h, 3)
            ok = chegou()

        # 3) atalho do Windows: Win+Shift+seta com a janela em foco
        if not ok:
            try:
                u.keybd_event(0x12, 0, 0, 0)              # Alt solto libera o SetForegroundWindow
                u.keybd_event(0x12, 0, 2, 0)
                u.SetForegroundWindow(h)
                time.sleep(0.2)
                seta = 0x25 if mons[alvo][1][0] < mons[atual][1][0] else 0x27
                for _ in range(len(mons) - 1):
                    for tecla in (0x5B, 0x10, seta):
                        u.keybd_event(tecla, 0, 1 if tecla == seta else 0, 0)
                    for tecla in (seta, 0x10, 0x5B):
                        u.keybd_event(tecla, 0, (1 if tecla == seta else 0) | 2, 0)
                    if chegou():
                        break
                ok = chegou()
            except Exception as e:
                log(f"mover monitor (atalho) falhou: {e!r}")

        if not ok:
            log(f"não consegui mover '{titulo}' para o monitor {nome}")
            return (f"Não consegui mover a janela '{titulo[:40]}'. Se esse programa estiver aberto como administrador, "
                    "o Windows não deixa o Mintaka mexer nele.")
        print(f"   🖥️ {titulo} -> monitor {nome}")
        return f"Pronto, mandei para o monitor {nome}."
    finally:
        if antigo:
            try:
                u.SetThreadDpiAwarenessContext(ctypes.c_void_p(antigo))
            except Exception:
                pass


# ---------- Desligar / reiniciar / suspender o PC ----------
def desligar_pc(acao="desligar", confirmado=False):
    """Sempre pede confirmação na fala seguinte e dá 30 s para cancelar."""
    import subprocess as sp
    sem_janela = getattr(sp, "CREATE_NO_WINDOW", 0)
    acao = (acao or "desligar").lower()
    if acao == "cancelar":
        PENDENTE_PC.clear()
        r = sp.run(["shutdown", "/a"], capture_output=True, creationflags=sem_janela, timeout=15)
        return "Cancelado, o PC não vai mais desligar." if r.returncode == 0 else "Não tinha nenhum desligamento marcado."
    verbos = {"desligar": "desligar", "reiniciar": "reiniciar", "suspender": "suspender"}
    if acao not in verbos:
        return "Ação inválida."
    pronto = (confirmado and PENDENTE_PC.get("acao") == acao and PENDENTE_PC.get("turno", TURNO) < TURNO)
    if not pronto:
        PENDENTE_PC.clear()
        PENDENTE_PC.update(acao=acao, turno=TURNO, quando=time.time())
        return (f"AINDA NÃO FEITO. Pergunte ao usuário exatamente: 'Tem certeza que quer {verbos[acao]} o PC? "
                f"Salve o que estiver aberto.' e espere ele responder.")
    PENDENTE_PC.clear()
    log(f"PC: {acao} confirmado pelo usuário")
    if acao == "desligar":
        sp.run(["shutdown", "/s", "/t", "30", "/c", "Mintaka: desligando em 30 segundos."], creationflags=sem_janela,
               timeout=15)
        return "Desligando em 30 segundos. Se mudar de ideia, diga: cancela o desligamento."
    if acao == "reiniciar":
        sp.run(["shutdown", "/r", "/t", "30", "/c", "Mintaka: reiniciando em 30 segundos."], creationflags=sem_janela,
               timeout=15)
        return "Reiniciando em 30 segundos. Se mudar de ideia, diga: cancela o desligamento."
    # suspender: espera 5 s para dar tempo de ele terminar de falar
    sp.Popen(["powershell", "-NoProfile", "-Command",
              "Start-Sleep 5; Add-Type -AssemblyName System.Windows.Forms; "
              "[System.Windows.Forms.Application]::SetSuspendState('Suspend', $false, $false)"],
             creationflags=sem_janela)
    return "Suspendendo o PC em 5 segundos."


# ---------- Configurações do PC ----------
# Livres: tema, abrir páginas de configuração, papel de parede.
# Pedem confirmação: resolução/frequência do monitor (volta sozinha em 15 s), plano de energia.
# Bloqueadas: firewall, antivírus, contas, drivers, segurança -> só abre a página para o usuário.

def _confirmar(chave, pergunta, confirmado, executar=None, cancelado="Ok, não mudei nada."):
    """Devolve None se pode fazer; senão a mensagem pedindo para a IA perguntar ao usuário.

    executar: função que faz a ação já confirmada. Com ela, um "sim"/"pode" na fala seguinte
    é resolvido aqui mesmo (sem IA), o que é mais rápido e não falha.
    """
    if confirmado and PENDENTE_CFG.get("chave") == chave and PENDENTE_CFG.get("turno", TURNO) < TURNO:
        PENDENTE_CFG.clear()
        return None
    PENDENTE_CFG.clear()
    PENDENTE_CFG.update(chave=chave, turno=TURNO, executar=executar, quando=time.time(), cancelado=cancelado)
    return f"AINDA NÃO FEITO. Pergunte ao usuário exatamente: '{pergunta}' e espere ele responder."


# respostas curtas de sim / não (para confirmações)
SIM = (r"(sim|pode|pode sim|pode ser|pode mudar|pode fazer|pode ir|pode mandar|pode desligar|pode reiniciar|"
       r"pode apagar|pode excluir|pode deletar|apaga|apaga sim|exclui|manda pra lixeira|pode jogar fora|"
       r"manda|manda ver|confirmo|confirma|confirmado|claro|claro que sim|isso|isso mesmo|ok|okay|beleza|blz|bora|"
       r"vai|vai la|faz|faca|faz isso|quero|com certeza|tenho certeza|certeza|positivo|uhum|aham|sim senhor|"
       r"mantem|mantenha|manter|ficou bom|ficou otimo|ta bom|esta bom|deixa assim|gostei|perfeito|pode deixar)"
       r"( sim| pode| ai| assim| mesmo| por favor| obrigado| valeu)*")
NAO = (r"(nao|nao quero|nao precisa|melhor nao|cancela|cancelar|deixa|deixa pra la|esquece|negativo|para|"
       r"volta|voltar|desfaz|desfazer|nao gostei|ficou ruim|ficou feio)( nao| obrigado| valeu| a| pra| para| anterior|"
       r" resolucao| como estava| isso| deixa| deixa pra la| cancela| esquece| precisa| quero| mexe| apaga| muda)*")


CONFIRMACAO_VALE = 90      # segundos: depois disso um "sim" solto não confirma mais nada


def esperando_resposta():
    """True quando ele fez uma pergunta de sim/não e está esperando a resposta."""
    for pendente in (PENDENTE_PC, PENDENTE_CFG, PENDENTE):
        if pendente and time.time() - pendente.get("quando", 0) > CONFIRMACAO_VALE:
            pendente.clear()
    return bool(PENDENTE_PC or PENDENTE_CFG or REVERTER or PENDENTE)


def _resposta_confirmacao(t):
    """Resolve 'sim'/'não' de confirmações pendentes sem IA. t vem normalizado."""
    sim, nao = re.fullmatch(SIM, t), re.fullmatch(NAO, t)
    if not (sim or nao):
        return None
    if REVERTER:                                       # resolução nova esperando "mantém"
        return manter_resolucao() if sim else _reverter_resolucao(automatico=False)
    if PENDENTE_CFG:
        executar = PENDENTE_CFG.get("executar")
        if nao:
            msg = PENDENTE_CFG.get("cancelado") or "Ok, não mudei nada."
            PENDENTE_CFG.clear()
            return msg
        if executar:
            PENDENTE_CFG.clear()
            log("configuração confirmada pelo usuário (sem IA)")
            return executar()
    if PENDENTE_PC:
        acao = PENDENTE_PC.get("acao")
        if nao:
            PENDENTE_PC.clear()
            return "Ok, não vou desligar nada."
        PENDENTE_PC["turno"] = -1                      # esta fala é a confirmação (já é a fala seguinte)
        return desligar_pc(acao, confirmado=True)
    if PENDENTE:
        if nao:
            PENDENTE.clear()
            return "Ok, não liberei a pasta."
        PENDENTE["turno"] = -1
        return adicionar_pasta(PENDENTE["caminho"], PENDENTE["apelido"], confirmado=True)
    return None


def _devmode():
    import ctypes
    from ctypes import wintypes

    class DEVMODEW(ctypes.Structure):
        _fields_ = [("dmDeviceName", ctypes.c_wchar * 32), ("dmSpecVersion", wintypes.WORD),
                    ("dmDriverVersion", wintypes.WORD), ("dmSize", wintypes.WORD), ("dmDriverExtra", wintypes.WORD),
                    ("dmFields", wintypes.DWORD), ("dmPositionX", wintypes.LONG), ("dmPositionY", wintypes.LONG),
                    ("dmDisplayOrientation", wintypes.DWORD), ("dmDisplayFixedOutput", wintypes.DWORD),
                    ("dmColor", ctypes.c_short), ("dmDuplex", ctypes.c_short), ("dmYResolution", ctypes.c_short),
                    ("dmTTOption", ctypes.c_short), ("dmCollate", ctypes.c_short), ("dmFormName", ctypes.c_wchar * 32),
                    ("dmLogPixels", wintypes.WORD), ("dmBitsPerPel", wintypes.DWORD), ("dmPelsWidth", wintypes.DWORD),
                    ("dmPelsHeight", wintypes.DWORD), ("dmDisplayFlags", wintypes.DWORD),
                    ("dmDisplayFrequency", wintypes.DWORD), ("dmICMMethod", wintypes.DWORD),
                    ("dmICMIntent", wintypes.DWORD), ("dmMediaType", wintypes.DWORD), ("dmDitherType", wintypes.DWORD),
                    ("dmReserved1", wintypes.DWORD), ("dmReserved2", wintypes.DWORD),
                    ("dmPanningWidth", wintypes.DWORD), ("dmPanningHeight", wintypes.DWORD)]

    dm = DEVMODEW()
    dm.dmSize = ctypes.sizeof(DEVMODEW)
    return dm


def _telas():
    """Monitores ligados, da esquerda para a direita: (nome_windows, é_principal, modelo, modo_atual)."""
    import ctypes
    from ctypes import wintypes

    class DISPLAY_DEVICEW(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("DeviceName", ctypes.c_wchar * 32), ("DeviceString", ctypes.c_wchar * 128),
                    ("StateFlags", wintypes.DWORD), ("DeviceID", ctypes.c_wchar * 128), ("DeviceKey", ctypes.c_wchar * 128)]

    u = ctypes.windll.user32
    telas, i = [], 0
    while True:
        dd = DISPLAY_DEVICEW()
        dd.cb = ctypes.sizeof(dd)
        if not u.EnumDisplayDevicesW(None, i, ctypes.byref(dd), 0):
            break
        i += 1
        if not dd.StateFlags & 0x1:            # não está ligado à área de trabalho
            continue
        modelo = DISPLAY_DEVICEW()
        modelo.cb = ctypes.sizeof(modelo)
        nome_modelo = dd.DeviceString
        if u.EnumDisplayDevicesW(dd.DeviceName, 0, ctypes.byref(modelo), 0) and modelo.DeviceString:
            nome_modelo = modelo.DeviceString
        dm = _devmode()
        u.EnumDisplaySettingsW(dd.DeviceName, -1, ctypes.byref(dm))    # -1 = modo atual
        telas.append((dd.DeviceName, bool(dd.StateFlags & 0x4), nome_modelo,
                      (dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency), dm.dmPositionX))
    telas.sort(key=lambda t: t[4])
    return [t[:4] for t in telas]


def _escolher_tela(monitor):
    telas = _telas()
    if not telas:
        return None, "Não achei nenhum monitor."
    m = _normalizar(str(monitor or "principal"))
    numero = re.search(r"\d+", m)
    if numero and 1 <= int(numero.group()) <= len(telas):
        return telas[int(numero.group()) - 1], None
    if any(p in m for p in ("secundario", "segundo", "outro")):
        outros = [t for t in telas if not t[1]]
        return (outros[0], None) if outros else (None, "Só tem um monitor.")
    return next((t for t in telas if t[1]), telas[0]), None


def listar_monitores():
    try:
        telas = _telas()
    except Exception:
        return "Isso só funciona no Windows."
    return "; ".join(f"Monitor {i + 1}{' (principal)' if p else ''}: {modelo}, {w}x{h} a {hz} Hz"
                     for i, (_, p, modelo, (w, h, hz)) in enumerate(telas))


def _modos(nome):
    import ctypes
    modos, i = set(), 0
    while True:
        dm = _devmode()
        if not ctypes.windll.user32.EnumDisplaySettingsW(nome, i, ctypes.byref(dm)):
            break
        i += 1
        if dm.dmBitsPerPel >= 24:
            modos.add((dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency))
    return modos


def listar_resolucoes(monitor="principal"):
    try:
        tela, erro = _escolher_tela(monitor)
    except Exception:
        return "Isso só funciona no Windows."
    if erro:
        return erro
    por_res = {}
    for w, h, hz in _modos(tela[0]):
        por_res.setdefault((w, h), set()).add(hz)
    lista = sorted(por_res.items(), key=lambda x: -(x[0][0] * x[0][1]))[:14]
    return f"{tela[2]} (atual {tela[3][0]}x{tela[3][1]} a {tela[3][2]} Hz). Disponíveis: " + "; ".join(
        f"{w}x{h} ({', '.join(str(z) for z in sorted(hz))} Hz)" for (w, h), hz in lista)


def _aplicar_modo(nome, w, h, hz):
    import ctypes
    dm = _devmode()
    ctypes.windll.user32.EnumDisplaySettingsW(nome, -1, ctypes.byref(dm))
    dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency = w, h, hz
    dm.dmFields = 0x80000 | 0x100000 | 0x400000          # largura, altura, frequência
    teste = ctypes.windll.user32.ChangeDisplaySettingsExW(nome, ctypes.byref(dm), None, 0x2, None)   # só testa
    if teste != 0:
        return teste
    return ctypes.windll.user32.ChangeDisplaySettingsExW(nome, ctypes.byref(dm), None, 0x1, None)    # aplica e salva


def _reverter_resolucao(automatico=True):
    dados = dict(REVERTER)
    REVERTER.clear()
    if not dados:
        return "Não tinha nenhuma mudança de resolução para desfazer."
    t = dados.get("timer")
    if t:
        t.cancel()
    w, h, hz = dados["antes"]
    _aplicar_modo(dados["tela"], w, h, hz)
    log(f"resolução revertida para {w}x{h} a {hz} Hz ({'automático' if automatico else 'pedido'})")
    if automatico:
        falar("Como você não confirmou, voltei a resolução anterior.")
    return f"Voltei para {w}x{h} a {hz} Hz."


def manter_resolucao():
    dados = dict(REVERTER)
    REVERTER.clear()
    if not dados:
        return "Não tinha nenhuma mudança esperando confirmação."
    if dados.get("timer"):
        dados["timer"].cancel()
    return "Beleza, mantive a resolução nova."


def mudar_resolucao(largura, altura, frequencia=0, monitor="principal", confirmado=False):
    try:
        tela, erro = _escolher_tela(monitor)
    except Exception:
        return "Isso só funciona no Windows."
    if erro:
        return erro
    nome, principal, modelo, atual = tela
    w, h = int(largura), int(altura)
    modos = _modos(nome)
    hz_possiveis = sorted({z for (a, b, z) in modos if (a, b) == (w, h)})
    if not hz_possiveis:
        return f"O monitor {modelo} não aceita {w}x{h}. {listar_resolucoes(monitor)}"
    hz = int(frequencia) if frequencia and int(frequencia) in hz_possiveis else (
        atual[2] if atual[2] in hz_possiveis else hz_possiveis[-1])
    qual = "principal" if principal else modelo
    pergunta = (f"Mudo o monitor {qual} para {w}x{h} a {hz} Hz? Se a tela ficar estranha, é só não confirmar "
                f"que eu volto sozinho em 15 segundos.")
    msg = _confirmar(f"res:{nome}:{w}x{h}@{hz}", pergunta, confirmado,
                     executar=lambda: _trocar_resolucao(nome, atual, w, h, hz))
    if msg:
        return msg
    return _trocar_resolucao(nome, atual, w, h, hz)


ESPERA_MANTER = 15      # segundos para dizer "mantém", contados DEPOIS que ele termina de falar


def _armar_reversao(segundos):
    t = REVERTER.get("timer")
    if t:
        t.cancel()
    novo = threading.Timer(segundos, _reverter_resolucao)
    novo.daemon = True
    REVERTER["timer"] = novo
    novo.start()


def _trocar_resolucao(nome, atual, w, h, hz):
    if REVERTER:
        _reverter_resolucao(automatico=False)
    r = _aplicar_modo(nome, w, h, hz)
    if r != 0:
        return f"O Windows recusou a mudança (código {r})."
    REVERTER.update(tela=nome, antes=atual, armar=True)
    _armar_reversao(ESPERA_MANTER + 30)     # segurança: se ele não chegar a falar, ainda volta sozinho
    log(f"resolução {atual} -> {w}x{h}@{hz} no {nome} (esperando confirmação)")
    return (f"Mudei para {w}x{h} a {hz} Hz. Se ficou bom, diga: mantém. "
            f"Se não disser nada em {ESPERA_MANTER} segundos, eu volto para a anterior.")


def tema_do_windows(modo="escuro"):
    import ctypes
    import winreg
    claro = 0 if "escur" in _normalizar(modo) or "dark" in modo.lower() else 1
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", 0, winreg.KEY_SET_VALUE) as k:
        winreg.SetValueEx(k, "AppsUseLightTheme", 0, winreg.REG_DWORD, claro)
        winreg.SetValueEx(k, "SystemUsesLightTheme", 0, winreg.REG_DWORD, claro)
    ctypes.windll.user32.SendMessageTimeoutW(0xFFFF, 0x1A, 0, "ImmersiveColorSet", 0x2, 3000, None)
    return "Tema claro ligado." if claro else "Tema escuro ligado."


_CHAVE_LUZ = "\\".join([
    r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current",
    "default$windows.data.bluelightreduction.bluelightreductionstate",
    "windows.data.bluelightreduction.bluelightreductionstate"])


def luz_noturna(ligar=True):
    """Liga/desliga a Luz noturna do Windows na hora (mesmo valor que o botão das Configurações muda)."""
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, _CHAVE_LUZ, 0, winreg.KEY_READ | winreg.KEY_SET_VALUE) as k:
            dados = bytearray(winreg.QueryValueEx(k, "Data")[0])
            ligada = len(dados) > 18 and dados[18] == 0x15
            if bool(ligar) == ligada:
                return "A luz noturna já está ligada." if ligada else "A luz noturna já está desligada."
            if len(dados) not in (41, 43) or dados[18] not in (0x13, 0x15):
                raise ValueError(f"formato desconhecido ({len(dados)} bytes)")
            if ligada:                                    # desligar: tira 2 bytes
                novo = bytearray(41)
                novo[0:22] = dados[0:22]
                novo[23:41] = dados[25:43]
                novo[18] = 0x13
            else:                                         # ligar: põe 2 bytes
                novo = bytearray(43)
                novo[0:22] = dados[0:22]
                novo[25:43] = dados[23:41]
                novo[18] = 0x15
                novo[23], novo[24] = 0x10, 0x00
            for i in range(10, 15):                       # contador de mudança (o Windows só aplica se mudar)
                if novo[i] != 0xFF:
                    novo[i] += 1
                    break
            winreg.SetValueEx(k, "Data", 0, winreg.REG_BINARY, bytes(novo))
    except FileNotFoundError:
        abrir_configuracao("luz noturna")
        return ("Seu Windows ainda não criou a configuração da luz noturna. Abri a página: ative uma vez por lá "
                "e depois eu consigo ligar e desligar sozinho.")
    except Exception as e:
        log(f"luz noturna: {e!r}")
        abrir_configuracao("luz noturna")
        return "Não consegui mudar direto, então abri a página da luz noturna para você."
    log(f"luz noturna {'ligada' if ligar else 'desligada'}")
    return "Luz noturna ligada." if ligar else "Luz noturna desligada."


def transparencia(ligar=True):
    """Efeitos de transparência do Windows (barra de tarefas, menus)."""
    import ctypes
    import winreg
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", 0, winreg.KEY_SET_VALUE) as k:
        winreg.SetValueEx(k, "EnableTransparency", 0, winreg.REG_DWORD, 1 if ligar else 0)
    ctypes.windll.user32.SendMessageTimeoutW(0xFFFF, 0x1A, 0, "ImmersiveColorSet", 0x2, 3000, None)
    return "Transparência ligada." if ligar else "Transparência desligada."


PAGINAS_CONFIG = {
    "bluetooth": "bluetooth", "wifi": "network-wifi", "rede": "network", "internet": "network",
    "som": "sound", "audio": "sound", "tela": "display", "monitor": "display", "resolucao": "display",
    "energia": "powersleep", "bateria": "batterysaver", "atualizacoes": "windowsupdate", "windows update": "windowsupdate",
    "aplicativos": "appsfeatures", "apps": "appsfeatures", "aplicativos padrao": "defaultapps",
    "inicializacao": "startupapps", "armazenamento": "storagesense", "mouse": "mousetouchpad", "teclado": "typing",
    "notificacoes": "notifications", "papel de parede": "personalization-background", "personalizacao": "personalization",
    "cores": "colors", "tema": "themes", "privacidade": "privacy", "microfone": "privacy-microphone",
    "camera": "privacy-webcam", "data e hora": "dateandtime", "idioma": "regionlanguage",
    "impressoras": "printers", "dispositivos": "devices", "contas": "yourinfo", "seguranca": "windowsdefender",
    "firewall": "windowsdefender", "antivirus": "windowsdefender", "jogos": "gaming-gamebar", "foco": "quiethours",
    "luz noturna": "nightlight", "sobre": "about", "proxy": "network-proxy", "vpn": "network-vpn",
}


def abrir_configuracao(pagina="inicio"):
    p = _normalizar(pagina).strip()
    if p in ("gerenciador de tarefas", "task manager"):
        os.startfile("taskmgr.exe")
        return "Abrindo o Gerenciador de Tarefas."
    if p in ("painel de controle",):
        os.startfile("control.exe")
        return "Abrindo o Painel de Controle."
    pc = _compacto(p)                     # "Wi-Fi" -> "wifi", "data e hora" -> "dataehora"
    paginas = {_compacto(k): v for k, v in PAGINAS_CONFIG.items()}
    alvo = paginas.get(pc) or next((v for k, v in paginas.items() if k in pc or (pc and pc in k)), "")
    os.startfile(f"ms-settings:{alvo}")
    return f"Abrindo as configurações de {pagina}." if alvo else "Abrindo as Configurações do Windows."


def papel_de_parede(caminho):
    import ctypes
    anterior = DADOS / "papel_de_parede_anterior.txt"
    if _normalizar(caminho).strip() in ("anterior", "antigo", "volta", "o de antes"):
        if not anterior.exists():
            return "Não tenho o papel de parede anterior guardado."
        destino = anterior.read_text(encoding="utf-8").strip()
    else:
        try:
            p = _existente(caminho)
        except PermissionError as e:
            return str(e)
        if not p.is_file() or p.suffix.lower() not in (".jpg", ".jpeg", ".png", ".bmp"):
            return "Preciso de uma imagem .jpg, .png ou .bmp. Use procurar_arquivo para achar."
        destino = str(p)
        atual = ctypes.create_unicode_buffer(520)
        ctypes.windll.user32.SystemParametersInfoW(0x73, 520, atual, 0)     # pega o atual antes de trocar
        if atual.value:
            anterior.write_text(atual.value, encoding="utf-8")
    ok = ctypes.windll.user32.SystemParametersInfoW(0x14, 0, destino, 0x1 | 0x2)
    return "Papel de parede trocado. Se quiser o antigo, diga: volta o papel de parede." if ok else "Não consegui trocar."


PLANOS = {"economia": "a1841308-3541-4fab-bc81-f71556f20b4a", "equilibrado": "381b4222-f694-41f0-9685-ff5bb260df2e",
          "desempenho": "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"}


def plano_de_energia(modo="equilibrado", confirmado=False):
    m = _normalizar(modo)
    chave = "desempenho" if ("desemp" in m or "alto" in m or "max" in m) else ("economia" if "econ" in m else "equilibrado")
    msg = _confirmar(f"energia:{chave}", f"Mudo o plano de energia para {chave}?", confirmado,
                     executar=lambda: _aplicar_plano(chave))
    if msg:
        return msg
    return _aplicar_plano(chave)


def _aplicar_plano(chave):
    import subprocess as sp
    r = sp.run(["powercfg", "/setactive", PLANOS[chave]], capture_output=True, timeout=20,
               creationflags=getattr(sp, "CREATE_NO_WINDOW", 0))
    if r.returncode != 0:
        return f"Esse PC não tem o plano {chave} disponível. Posso abrir as configurações de energia."
    return f"Plano de energia agora é {chave}."


def area_de_trabalho_visivel():
    """True se você está olhando a Área de Trabalho (nenhum programa na frente)."""
    try:
        ctypes, wintypes, u, k = _win()
        fg = u.GetForegroundWindow()
        classe = ctypes.create_unicode_buffer(64)
        if fg:
            u.GetClassNameW(fg, classe, 64)
            if classe.value in ("Progman", "WorkerW"):
                return True
        # todas as janelas minimizadas (ex: depois de Win + D)
        return not any(not u.IsIconic(wintypes.HWND(h)) for h, _, exe in _janelas()
                       if exe not in ("explorer", "yasb", "rainmeter", "") and "Overlay" not in exe)
    except Exception:
        return False


ATALHOS = {
    "trocar_janela": ("alt", "tab"),
    "mostrar_area_de_trabalho": ("win", "d"),
    "minimizar_tudo": ("win", "m"),
    "print_de_tela": ("win", "shift", "s"),
    "nova_aba": ("ctrl", "t"),
    "fechar_aba": ("ctrl", "w"),
    "reabrir_aba": ("ctrl", "shift", "t"),
    "proxima_aba": ("ctrl", "tab"),
    "atualizar_pagina": ("f5",),
    "tela_cheia": ("f11",),
    "pausar_continuar_midia": ("playpause",),
    "proxima_midia": ("nexttrack",),
    "midia_anterior": ("prevtrack",),
    "bloquear_pc": ("win", "l"),
    "copiar": ("ctrl", "c"),
    "colar": ("ctrl", "v"),
    "desfazer": ("ctrl", "z"),
    "salvar": ("ctrl", "s"),
    "enter": ("enter",),
}


def atalho(acao):
    import pyautogui
    teclas = ATALHOS.get(acao)
    if not teclas:
        return "Atalho desconhecido."
    if len(teclas) == 1:
        pyautogui.press(teclas[0])
    else:
        pyautogui.hotkey(*teclas)
    return "Feito."


def digitar_texto(texto):
    """Cola o texto na janela em foco (funciona com acentos)."""
    import pyautogui
    subprocess.run(["powershell", "-NoProfile", "-Command", "Set-Clipboard -Value $env:JARVIS_TEXTO"], timeout=15,
                   env={**os.environ, "JARVIS_TEXTO": texto},
                   creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    time.sleep(0.2)
    pyautogui.hotkey("ctrl", "v")
    return "Texto digitado."



# ---------- Arquivos ----------
EXECUTAVEIS = {".exe", ".bat", ".cmd", ".msi", ".ps1", ".vbs", ".lnk", ".com", ".scr", ".jar"}
LIMITE_LEITURA = 6000  # caracteres (o limite grátis da API é pequeno)


def _raizes():
    todas = {**config.PASTAS, **carregar_json(ARQ_PASTAS, {})}
    return {nome.lower(): Path(os.path.expandvars(p)).resolve() for nome, p in todas.items()}


TURNO = 0            # conta as mensagens do usuário (para a confirmação valer só na próxima fala)
PENDENTE = {}        # pasta esperando confirmação
PENDENTE_PC = {}     # desligar/reiniciar esperando confirmação
PENDENTE_CFG = {}    # mudança de configuração do PC esperando confirmação
REVERTER = {}        # resolução nova esperando "mantém" (senão volta sozinha)


def _pasta_proibida(p):
    s = str(p).lower()
    if p == Path(p.anchor):
        return "Não posso liberar um disco inteiro, escolha uma pasta dentro dele."
    for proibida in ("\\windows", "\\program files", "\\programdata", "\\appdata", "\\$recycle.bin",
                     "\\system volume information", "/etc", "/usr", "/bin"):
        if proibida in s:
            return "Essa é uma pasta do sistema, por segurança não libero."
    return None


def _caminho_falado(p):
    return " > ".join(Path(p).parts).replace("\\", "")


def _lugar(p):
    """Jeito curto de falar onde fica: 'documentos > projetos' (pelo apelido da pasta liberada)."""
    p = Path(p)
    melhor = None
    for nome, raiz in _raizes().items():
        if (p == raiz or raiz in p.parents) and (melhor is None or len(raiz.parts) > len(melhor[1].parts)):
            melhor = (nome, raiz)
    if not melhor:
        return _caminho_falado(p)
    return " > ".join([melhor[0], *p.relative_to(melhor[1]).parts])


def adicionar_pasta(caminho, apelido="", confirmado=False):
    p = Path(os.path.expandvars(caminho.strip().strip('"'))).resolve()
    if not p.is_dir():
        return f"A pasta '{caminho}' não existe. Use procurar_pasta_no_pc para achar o caminho certo."
    motivo = _pasta_proibida(p)
    if motivo:
        return motivo
    apelido = (apelido or p.name).strip().lower()
    if apelido in _raizes() and _raizes()[apelido] == p:
        return f"A pasta {p} já está liberada como '{apelido}'."
    if apelido in _raizes():
        apelido = f"{apelido} {len(_raizes())}"
    pronto = (confirmado and PENDENTE.get("caminho") == str(p)
              and PENDENTE.get("turno", TURNO) < TURNO)
    if not pronto:
        PENDENTE.clear()
        PENDENTE.update(caminho=str(p), apelido=apelido, turno=TURNO, quando=time.time())
        print(f"   📁 Aguardando confirmação para liberar: {p}  (apelido: {apelido})")
        return ("AINDA NÃO FEITO. Pergunte ao usuário exatamente: "
                f"'Vou liberar a pasta {p.name}, no caminho {_caminho_falado(p)}, com o apelido {apelido}. Tem certeza?' "
                "e espere ele responder.")
    extras = carregar_json(ARQ_PASTAS, {})
    extras[PENDENTE["apelido"]] = str(p)
    salvar_json(ARQ_PASTAS, extras)
    PENDENTE.clear()
    return f"Pronto, a pasta {p.name} está liberada."


def remover_pasta(apelido):
    extras = carregar_json(ARQ_PASTAS, {})
    chave = apelido.strip().lower()
    if chave in extras:
        del extras[chave]
        salvar_json(ARQ_PASTAS, extras)
        return f"Pasta '{chave}' removida da lista."
    if chave in (k.lower() for k in config.PASTAS):
        return "Essa pasta é fixa, está no config.py. Peça para o usuário tirar de lá."
    return f"Não achei a pasta '{apelido}'. Liberadas: {', '.join(_raizes())}"


def listar_pastas_liberadas():
    return "Pastas liberadas: " + "; ".join(f"{k} = {v}" for k, v in _raizes().items())


def procurar_pasta_no_pc(nome):
    """Procura pastas pelo nome em todos os discos (só nomes, até 4 níveis)."""
    alvo = nome.lower().strip()
    pular = {"windows", "$recycle.bin", "system volume information", "appdata", "programdata",
             "node_modules", ".git", "__pycache__", "winsxs", "windowsapps"}
    discos = [f"{l}:\\" for l in string.ascii_uppercase if os.path.exists(f"{l}:\\")] or [str(Path.home())]
    achados, inicio = [], time.time()
    for disco in discos:
        for raiz, dirs, _ in os.walk(disco):
            nivel = len(Path(raiz).relative_to(disco).parts)
            dirs[:] = [d for d in dirs if d.lower() not in pular and not d.startswith(".")] if nivel < 4 else []
            for d in dirs:
                if alvo in d.lower():
                    achados.append(str(Path(raiz) / d))
            if len(achados) >= 12 or time.time() - inicio > 10:
                break
    return ("Pastas encontradas: " + "; ".join(achados[:12])) if achados else f"Nenhuma pasta com '{nome}'."


def _resolver(caminho):
    """Aceita caminho completo ou 'apelido/arquivo' (ex: 'area de trabalho/notas.txt').
    Só permite caminhos dentro das PASTAS do config."""
    caminho = (caminho or "").strip().strip('"').replace("\\", "/")
    raizes = _raizes()
    p = None
    low = caminho.lower()
    for nome in sorted(raizes, key=len, reverse=True):
        if low == nome or low.startswith(nome + "/"):
            p = raizes[nome] / caminho[len(nome):].lstrip("/")
            break
    if p is None:
        p = Path(caminho)
        if not p.is_absolute():
            p = list(raizes.values())[0] / caminho
    p = p.resolve()
    if not any(p == r or r in p.parents for r in raizes.values()):
        raise PermissionError(f"Fora das pastas permitidas ({', '.join(config.PASTAS)}).")
    return p


PULAR_PASTAS = {"node_modules", "__pycache__", "appdata", ".git", "venv", ".venv", "site-packages", ".gradle",
                ".idea", ".vs", "$recycle.bin", "system volume information", "windows", "programdata",
                ".jarvis_backup", "_versao_antiga"}
PALAVRAS_VAZIAS = {"arquivo", "documento", "planilha", "chamado", "chamada", "nome", "o", "a", "os", "as",
                   "do", "da", "de", "meu", "minha"}


def _compacto(texto):
    return re.sub(r"[^a-z0-9]", "", _normalizar(texto))


def _nota_nome(alvo, stem, cheio, comparador, limite):
    """0..1: o quanto o nome do arquivo parece com o que pediram (tudo já compactado por _compacto).
    Ignora maiúsculas, acentos, espaços e símbolos ("relatorio vendas" ~ "RelatorioVendas.xlsx")."""
    if not stem:
        return 0.0
    if alvo == stem or alvo == cheio:
        return 1.0
    if alvo in cheio:
        return 0.93
    if len(stem) >= 4 and stem in alvo:
        return 0.8
    melhor = 0.0
    for nome in (stem, cheio):
        # contas baratas primeiro: quase nenhum nome chega na comparação completa (que é a parte lenta)
        if 2 * min(len(alvo), len(nome)) < limite * (len(alvo) + len(nome)):
            continue
        comparador.set_seq1(nome)
        if comparador.real_quick_ratio() >= limite and comparador.quick_ratio() >= limite:
            melhor = max(melhor, comparador.ratio())
    return melhor


class IndiceArquivos:
    """Os nomes dos arquivos de um conjunto de pastas, na memória. Só guarda nomes, nunca o conteúdo.
    Antes cada pedido andava pelo disco inteiro comparando nome por nome: 8 s, e ainda parava no meio."""
    VALIDADE = 90          # segundos: mais velho que isso, atualiza em segundo plano depois de responder
    VELHO = 3600           # mais velho que isso, atualiza antes de responder

    def __init__(self):
        self.trava = threading.Lock()
        self.guardados = {}          # (pastas, profundidade) -> (quando, [(stem, cheio, pasta, nome)])
        self.atualizando = set()

    def esquecer(self):
        """O próprio Orion criou, moveu ou renomeou algo: olha o disco de novo na próxima busca."""
        self.guardados.clear()

    def idade_minima(self):
        return time.time() - max((q for q, _ in self.guardados.values()), default=0)

    def _ler(self, bases, profundidade, segundos, devagar=False, pular=()):
        itens, inicio, conta = [], time.time(), 0
        vistas = {str(p).lower() for p in pular}      # pastas que não precisa olhar (e as repetidas)
        pilha = [(str(b), 0) for b in reversed(bases)]
        while pilha and time.time() - inicio < segundos:
            pasta, nivel = pilha.pop()
            if pasta.lower() in vistas:
                continue
            vistas.add(pasta.lower())
            conta += 1
            if devagar and conta % 40 == 0:
                time.sleep(0.004)                     # deixa a animação e a voz respirarem
            try:
                with os.scandir(pasta) as entradas:
                    for e in entradas:
                        nome = e.name
                        eh_pasta = e.is_dir(follow_symlinks=False)
                        if eh_pasta and (nome.lower() in PULAR_PASTAS or nome[0] in "$."):
                            continue
                        base, ponto, ext = nome.rpartition(".")
                        cheio = _compacto(nome)
                        stem = cheio if eh_pasta or not ponto or not base else cheio[:len(cheio) - len(_compacto(ext))]
                        itens.append((stem, cheio, pasta, nome))
                        if eh_pasta and nivel < profundidade:
                            pilha.append((e.path, nivel + 1))
            except OSError:
                continue
        return itens

    def nomes(self, bases, profundidade, segundos, novo=False, pular=()):
        chave = (tuple(str(b) for b in bases), profundidade)
        quando, itens = self.guardados.get(chave, (0, None))
        idade = time.time() - quando
        if itens is None or idade > self.VELHO or (novo and idade > 20):
            with self.trava:
                itens = self._ler(bases, profundidade, segundos, pular=pular)
                self.guardados[chave] = (time.time(), itens)
        elif idade > self.VALIDADE and not pular:
            self.preparar(bases, profundidade)
        return itens

    def preparar(self, bases, profundidade):
        """Lê as pastas em segundo plano."""
        chave = (tuple(str(b) for b in bases), profundidade)
        if chave in self.atualizando:
            return
        self.atualizando.add(chave)

        def rodar():
            try:
                itens = self._ler(bases, profundidade, 60, devagar=True)
                self.guardados[chave] = (time.time(), itens)
            finally:
                self.atualizando.discard(chave)
        threading.Thread(target=rodar, daemon=True).start()


INDICE = IndiceArquivos()


def _varrer(bases, alvo, limite_nota, profundidade, segundos, pular=()):
    bases = [b for b in bases if b.exists()]
    if not alvo or not bases:
        return []
    for novo in (False, True):
        comparador = SequenceMatcher(None, "", alvo, autojunk=False)
        achados = []
        for stem, cheio, pasta, nome in INDICE.nomes(bases, profundidade, segundos, novo, pular):
            nota = _nota_nome(alvo, stem, cheio, comparador, limite_nota)
            if nota >= limite_nota:
                achados.append((nota, os.path.join(pasta, nome)))
        achados.sort(key=lambda x: -x[0])
        achados = [a for a in achados[:40] if os.path.exists(a[1])]
        # achou bem: pronto. Senão pode ser um arquivo novo: olha o disco de novo
        if achados and achados[0][0] >= 0.93:
            break
    return achados


def _alvo_da_busca(nome):
    palavras = [p for p in _normalizar(nome).split() if p not in PALAVRAS_VAZIAS]
    return _compacto(" ".join(palavras) or nome)


def procurar_arquivo(nome, pasta=""):
    """Procura por nome aproximado nas pastas liberadas; se não achar, olha o resto do PC (só nomes)."""
    try:
        bases = [_resolver(pasta)] if pasta else list(_raizes().values())
    except PermissionError as e:
        return str(e)
    alvo = _alvo_da_busca(nome)
    achados = _varrer(bases, alvo, 0.74, 8, 8)
    if pasta and not achados:                       # não estava na pasta que ele disse: tenta em todas
        achados = _varrer(list(_raizes().values()), alvo, 0.74, 8, 8)
    if achados:
        lista = [f"{c} (parecido {int(n * 100)}%)" if n < 1 else c for n, c in achados[:8]]
        return "Encontrados (o primeiro é o mais provável): " + "; ".join(lista)
    # fora das pastas liberadas: procura só pelos nomes, para poder oferecer liberar a pasta
    fora = {Path.home()} | {r.parent for r in _raizes().values()}
    externos = [(n, c) for n, c in _varrer(sorted(fora), alvo, 0.8, 5, 4, pular=_raizes().values())
                if not any(Path(c) == r or r in Path(c).parents for r in _raizes().values())]
    if externos:
        caminho = externos[0][1]
        return (f"Não está nas pastas liberadas, mas achei em: {caminho}. "
                f"Diga isso ao usuário e pergunte se quer liberar a pasta {Path(caminho).parent} (use adicionar_pasta).")
    return f"Nada encontrado parecido com '{nome}'. Pergunte em que pasta está ou outro nome."


def _existente(caminho):
    """Resolve o caminho; se não existir, tenta achar o arquivo pelo nome (a IA às vezes erra uma pasta do meio)."""
    p = _resolver(caminho)
    if p.exists():
        return p
    achados = _varrer(list(_raizes().values()), _compacto(p.name), 0.97, 8, 5)
    if achados and (len(achados) == 1 or achados[0][0] > achados[1][0]):
        log(f"caminho corrigido: {p} -> {achados[0][1]}")
        return Path(achados[0][1])
    return p


def listar_pasta(caminho):
    try:
        p = _resolver(caminho)
    except PermissionError as e:
        return str(e)
    if not p.is_dir():
        return "Essa pasta não existe."
    itens = sorted(p.iterdir(), key=lambda x: (x.is_file(), x.name.lower()))[:60]
    return f"Conteúdo de {p}: " + "; ".join(("[pasta] " if i.is_dir() else "") + i.name for i in itens)


def abrir_arquivo(caminho, confirmado=False):
    try:
        p = _existente(caminho)
    except PermissionError as e:
        return str(e)
    if not p.exists():
        return f"Não existe: {p}. Use procurar_arquivo."

    def abrir():
        os.startfile(str(p))
        print(f"   📂 {p}")
        return f"Abrindo {p.stem}."
    if p.suffix.lower() in EXECUTAVEIS:
        pergunta = _confirmar(f"exe:{p}", f"Achei o programa {p.stem} em {_lugar(p.parent)}. Quer que eu abra?", confirmado,
                              abrir, "Ok, não abri.")
        if pergunta:
            return pergunta
    return abrir()


EXT_CODIGO = {".py", ".java", ".js", ".ts", ".c", ".cpp", ".cs", ".html", ".css", ".json", ".md", ".bat",
              ".sql", ".kt", ".xml", ".yml", ".yaml", ".txt", ".csv", ".ini", ".cfg", ".toml"}


def ler_arquivo(caminho, linha_inicio=None, linha_fim=None):
    try:
        p = _existente(caminho)
    except PermissionError as e:
        return str(e)
    if not p.is_file():
        return f"Arquivo não existe: {p}. Use procurar_arquivo."
    if p.suffix.lower() in EXECUTAVEIS or p.suffix.lower() in {".png", ".jpg", ".mp4", ".mp3", ".zip", ".pdf",
                                                              ".docx", ".xlsx", ".xls"}:
        return "Não consigo ler esse tipo de arquivo, só arquivos de texto/código. Posso abrir ele (abrir_arquivo)."
    try:
        texto = p.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        texto = p.read_text(encoding="latin-1")
    linhas = texto.splitlines()
    if linha_inicio or linha_fim or (p.suffix.lower() in EXT_CODIGO and p.suffix.lower() != ".txt"):
        ini = max(1, int(linha_inicio or 1))
        fim_l = min(len(linhas), int(linha_fim or len(linhas)))
        texto = "\n".join(f"{n:4d}| {linhas[n - 1]}" for n in range(ini, fim_l + 1))
        cab = f"{p} (linhas {ini}-{fim_l} de {len(linhas)}):\n"
    else:
        cab = f"Conteúdo de {p}:\n"
    if len(texto) > LIMITE_LEITURA:
        texto = texto[:LIMITE_LEITURA] + "\n...[cortado; use linha_inicio/linha_fim para ver o resto]"
    return cab + texto


def _achar_java():
    import shutil
    j = shutil.which("java")
    if j:
        return j
    for base in (Path.home() / ".jdks", Path(r"C:\Program Files\Java"),
                 Path(r"C:\Program Files\Eclipse Adoptium")):
        for exe in sorted(base.glob("*/bin/java.exe"), reverse=True) if base.exists() else []:
            return str(exe)
    return None


def executar_codigo(caminho, entrada="", janela=False):
    """Roda um arquivo .py / .java / .js e devolve a saída (para testar e corrigir código)."""
    import shutil
    try:
        p = _existente(caminho)
    except PermissionError as e:
        return str(e)
    if not p.is_file():
        return f"Arquivo não existe: {p}"
    ext = p.suffix.lower()
    python = Path(sys.executable)
    if python.name.lower() == "pythonw.exe" and python.with_name("python.exe").exists():
        python = python.with_name("python.exe")
    if ext == ".py":
        cmd = [str(python), "-X", "utf8", str(p)]
    elif ext == ".java":
        java = _achar_java()
        if not java:
            return "Não achei o Java instalado (java.exe)."
        cmd = [java, str(p)]                       # Java 11+ roda o .java direto
    elif ext == ".js" and shutil.which("node"):
        cmd = [shutil.which("node"), str(p)]
    else:
        return "Só sei rodar .py, .java e .js."
    try:
        fonte = p.read_text(encoding="utf-8", errors="replace")
    except Exception:
        fonte = ""
    interativo = bool(re.search(r"\binput\s*\(|Scanner\s*\(|readline|prompt\s*\(", fonte))
    so_define = ext == ".py" and not re.search(r"^(?!def |class |import |from |#|\s|@|$)", fonte, re.M)
    if janela and not interativo:
        janela = False                             # não pede digitação: roda aqui e devolve a saída
    if janela:                                     # programas interativos (input/Scanner): abre num terminal
        import tempfile
        bat = Path(tempfile.gettempdir()) / f"orion_rodar_{p.stem}.bat"
        linhas_bat = [
            "@echo off", "chcp 65001 >nul", f"title {p.name}", f'cd /d "{p.parent}"',
            f"echo  Rodando {p.name}  (aberto pelo Mintaka)", "echo ----------------------------------------", "echo.",
            subprocess.list2cmdline(cmd), "echo.", "echo ----------------------------------------",
            "echo  O programa terminou. Aperte qualquer tecla para fechar.", "pause >nul",
        ]
        bat.write_text("\r\n".join(linhas_bat) + "\r\n", encoding="utf-8")
        subprocess.Popen(["cmd", "/c", str(bat)], cwd=str(p.parent),
                         creationflags=getattr(subprocess, "CREATE_NEW_CONSOLE", 0))
        return (f"Abri {p.name} num terminal: o programa está esperando o usuário digitar lá. "
                f"Diga isso em uma frase curta.")
    try:
        r = subprocess.run(cmd, cwd=str(p.parent), input=(entrada or "") + "\n", capture_output=True,
                           text=True, encoding="utf-8", errors="replace", timeout=20,
                           env={**os.environ, "PYTHONIOENCODING": "utf-8"},
                           creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    except subprocess.TimeoutExpired:
        return "Passou de 20 segundos e parei (loop infinito ou esperando digitação). Para interagir, rode com janela=true."
    saida = (r.stdout or "").strip()[-2500:]
    erros = (r.stderr or "").strip()[-2500:]
    aviso = ""
    if so_define and not saida and not erros:
        aviso = ("\nATENÇÃO: este arquivo só DEFINE funções e não chama nenhuma, então rodar não faz nada. "
                 "Se o usuário quer usar, rode o arquivo que tem o código principal ou acrescente um "
                 "'if __name__ == \"__main__\":' chamando a função.")
    return (f"Rodei {p.name}. Código de saída {r.returncode}.\nSaída:\n{saida or '(nada)'}"
            + (f"\nErros:\n{erros}" if erros else "") + aviso)


def abrir_no_vscode(caminho):
    import shutil
    try:
        p = _existente(caminho)
    except PermissionError as e:
        return str(e)
    code = shutil.which("code") or os.path.expandvars(r"%LOCALAPPDATA%\Programs\Microsoft VS Code\Code.exe")
    if not shutil.which("code") and not os.path.exists(code):
        return "Não achei o VS Code."
    subprocess.Popen([code, str(p)], creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    return f"Abrindo {p.name} no VS Code."


def arvore_projeto(caminho, profundidade=3):
    try:
        p = _existente(caminho)
    except PermissionError as e:
        return str(e)
    if not p.is_dir():
        return "Isso não é uma pasta."
    linhas = [f"{p.name}/"]

    def andar(pasta, nivel):
        if nivel > int(profundidade) or len(linhas) > 120:
            return
        itens = sorted(pasta.iterdir(), key=lambda x: (x.is_file(), x.name.lower()))
        for i in itens:
            if i.name.lower() in PULAR_PASTAS or i.name.startswith("."):
                continue
            linhas.append("  " * nivel + (f"{i.name}/" if i.is_dir() else i.name))
            if i.is_dir():
                andar(i, nivel + 1)

    andar(p, 1)
    return "\n".join(linhas[:120])


def criar_pasta(caminho):
    try:
        p = _resolver(caminho)
    except PermissionError as e:
        return str(e)
    if RAIZ in p.parents:
        return "Não crio pastas dentro do próprio Mintaka."
    p.mkdir(parents=True, exist_ok=True)
    return f"Pasta criada: {p}"


def _backup(p):
    if p.exists():
        pasta = p.parent / ".jarvis_backup"
        pasta.mkdir(exist_ok=True)
        destino = pasta / f"{p.stem}_{datetime.datetime.now():%Y%m%d_%H%M%S}{p.suffix}"
        destino.write_bytes(p.read_bytes())


def escrever_arquivo(caminho, conteudo, modo="criar"):
    try:
        p = _resolver(caminho)
    except PermissionError as e:
        return str(e)
    if p.suffix.lower() in EXECUTAVEIS or RAIZ in p.parents:
        return "Por segurança não escrevo nesse tipo de arquivo nem na pasta do próprio Mintaka."
    p.parent.mkdir(parents=True, exist_ok=True)
    if modo == "acrescentar":
        _backup(p)
        with open(p, "a", encoding="utf-8") as f:
            f.write(("\n" if p.exists() and p.stat().st_size else "") + conteudo)
        return f"Texto acrescentado em {p}"
    if p.exists() and modo != "sobrescrever":
        return (f"NÃO SALVEI: {p.name} já existe. Se é para trocar o conteúdo, chame de novo com modo "
                f"'sobrescrever' (faz backup). Não continue como se tivesse salvo.")
    _backup(p)
    p.write_text(conteudo, encoding="utf-8")
    return f"Arquivo salvo: {p}"


def editar_arquivo(caminho, trecho_antigo, trecho_novo, todas=False):
    try:
        p = _existente(caminho)
    except PermissionError as e:
        return str(e)
    if RAIZ in p.parents:
        return "Por segurança não edito a pasta do próprio Mintaka."
    if not p.is_file():
        return f"Arquivo não existe: {p}"
    if p.suffix.lower() in EXECUTAVEIS:
        return "Por segurança não edito esse tipo de arquivo."
    try:
        texto = p.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        texto = p.read_text(encoding="latin-1")
    n = texto.count(trecho_antigo)
    if n == 0:
        # tolera diferença de espaços/quebras de linha (a IA às vezes copia o trecho com espaços diferentes)
        padrao = r"\s+".join(re.escape(parte) for parte in trecho_antigo.split())
        achados = list(re.finditer(padrao, texto)) if padrao else []
        if not achados:
            return "Não achei esse trecho no arquivo. Leia o arquivo primeiro com ler_arquivo."
        if len(achados) > 1 and not todas:
            return f"O trecho aparece {len(achados)} vezes; mande um trecho maior ou use todas=true."
        _backup(p)
        novo = re.sub(padrao, lambda m: trecho_novo, texto, count=0 if todas else 1)
        p.write_text(novo, encoding="utf-8")
        return f"Arquivo editado: {p}"
    if n > 1 and not todas:
        return f"O trecho aparece {n} vezes; mande um trecho maior para ser único (ou use todas=true para trocar todas)."
    _backup(p)
    p.write_text(texto.replace(trecho_antigo, trecho_novo), encoding="utf-8")
    return f"Arquivo editado: {p}" + (f" ({n} trocas)" if n > 1 else "")


def editar_linhas(caminho, linha_inicio, linha_fim=None, novo_texto=""):
    """Troca as linhas [inicio..fim] por novo_texto. novo_texto vazio = apaga as linhas.
    Para INSERIR antes da linha N sem apagar nada: linha_fim = N - 1."""
    try:
        p = _existente(caminho)
    except PermissionError as e:
        return str(e)
    if RAIZ in p.parents or p.suffix.lower() in EXECUTAVEIS:
        return "Por segurança não edito esse arquivo."
    if not p.is_file():
        return f"Arquivo não existe: {p}"
    try:
        texto = p.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        texto = p.read_text(encoding="latin-1")
    linhas = texto.split("\n")
    ini = max(1, int(linha_inicio))
    fim = int(linha_fim) if linha_fim not in (None, "") else ini
    if ini > len(linhas) + 1:
        return f"O arquivo só tem {len(linhas)} linhas."
    fim = min(max(fim, ini - 1), len(linhas))
    novas = novo_texto.split("\n") if novo_texto != "" else []
    _backup(p)
    linhas[ini - 1:fim] = novas
    p.write_text("\n".join(linhas), encoding="utf-8")
    if not novas:
        return f"Apaguei as linhas {ini} a {fim} de {p.name}." if fim > ini else f"Apaguei a linha {ini} de {p.name}."
    if fim < ini:
        return f"Inseri {len(novas)} linha(s) antes da linha {ini} de {p.name}."
    return f"Arquivo editado: {p} (linhas {ini}-{max(fim, ini - 1)} trocadas por {len(novas)} linha(s))."


def editar_planilha(caminho, celula, valor, aba=""):
    """Muda uma célula de uma planilha .xlsx (ex: B3 = 10)."""
    try:
        p = _existente(caminho)
    except PermissionError as e:
        return str(e)
    if p.suffix.lower() not in (".xlsx", ".xlsm"):
        return ("Só consigo editar planilhas .xlsx. Arquivos .xls (Excel antigo) precisam ser salvos como .xlsx "
                "no Excel primeiro.")
    if not p.is_file():
        return f"Planilha não existe: {p}"
    try:
        import openpyxl
    except ImportError:
        import subprocess as sp
        sp.run([sys.executable, "-m", "pip", "install", "-q", "openpyxl"], capture_output=True, timeout=300,
               creationflags=getattr(sp, "CREATE_NO_WINDOW", 0))
        try:
            import openpyxl
        except ImportError:
            return "Não consegui instalar o openpyxl para editar planilhas."
    try:
        wb = openpyxl.load_workbook(p, keep_vba=p.suffix.lower() == ".xlsm")
    except PermissionError:
        return "A planilha está aberta no Excel. Feche e peça de novo."
    ws = wb[aba] if aba and aba in wb.sheetnames else wb.active
    v = str(valor)
    try:
        v = int(v) if re.fullmatch(r"-?\d+", v) else (float(v.replace(",", ".")) if re.fullmatch(r"-?\d+[.,]\d+", v) else valor)
    except ValueError:
        v = valor
    antes = ws[celula.upper()].value
    _backup(p)
    ws[celula.upper()].value = v
    try:
        wb.save(p)
    except PermissionError:
        return "A planilha está aberta no Excel. Feche e peça de novo."
    return f"Célula {celula.upper()} da aba {ws.title}: {antes!r} -> {v!r}."


# ---------- mover / copiar / renomear / apagar ----------
ARQ_MOVIDOS = DADOS / "ultima_acao_arquivos.json"


def _protegido(p):
    """Motivo para não mexer nesse caminho (ou None)."""
    if RAIZ == p or RAIZ in p.parents or DADOS in p.parents:
        return "Por segurança não mexo na pasta do próprio Mintaka."
    if any(p == r for r in _raizes().values()):
        return "Essa é uma das pastas liberadas inteira; por segurança não movo nem apago ela."
    if p == Path(p.anchor):
        return "Não mexo num disco inteiro."
    return None


def _destino(origem, destino):
    """Descobre o caminho final: se 'destino' é uma pasta, o arquivo vai para dentro dela com o mesmo nome."""
    d = _resolver(destino)
    pasta = d.is_dir() or str(destino).rstrip().endswith(("/", "\\")) or (not d.suffix and origem.suffix and not d.exists())
    return (d / origem.name) if pasta else d


def _transferir(origem, destino, copiar=False, sobrescrever=False):
    import shutil
    try:
        o = _existente(origem)
        d = _destino(o, destino)
    except PermissionError as e:
        return str(e)
    if not o.exists():
        return f"Não achei '{origem}'. Use procurar_arquivo para achar o caminho certo."
    motivo = _protegido(o)
    if motivo:
        return motivo
    if RAIZ == d or RAIZ in d.parents:
        return "Por segurança não coloco nada dentro da pasta do próprio Mintaka."
    if d == o:
        return "A origem e o destino são o mesmo lugar."
    if o.is_dir() and (d == o or o in d.parents):
        return "Não dá para mover uma pasta para dentro dela mesma."
    if d.exists() and not sobrescrever:
        return (f"NÃO FEITO: já existe '{d.name}' em {d.parent}. Pergunte ao usuário se quer substituir "
                f"(o antigo vai para a Lixeira) e chame de novo com sobrescrever=true.")
    if d.exists():
        r = _para_lixeira([d])
        if r:
            return r
    d.parent.mkdir(parents=True, exist_ok=True)
    if copiar:
        (shutil.copytree if o.is_dir() else shutil.copy2)(o, d)
    else:
        shutil.move(str(o), str(d))
    salvar_json(ARQ_MOVIDOS, {"tipo": "copiar" if copiar else "mover", "de": str(o), "para": str(d)})
    log(f"{'copiou' if copiar else 'moveu'}: {o} -> {d}")
    acao = "Copiei" if copiar else "Movi"
    if not copiar and d.parent == o.parent:
        return f"Renomeei '{o.name}' para '{d.name}'."
    return f"{acao} '{o.name}' para {_lugar(d.parent)}." + (f" Novo nome: {d.name}." if d.name != o.name else "")


def mover_arquivo(origem, destino, sobrescrever=False):
    return _transferir(origem, destino, copiar=False, sobrescrever=sobrescrever)


def copiar_arquivo(origem, destino, sobrescrever=False):
    return _transferir(origem, destino, copiar=True, sobrescrever=sobrescrever)


def renomear_arquivo(caminho, novo_nome):
    try:
        o = _existente(caminho)
    except PermissionError as e:
        return str(e)
    if not o.exists():
        return f"Não achei '{caminho}'."
    novo_nome = Path(novo_nome.strip().strip('"')).name
    if o.is_file() and not Path(novo_nome).suffix and o.suffix:
        novo_nome += o.suffix                          # mantém a extensão se ele não falou
    return _transferir(str(o), str(o.parent / novo_nome))


def _para_lixeira(caminhos):
    """Manda para a Lixeira do Windows (dá para recuperar). Devolve None se deu certo."""
    import ctypes
    from ctypes import wintypes

    class SHFILEOPSTRUCTW(ctypes.Structure):
        _fields_ = [("hwnd", wintypes.HWND), ("wFunc", wintypes.UINT), ("pFrom", wintypes.LPCWSTR),
                    ("pTo", wintypes.LPCWSTR), ("fFlags", ctypes.c_ushort), ("fAnyOperationsAborted", wintypes.BOOL),
                    ("hNameMappings", ctypes.c_void_p), ("lpszProgressTitle", wintypes.LPCWSTR)]
    op = SHFILEOPSTRUCTW()
    op.wFunc = 3                                         # FO_DELETE
    op.pFrom = "\0".join(str(c) for c in caminhos) + "\0\0"
    op.fFlags = 0x40 | 0x10 | 0x4 | 0x400                # desfazível (Lixeira), sem perguntar, sem janela, sem erro na tela
    r = ctypes.windll.shell32.SHFileOperationW(ctypes.byref(op))
    if r != 0 or op.fAnyOperationsAborted:
        return f"O Windows não deixou apagar (código {r}). O arquivo pode estar aberto em outro programa."
    if any(Path(c).exists() for c in caminhos):
        return "Não consegui mandar para a Lixeira (o arquivo pode estar aberto em outro programa)."
    return None


def apagar_arquivo(caminho, confirmado=False):
    """Manda um arquivo/pasta (ou vários, com * no nome) para a Lixeira. Sempre pede confirmação."""
    try:
        if any(c in caminho for c in "*?"):
            base = _resolver(str(Path(caminho.replace("\\", "/")).parent))
            alvos = sorted(base.glob(Path(caminho).name))[:200]
        else:
            alvos = [_existente(caminho)]
    except PermissionError as e:
        return str(e)
    alvos = [a for a in alvos if a.exists()]
    if not alvos:
        return f"Não achei '{caminho}'. Use procurar_arquivo para achar o caminho certo."
    for a in alvos:
        motivo = _protegido(a)
        if motivo:
            return motivo
    if len(alvos) == 1:
        a = alvos[0]
        if a.is_dir():
            n = sum(1 for _ in a.rglob("*"))
            pergunta = f"Apago a pasta {a.name}, em {_lugar(a.parent)}, com {n} itens dentro? Ela vai para a Lixeira."
        else:
            pergunta = f"Apago o arquivo {a.name}, em {_lugar(a.parent)}? Ele vai para a Lixeira."
    else:
        nomes = ", ".join(a.name for a in alvos[:5]) + (f" e mais {len(alvos) - 5}" if len(alvos) > 5 else "")
        pergunta = f"Apago {len(alvos)} itens de {_lugar(alvos[0].parent)} ({nomes})? Eles vão para a Lixeira."
    chave = "apagar:" + "|".join(str(a) for a in alvos)

    def executar():
        r = _para_lixeira(alvos)
        if r:
            return r
        salvar_json(ARQ_MOVIDOS, {"tipo": "apagar", "itens": [str(a) for a in alvos]})
        log(f"apagou (Lixeira): {[str(a) for a in alvos]}")
        return (f"Pronto, mandei {alvos[0].name} para a Lixeira." if len(alvos) == 1
                else f"Pronto, mandei {len(alvos)} itens para a Lixeira.")
    msg = _confirmar(chave, pergunta, confirmado, executar=executar, cancelado="Ok, não apaguei nada.")
    if msg:
        return msg
    return executar()


def desfazer_arquivo():
    """Desfaz a última ação de arquivo (mover, copiar, renomear). Apagados: abre a Lixeira."""
    import shutil
    u = carregar_json(ARQ_MOVIDOS, {})
    if not u:
        return "Não tenho nenhuma ação de arquivo para desfazer."
    if u["tipo"] == "organizar":
        return EXTRAS.desfazer_organizacao(u)
    if u["tipo"] == "apagar":
        import subprocess as sp
        sp.Popen(["explorer", "shell:RecycleBinFolder"])
        return "Abri a Lixeira: clique com o botão direito no arquivo e escolha Restaurar."
    de, para = Path(u["de"]), Path(u["para"])
    if not para.exists():
        return "Não achei mais o arquivo no lugar novo, então não dá para desfazer."
    if u["tipo"] == "copiar":
        r = _para_lixeira([para])
        if r:
            return r
        salvar_json(ARQ_MOVIDOS, {})
        return f"Desfeito: tirei a cópia de {para.name} (foi para a Lixeira)."
    if de.exists():
        return f"Já existe outro '{de.name}' no lugar antigo, não vou sobrescrever."
    de.parent.mkdir(parents=True, exist_ok=True)
    shutil.move(str(para), str(de))
    salvar_json(ARQ_MOVIDOS, {})
    return f"Desfeito: {de.name} voltou para {_lugar(de.parent)}."


FUNCOES = {
    "editar_linhas": editar_linhas, "editar_planilha": editar_planilha,
    "mover_arquivo": mover_arquivo, "copiar_arquivo": copiar_arquivo, "renomear_arquivo": renomear_arquivo,
    "apagar_arquivo": apagar_arquivo, "desfazer_arquivo": desfazer_arquivo,
    "salvar_memoria": salvar_memoria,
    "esquecer_memoria": esquecer_memoria,
    "buscar_na_internet": buscar_na_internet,
    "repositorio_do_orion": repositorio_do_orion,
    "abrir_programa": abrir_ou_focar,
    "abrir_site": abrir_site,
    "pesquisar_web": pesquisar_web,
    "controlar_volume": controlar_volume,
    "rodar_script": rodar_script,
    "listar_janelas": listar_janelas,
    "controlar_janela": controlar_janela,
    "mover_janela_monitor": mover_janela_monitor,
    "desligar_pc": desligar_pc,
    "listar_monitores": listar_monitores,
    "listar_resolucoes": listar_resolucoes,
    "mudar_resolucao": mudar_resolucao,
    "manter_resolucao": manter_resolucao,
    "desfazer_resolucao": lambda: _reverter_resolucao(automatico=False),
    "tema_do_windows": tema_do_windows,
    "luz_noturna": luz_noturna, "transparencia": transparencia,
    "abrir_configuracao": abrir_configuracao,
    "papel_de_parede": papel_de_parede,
    "plano_de_energia": plano_de_energia,
    "atalho": atalho,
    "digitar_texto": digitar_texto,
    "procurar_arquivo": procurar_arquivo,
    "executar_codigo": executar_codigo,
    "abrir_no_vscode": abrir_no_vscode,
    "arvore_projeto": arvore_projeto,
    "criar_pasta": criar_pasta,
    "listar_pasta": listar_pasta,
    "abrir_arquivo": abrir_arquivo,
    "ler_arquivo": ler_arquivo,
    "escrever_arquivo": escrever_arquivo,
    "editar_arquivo": editar_arquivo,
    "adicionar_pasta": adicionar_pasta,
    "remover_pasta": remover_pasta,
    "listar_pastas_liberadas": listar_pastas_liberadas,
    "procurar_pasta_no_pc": procurar_pasta_no_pc,
}


def _f(nome, desc, props, obrig):
    return {"type": "function", "function": {
        "name": nome, "description": desc,
        "parameters": {"type": "object", "properties": props, "required": obrig}}}


FERRAMENTAS = [
    _f("salvar_memoria", "Guarda permanentemente um fato sobre o usuário.",
       {"fato": {"type": "string", "description": "Fato curto, ex: 'Gosta de café sem açúcar'"}}, ["fato"]),
    _f("esquecer_memoria", "Apaga fatos da memória que contenham o trecho.",
       {"trecho": {"type": "string"}}, ["trecho"]),
    _f("abrir_programa", "Abre qualquer programa, jogo ou app instalado no PC pelo nome (aceita nome aproximado). "
       "Um por chamada: para dois programas, chame duas vezes.",
       {"nome": {"type": "string"}}, ["nome"]),
    _f("abrir_site", "Abre um site no navegador.", {"url": {"type": "string"}}, ["url"]),
    _f("repositorio_do_orion", "Link do repositório do PRÓPRIO Mintaka no GitHub (o seu código). Copia o link; "
       "abrir=true abre no navegador.", {"abrir": {"type": "boolean"}}, []),
    _f("buscar_na_internet", "Pesquisa na internet e devolve a resposta para VOCÊ falar (não abre nada). Use para "
       "coisas atuais ou que você não sabe: notícias, resultados de jogos, preços, cotação, lançamentos, quem é o atual X, "
       "horários de eventos, informações de lugares.", {"pergunta": {"type": "string"}}, ["pergunta"]),
    _f("pesquisar_web", "ABRE uma pesquisa no navegador (Google ou YouTube). Só use se o usuário pedir para abrir/"
       "mostrar a pesquisa no navegador; para perguntas, responda você mesmo ou use buscar_na_internet.",
       {"consulta": {"type": "string"},
        "onde": {"type": "string", "enum": ["google", "youtube"]}}, ["consulta"]),
    _f("controlar_volume", "Volume do PC: aumentar, diminuir, mudo, desmutar, ou definir um valor exato (nivel 0-100).",
       {"acao": {"type": "string", "enum": ["aumentar", "diminuir", "mudo", "desmutar", "definir"]},
        "nivel": {"type": "integer", "description": "só para definir, ex: 30"},
        "passos": {"type": "integer", "description": "Cada passo = 2%. Padrão 5."}}, ["acao"]),
    _f("rodar_script", "Executa um script Python do usuário. Disponíveis: " + (", ".join(config.SCRIPTS) or "nenhum"),
       {"nome": {"type": "string"}}, ["nome"]),
    _f("listar_janelas", "Lista as janelas abertas no PC (título e programa).", {}, []),
    _f("listar_monitores", "Lista os monitores com modelo, resolução e frequência atuais.", {}, []),
    _f("listar_resolucoes", "Mostra as resoluções e frequências (Hz) que um monitor aceita.",
       {"monitor": {"type": "string", "description": "'principal', 'secundario' ou o número"}}, []),
    _f("mudar_resolucao", "Muda resolução e/ou frequência de um monitor. Pede confirmação; depois de aplicar, "
       "volta sozinho em 15 s se o usuário não disser 'mantém'.",
       {"largura": {"type": "integer"}, "altura": {"type": "integer"},
        "frequencia": {"type": "integer", "description": "Hz, ex: 60, 144. 0 = manter a atual"},
        "monitor": {"type": "string", "description": "'principal', 'secundario' ou o número"},
        "confirmado": {"type": "boolean", "description": "true só depois que o usuário respondeu que sim"}},
       ["largura", "altura"]),
    _f("manter_resolucao", "Confirma a resolução nova (cancela a volta automática).", {}, []),
    _f("desfazer_resolucao", "Volta agora para a resolução anterior.", {}, []),
    _f("tema_do_windows", "Liga o tema escuro ou claro do Windows.",
       {"modo": {"type": "string", "enum": ["escuro", "claro"]}}, ["modo"]),
    _f("luz_noturna", "Liga ou desliga a Luz noturna do Windows (tela mais amarelada). Faz na hora, sem abrir nada.",
       {"ligar": {"type": "boolean"}}, ["ligar"]),
    _f("transparencia", "Liga ou desliga os efeitos de transparência do Windows.",
       {"ligar": {"type": "boolean"}}, ["ligar"]),
    _f("abrir_configuracao", "Abre uma página das Configurações do Windows (bluetooth, wifi, som, tela, energia, "
       "atualizacoes, aplicativos, inicializacao, mouse, notificacoes, privacidade, seguranca, firewall...). "
       "Use também para coisas que você não pode mudar sozinho.",
       {"pagina": {"type": "string"}}, ["pagina"]),
    _f("papel_de_parede", "Troca o papel de parede por uma imagem (ou 'anterior' para voltar o antigo).",
       {"caminho": {"type": "string"}}, ["caminho"]),
    _f("plano_de_energia", "Muda o plano de energia (economia, equilibrado, desempenho). Pede confirmação.",
       {"modo": {"type": "string", "enum": ["economia", "equilibrado", "desempenho"]},
        "confirmado": {"type": "boolean"}}, ["modo"]),
    _f("desligar_pc", "Desliga, reinicia ou suspende o PC (sempre com confirmação e 30 s para cancelar), "
       "ou cancela um desligamento marcado.",
       {"acao": {"type": "string", "enum": ["desligar", "reiniciar", "suspender", "cancelar"]},
        "confirmado": {"type": "boolean", "description": "true só depois que o usuário respondeu que sim"}},
       ["acao"]),
    _f("mover_janela_monitor", "Manda uma janela para outro monitor (igual Win+Shift+setas). "
       "Mantém maximizada se ela estava maximizada.",
       {"janela": {"type": "string", "description": "Nome do programa ou parte do título; 'atual' = a janela em uso"},
        "destino": {"type": "string", "description": "'principal', 'secundario', 'esquerda', 'direita', 'proximo' ou o número (1, 2, 3)"}},
       ["janela"]),
    _f("controlar_janela", "Foca (traz para frente), minimiza, maximiza, restaura ou fecha uma janela.",
       {"acao": {"type": "string", "enum": ["focar", "minimizar", "maximizar", "restaurar", "fechar"]},
        "janela": {"type": "string", "description": "Nome do programa ou parte do título (ex: 'discord', 'chrome', 'youtube'). Use 'atual' para a janela em uso."}},
       ["acao"]),
    _f("atalho", "Executa um atalho de teclado no PC.",
       {"acao": {"type": "string", "enum": list(ATALHOS)}}, ["acao"]),
    _f("digitar_texto", "Digita/cola um texto na janela que está em foco.",
       {"texto": {"type": "string"}}, ["texto"]),
    _f("procurar_arquivo", "Procura arquivos/pastas pelo nome (aceita nome aproximado, sem precisar de extensão).",
       {"nome": {"type": "string", "description": "Parte do nome, ex: 'notas' ou '.exe'"},
        "pasta": {"type": "string", "description": "Opcional: onde procurar, ex: 'downloads'"}}, ["nome"]),
    _f("listar_pasta", "Mostra o que tem dentro de uma pasta.",
       {"caminho": {"type": "string", "description": "Ex: 'area de trabalho' ou 'downloads/jogos'"}}, ["caminho"]),
    _f("abrir_arquivo", "Abre um arquivo ou programa (.exe, .txt, .pdf, imagem, pasta...) com o programa padrão do Windows.",
       {"caminho": {"type": "string"},
        "confirmado": {"type": "boolean", "description": "true só depois que o usuário confirmou abrir um executável"}}, ["caminho"]),
    _f("ler_arquivo", "Lê um arquivo de texto/código. Código vem com número das linhas.",
       {"caminho": {"type": "string"},
        "linha_inicio": {"type": "integer"}, "linha_fim": {"type": "integer"}}, ["caminho"]),
    _f("executar_codigo", "Roda um .py/.java/.js e devolve a saída e os erros. Use para testar código. "
       "Programas que pedem digitação: passe 'entrada' ou use janela=true para abrir um terminal.",
       {"caminho": {"type": "string"}, "entrada": {"type": "string", "description": "Texto digitado no programa"},
        "janela": {"type": "boolean"}}, ["caminho"]),
    _f("abrir_no_vscode", "Abre um arquivo ou pasta no VS Code.", {"caminho": {"type": "string"}}, ["caminho"]),
    _f("arvore_projeto", "Mostra a estrutura de pastas/arquivos de um projeto.",
       {"caminho": {"type": "string"}, "profundidade": {"type": "integer"}}, ["caminho"]),
    _f("criar_pasta", "Cria uma pasta (e subpastas).",
       {"caminho": {"type": "string", "description": "Ex: 'area de trabalho/projetos'"}}, ["caminho"]),
    _f("escrever_arquivo", "Cria um arquivo de texto, sobrescreve (com backup) ou acrescenta texto no final.",
       {"caminho": {"type": "string", "description": "Ex: 'area de trabalho/lista.txt'"},
        "conteudo": {"type": "string"},
        "modo": {"type": "string", "enum": ["criar", "sobrescrever", "acrescentar"]}}, ["caminho", "conteudo"]),
    _f("editar_arquivo", "Troca um trecho de um arquivo de texto/código por outro (leia o arquivo antes). "
       "todas=true troca todas as vezes que aparece.",
       {"caminho": {"type": "string"}, "trecho_antigo": {"type": "string"}, "trecho_novo": {"type": "string"},
        "todas": {"type": "boolean"}}, ["caminho", "trecho_antigo", "trecho_novo"]),
    _f("editar_linhas", "Troca, apaga ou insere linhas de um arquivo de texto pelo número (veja os números com "
       "ler_arquivo). novo_texto vazio apaga as linhas; para inserir antes da linha N use linha_inicio=N e linha_fim=N-1.",
       {"caminho": {"type": "string"}, "linha_inicio": {"type": "integer"}, "linha_fim": {"type": "integer"},
        "novo_texto": {"type": "string"}}, ["caminho", "linha_inicio"]),
    _f("editar_planilha", "Muda o valor de uma célula de uma planilha .xlsx (ex: celula B3, valor 10).",
       {"caminho": {"type": "string"}, "celula": {"type": "string"}, "valor": {"type": "string"},
        "aba": {"type": "string"}}, ["caminho", "celula", "valor"]),
    _f("mover_arquivo", "Move um arquivo ou pasta para outra pasta (ou outro caminho/nome). Use o caminho que a busca "
       "devolveu como origem; destino pode ser só a pasta (ex: 'documentos/projetos').",
       {"origem": {"type": "string"}, "destino": {"type": "string"}, "sobrescrever": {"type": "boolean"}},
       ["origem", "destino"]),
    _f("copiar_arquivo", "Copia um arquivo ou pasta para outra pasta (ou outro caminho/nome).",
       {"origem": {"type": "string"}, "destino": {"type": "string"}, "sobrescrever": {"type": "boolean"}},
       ["origem", "destino"]),
    _f("renomear_arquivo", "Renomeia um arquivo ou pasta (mantém a extensão se o novo nome vier sem).",
       {"caminho": {"type": "string"}, "novo_nome": {"type": "string"}}, ["caminho", "novo_nome"]),
    _f("apagar_arquivo", "Manda um arquivo ou pasta para a Lixeira (dá para recuperar). Aceita * no nome para vários "
       "(ex: 'downloads/*.tmp'). Sempre pede confirmação: fale a pergunta que ela devolver.",
       {"caminho": {"type": "string"}, "confirmado": {"type": "boolean"}}, ["caminho"]),
    _f("desfazer_arquivo", "Desfaz a última ação de arquivo (mover, copiar, renomear; apagados: abre a Lixeira).", {}, []),
    _f("procurar_pasta_no_pc", "Procura uma pasta pelo nome em todos os discos do PC (para achar o caminho antes de liberar).",
       {"nome": {"type": "string"}}, ["nome"]),
    _f("adicionar_pasta", "Dá permissão para o assistente mexer numa pasta que JÁ existe (não cria pasta: isso é criar_pasta). "
       "Exige confirmação do usuário em outra mensagem.",
       {"caminho": {"type": "string", "description": "Caminho completo, ex: C:\\Users\\Voce\\Pictures"},
        "apelido": {"type": "string", "description": "Nome curto para a pasta, ex: 'imagens'"},
        "confirmado": {"type": "boolean", "description": "true só depois que o usuário respondeu que sim"}}, ["caminho"]),
    _f("remover_pasta", "Tira uma pasta da lista de pastas liberadas.", {"apelido": {"type": "string"}}, ["apelido"]),
    _f("listar_pastas_liberadas", "Mostra quais pastas o assistente pode mexer.", {}, []),
]


# ============================================================
#  CÉREBRO (Groq)
# ============================================================
# ---------- Economia ----------
# Só manda para a IA as ferramentas que fazem sentido para o pedido.
GRUPOS = {
    "base": (None, ["salvar_memoria", "abrir_programa", "abrir_site", "buscar_na_internet"]),
    "memoria": (r"esquec|memoria|o que (voce|vc) sabe", ["esquecer_memoria"]),
    "github": (r"github|git hub|repositorio|codigo fonte|seu codigo", ["repositorio_do_orion"]),
    "navegador": (r"pesquis|google|navegador|no youtube", ["pesquisar_web"]),
    "midia": (r"volume|\bsom\b|mud[oa]\b|muta|silenci|pausa|play|pula|proxim|anterior|tecla|atalho|print|minimiz|area de trabalho|"
              r"copia|cola|aba", ["controlar_volume", "atalho"]),
    "abrir": (r"\b(abr[eaio]|abrir|abriu|execut[ae]r?|rod[ae]r? o|inici[ae]r?)\b", ["procurar_arquivo", "abrir_arquivo"]),
    "log": (r"\blog\b|o que (voce|vc) (ouviu|fez)", []),
    "janelas": (r"janela|foc|minimiz|maximiz|restaur|fech|encerr|frente|traz|digit|escrev|aberto|aberta|aba|monitor|tela|"
                r"manda|move|joga|passa|primario|principal|secundario",
                ["listar_janelas", "controlar_janela", "mover_janela_monitor", "digitar_texto"]),
    "arquivos": (r"arquiv|pasta|txt|\ble|\bler|leia|lend|cri|edit|document|download|area de trabalho|salv|lista|\.exe|\.\w{2,4}\b|codigo|main|projeto|"
                 r"mov|mova|transfer|copi|duplic|renome|nome d|planilha|celula|linha|desfaz",
                 ["procurar_arquivo", "listar_pasta", "abrir_arquivo", "ler_arquivo", "escrever_arquivo", "editar_arquivo",
                  "editar_linhas", "editar_planilha", "criar_pasta", "mover_arquivo", "copiar_arquivo", "renomear_arquivo",
                  "desfazer_arquivo"]),
    # apagar só vai para a IA quando a fala pede para apagar (nunca por engano num "abre")
    "apagar": (r"apag|delet|exclu|lixeira|jog(a|ue|ar) fora|remov", ["procurar_arquivo", "apagar_arquivo", "desfazer_arquivo"]),
    "sistema": (r"deslig|reinici|suspend|hibern|desligamento|computador|\bpc\b|maquina|resolu|monitor|\btela|"
                r"\bhz\b|hertz|frequen|tema|escuro|claro|configura|bluetooth|wi.?fi|energia|desempenho|economia|"
                r"papel de parede|wallpaper|plano de fundo|\d{3,4} ?(x|por) ?\d{3,4}|mantem|mantenha|desfaz|"
                r"luz noturna|noturn|luz azul|transparen",
                ["desligar_pc", "listar_monitores", "listar_resolucoes", "mudar_resolucao", "manter_resolucao",
                 "desfazer_resolucao", "tema_do_windows", "luz_noturna", "transparencia", "abrir_configuracao",
                 "papel_de_parede", "plano_de_energia"]),
    "pastas": (r"liber|adicion|remov.*pasta|quais pastas|que pastas|permiss|acesso|pode mexer",
               ["adicionar_pasta", "remover_pasta", "listar_pastas_liberadas", "procurar_pasta_no_pc"]),
    "scripts": (r"script|rod|execut|bloquei", ["rodar_script"]),
    "codigo": (r"codig|codar|program|script|python|java|\bpy\b|\.py|\.java|\.js|projeto|\brod|execut|compil|test|"
               r"erro|bug|funcao|classe|metodo|\bmain|vs ?code|terminal|input|print|hello|ola ?mundo|scanner",
               ["procurar_arquivo", "ler_arquivo", "escrever_arquivo", "editar_arquivo", "executar_codigo",
                "abrir_no_vscode", "arvore_projeto", "criar_pasta", "listar_pasta"]),
}
GRUPOS_ANTERIORES = set()
# ações que não precisam da IA falar depois: a resposta é montada aqui (economiza metade)
SIMPLES = {"buscar_na_internet", "repositorio_do_orion", "mover_arquivo", "copiar_arquivo", "renomear_arquivo", "apagar_arquivo", "desfazer_arquivo",
           "editar_planilha", "manter_resolucao", "desfazer_resolucao", "tema_do_windows", "luz_noturna", "transparencia", "abrir_configuracao",
           "papel_de_parede", "plano_de_energia", "desligar_pc", "mover_janela_monitor", "abrir_no_vscode", "criar_pasta", "abrir_arquivo", "abrir_programa", "abrir_site", "pesquisar_web", "controlar_volume", "atalho",
           "controlar_janela", "salvar_memoria", "esquecer_memoria", "rodar_script", "digitar_texto"}
FALHAS = ("não ", "Não ", "Erro", "inválid", "desconhecido", "só funciona", "PERGUNTE", "AINDA NÃO", "Fora das",
          "NÃO FEITO", "NÃO SALVEI")

# recursos extras (lembretes, rotinas, tela, área de transferência, clima, notícias, ditado, status do PC)
import orion_recursos as RECURSOS  # noqa: E402
FUNCOES.update(RECURSOS.FUNCOES)
FERRAMENTAS.extend(RECURSOS.FERRAMENTAS)
GRUPOS.update(RECURSOS.GRUPOS)
SIMPLES |= RECURSOS.SIMPLES

# mais recursos (agenda, listas, WhatsApp, e-mail, OBS, organizar pastas, atualização, tradutor...)
import orion_extras as EXTRAS  # noqa: E402
FUNCOES.update(EXTRAS.FUNCOES)
FERRAMENTAS.extend(EXTRAS.FERRAMENTAS)
GRUPOS.update(EXTRAS.GRUPOS)
SIMPLES |= EXTRAS.SIMPLES

# Barra de tarefas do Orion
import orion_barra as BARRA  # noqa: E402
FUNCOES["barra_de_tarefas"] = BARRA.barra_de_tarefas
FUNCOES["ajustar_barra"] = BARRA.ajustar_barra
FERRAMENTAS.append({"type": "function", "function": {
    "name": "barra_de_tarefas",
    "description": "Liga/desliga a barra de tarefas do Mintaka (troca a do Windows) e muda o estilo dela: win10, win11, "
                   "classico (com o nome das janelas), dock (dock embaixo com ampliação e barra em cima), gnome (barra em "
                   "cima com o relógio no meio e dock embaixo), kde (painel flutuante) ou minimal (só uma pílula com os ícones). "
                   "\"Ativa o estilo Dock\" = acao ligar, estilo dock.",
    "parameters": {"type": "object", "properties": {
        "acao": {"type": "string", "enum": ["ligar", "desligar"]},
        "estilo": {"type": "string", "enum": ["", "win10", "win11", "classico", "dock", "gnome", "kde", "minimal"]}}, "required": ["acao"]}}})
FERRAMENTAS.append(_f(
    "ajustar_barra", "Muda UMA opção da barra de tarefas/dock do Mintaka. Sem opcao, lista as opções e valores atuais "
    "(use isso se não souber o nome). Exemplos: opacidade (0-255 ou '80%'), altura, tamanho_icone, flutuante, "
    "posicao (baixo/cima), alinhamento (esquerda/centro), efeito_vidro, mostrar_segundos, cor_fundo (#rrggbb), "
    "mac_ampliar, mac_ampliacao (1.2-2.2), dock_ocultar, topo_altura, topo_mostrar_app.",
    {"opcao": {"type": "string"}, "valor": {"type": "string"}}, []))
GRUPOS["barra"] = (r"barra|taskbar|dock|estilo|\bmac\b|macos|iniciar|relogio|opacidade|transparen|flutuante|"
                   r"amplia|icones?", ["barra_de_tarefas", "ajustar_barra"])
SIMPLES |= {"barra_de_tarefas", "ajustar_barra"}


def configuracao_do_orion(opcao="", valor=""):
    """Muda uma configuração do próprio Orion (a mesma da tela de Configurações). Sem opção: lista as atuais."""
    if not opcao:
        return "Dados para você consultar (não leia em voz alta): configurações atuais: " + ", ".join(f"{k}={getattr(config, k, '')!r}" for k in config.EDITAVEIS_VOZ)
    k = opcao.strip().upper().replace(" ", "_")
    if k not in config.EDITAVEIS_VOZ:
        return f"Nome de opção desconhecido: {opcao}. Opções: {', '.join(config.EDITAVEIS_VOZ)}"
    try:
        v = BARRA._converter(getattr(config, k, ""), valor)
    except (ValueError, TypeError) as e:
        return f"Valor inválido para {k}: {valor} ({e})."
    config.salvar(**{k: v})
    reinicia = k in ("TEMA", "VISUAL", "ORB_CENTRAL", "TAMANHO_CENTRAL", "TAMANHO_BOLINHA", "ATALHO_CHAMAR")
    return f"Pronto: {k} = {v!r}." + (" Vale por completo depois de reiniciar o Mintaka." if reinicia else "")


PAGINAS_CONFIG = {"plugin": "plugins", "geral": "geral", "voz": "voz", "audio": "voz", "escuta": "escuta", "ativacao": "escuta",
                  "aparencia": "aparencia", "tema": "aparencia", "integracoes": "integracoes", "pastas": "pastas",
                  "barra": "barra", "dock": "barra", "chaves": "chaves", "api": "chaves", "sobre": "sobre"}


def abrir_configuracoes_do_orion(pagina=""):
    """Abre a janela de Configurações do Orion (opcionalmente numa página)."""
    texto = _normalizar(pagina or "")
    chave = next((v for k, v in PAGINAS_CONFIG.items() if k in texto), "")
    pedido = Path(__file__).resolve().parent.parent / "dados" / "abrir_config.pedido"
    try:
        pedido.write_text(chave or "1", encoding="utf-8")
    except OSError as e:
        return f"Erro ao abrir as configurações: {e}"
    return "Abrindo as configurações."


FUNCOES["abrir_configuracoes_do_orion"] = abrir_configuracoes_do_orion
FERRAMENTAS.append(_f(
    "abrir_configuracoes_do_orion", "Abre a janela de Configurações do PRÓPRIO Mintaka (não as do Windows). "
    "pagina opcional: geral, voz, escuta, aparencia, integracoes, pastas, barra, plugins, chaves, sobre.",
    {"pagina": {"type": "string"}}, []))
SIMPLES.add("abrir_configuracoes_do_orion")

# Plugins: temas da barra (dados) e ferramentas de voz extras (plugins com código, só se ligados)
import orion_plugins as PLUGINS  # noqa: E402


def tema_da_barra(nome=""):
    """Aplica um tema da barra vindo dos plugins (sem nome: lista os temas)."""
    temas = [t for _, t in PLUGINS.temas_barra()]
    if not temas:
        return "Nenhum tema da barra instalado (veja Configurações > Plugins)."
    if not nome:
        return "Temas da barra: " + ", ".join(f"{t['nome']} ({t.get('estilo', '')})" for t in temas) + "."
    alvo = _normalizar(nome)
    achado = next((t for t in temas if _normalizar(t["nome"]) == alvo), None) or \
        next((t for t in temas if alvo in _normalizar(t["nome"]) or _normalizar(t["nome"]) in alvo), None)
    if not achado:
        return f"Tema desconhecido: {nome}. Temas: " + ", ".join(t["nome"] for t in temas) + "."
    return PLUGINS.aplicar_tema_barra(achado)


FUNCOES["tema_da_barra"] = tema_da_barra
FERRAMENTAS.append(_f(
    "tema_da_barra", "Aplica um TEMA de cores na barra de tarefas do Mintaka (temas vêm dos plugins: Grafite, Aurora, "
    "Areia, Mica, Meia-noite, Ametista, Clássico azul, Floresta, Brasa...). Sem nome, lista os temas.",
    {"nome": {"type": "string"}}, []))
GRUPOS["barra"][1].append("tema_da_barra")
SIMPLES.add("tema_da_barra")


def abrir_programa_de_plugin(nome="", arquivo=""):
    """Abre o programa de um plugin ligado (ex.: Orion Viewer), opcionalmente com um arquivo."""
    progs = PLUGINS.apps()
    if not progs:
        return "Nenhum plugin com programa está instalado e ligado (veja Configurações > Plugins > Loja)."
    alvo = _normalizar(nome or "")
    p = next((p for p, _ in progs if alvo and (alvo in _normalizar(p["nome"]) or _normalizar(p["nome"]) in alvo)),
             progs[0][0] if len(progs) == 1 else None)
    if p is None:
        return "Qual programa? Instalados: " + ", ".join(p["nome"] for p, _ in progs) + "."
    return PLUGINS.abrir_app(p["id"], arquivo or None) or f"Abrindo o {p['nome']}."


FUNCOES["abrir_programa_de_plugin"] = abrir_programa_de_plugin
FERRAMENTAS.append(_f(
    "abrir_programa_de_plugin", "Abre um PROGRAMA que veio de um plugin do Mintaka (ex.: Mintaka Viewer, o visualizador "
    "de imagens), opcionalmente já com um arquivo (caminho completo).",
    {"nome": {"type": "string"}, "arquivo": {"type": "string"}}, []))
GRUPOS["apps_plugins"] = (r"viewer|visualiz|imagem|imagens|foto|programa d[oe] plugin",
                          ["abrir_programa_de_plugin"])
SIMPLES.add("abrir_programa_de_plugin")
PLUGINS.carregar_python(FUNCOES, FERRAMENTAS, GRUPOS, SIMPLES)
try:
    PLUGINS.sincronizar_barra()   # opções da barra dos plugins ligados (ex.: Monitor do sistema)
except Exception:
    pass
FUNCOES["configuracao_do_orion"] = configuracao_do_orion
FERRAMENTAS.append(_f(
    "configuracao_do_orion", "Muda UMA configuração do próprio Mintaka (assistente): SEU_NOME, NOME_ASSISTENTE, VOZ, "
    "VELOCIDADE_VOZ ('+20%'), MODO_CONVERSA, CONVERSA_SEGUNDOS, MOSTRAR_LEGENDA, TAMANHO_BOLINHA (0.8-1.3), "
    "TEMA (gelo_dourado|nebulosa|neon|supernova), VISUAL (galaxia|leve), SONS, VOLUME_SONS (0-100), "
    "PERSONALIDADE, AVISOS, LER_NOTIFICACOES, ORB_CENTRAL, TAMANHO_CENTRAL, CIDADE, SENSIBILIDADE... "
    "Sem opcao, lista os valores atuais (só para consulta). Para só ABRIR a tela de configurações use "
    "abrir_configuracoes_do_orion. Para a barra de tarefas use ajustar_barra/barra_de_tarefas.",
    {"opcao": {"type": "string"}, "valor": {"type": "string"}}, []))
GRUPOS["config_orion"] = (r"configura|plugin|config\b|opcao|opcoes|ajust|tema|legenda|bolinha|orb|volume dos sons|"
                          r"efeitos sonoros|visual|seu nome|meu nome|sensibilidade|modo conversa",
                          ["configuracao_do_orion", "abrir_configuracoes_do_orion"])
SIMPLES.add("configuracao_do_orion")
REGRAS_GRUPO_EXTRA = {}


def _ferramentas_para(texto):
    norm = _normalizar(texto)
    norm += " " + COMANDOS.arrumar(norm)       # "silencie" também conta como "muta", "pule" como "pula"...
    grupos = {"base"}
    for g, (padrao, _) in GRUPOS.items():
        if padrao and re.search(padrao, norm):
            grupos.add(g)
    if grupos == {"base"} or len(texto.split()) <= 4:
        grupos |= GRUPOS_ANTERIORES
    if PENDENTE_PC or PENDENTE_CFG or REVERTER:
        grupos.add("sistema")
    if PENDENTE:
        grupos.add("pastas")
    nomes = {n for g in grupos for n in GRUPOS[g][1]}
    return [f for f in FERRAMENTAS if f["function"]["name"] in nomes], grupos


def _registrar(texto, resposta):
    global historico
    historico.append({"role": "user", "content": texto})
    historico.append({"role": "assistant", "content": resposta})
    historico = historico[-config.TAMANHO_HISTORICO:]
    salvar_json(ARQ_HISTORICO, historico)


def comando_local(texto):
    """Comandos comuns resolvidos aqui mesmo, sem gastar nada da API."""
    cru = " ".join(_normalizar(texto).split())
    t = re.sub(r"\s+", " ", re.sub(r"\b(por favor|pra mim|para mim|ai)\b", "", cru)).strip()
    if esperando_resposta():
        resposta = _resposta_confirmacao(t)
        if resposta:
            return resposta
    elif re.fullmatch(SIM, t) or re.fullmatch(NAO, t) or t in ("e", "ah", "hum", "uhum", "hmm", "ok obrigado", "certo",
                                                               "entendi", "legal", "show", "ta", "massa", "otimo"):
        ultima = next((m.get("content") or "" for m in reversed(historico) if m.get("role") == "assistant"), "")
        # a IA às vezes fecha a pergunta com um "(responda sim para confirmar)" ou um emoji depois do "?"
        fim = re.sub(r"(\s*\([^()]*\))+\s*$", "", ultima.rstrip())
        fim = re.sub(r"[^\w?]+$", "", fim)
        if not fim.endswith("?"):        # ele não perguntou nada: é só um "sim" solto (ou o som do jogo)
            log("sim/não solto, sem pergunta pendente: ignorado")
            return "IGNORAR"
    t = COMANDOS.arrumar(cru)            # "você pode abrir o X pra mim" -> "abre o x"
    if re.search(r"\b(seu|teu|do orion|do mintaka|o seu|o teu)\b.*\b(repositorio|github|git hub|codigo fonte|codigo)\b"
                 r"|\b(repositorio|github|git hub)\b.*\b(seu|teu|do orion|do mintaka)\b", t):
        return repositorio_do_orion(abrir=bool(re.match(r"(abre|abrir|abra|mostra|me mostra|entra)", t)))
    m = re.fullmatch(r"(liga|ligar|ativa|ativar|acende|desliga|desligar|desativa|desativar|tira|apaga)( a)? "
                     r"(luz noturna|luz azul|filtro de luz azul|modo noturno)", t)
    if m:
        return luz_noturna(not m.group(1).startswith(("desl", "desa", "tira", "apaga")))
    m = re.fullmatch(r"(liga|ligar|ativa|ativar|coloca|poe|muda pro|muda para o|deixa)( o)? (tema|modo) (escuro|claro)", t)
    if m:
        return tema_do_windows(m.group(4))
    extra = RECURSOS.comando_local(t, texto) or EXTRAS.comando_local(t, texto)
    if extra:
        return extra
    # "manda o discord pro outro monitor", "passa isso pro monitor principal", "joga pra tela da esquerda"
    m = re.fullmatch(r"(?:manda|mande|move|mova|passa|passe|joga|jogue|coloca|coloque|leva|leve|bota|transfere)"
                     r"(?: (.+?))? (?:pro|pra|para o|para a|para|pro lado|no|na|ao) ((?:outro |segundo |primeiro |terceiro )?"
                     r"(?:monitor|tela)(?: (?:principal|primario|secundario|da esquerda|da direita|\d|um|dois|tres))?"
                     r"|(?:monitor|tela) \w+|(?:outro|segundo|primeiro) (?:monitor|tela))", t)
    if m:
        janela = (m.group(1) or "atual").strip()
        if re.fullmatch(r"(isso|isto|essa|esta|essa janela|esta janela|a janela|janela|ela|ele|aqui)", janela):
            janela = "atual"
        return mover_janela_monitor(janela, m.group(2))
    direto = COMANDOS.local(t, texto)
    if direto:
        return direto
    if re.fullmatch(r"(pausa|pausar|pause|despausa|continua|da play|play)( a| o)?( musica| video| midia)?", t):
        return atalho("pausar_continuar_midia")
    if re.fullmatch(r"(proxima|pula|pular|passa)( a)?( musica| faixa)?|proxima", t):
        return atalho("proxima_midia")
    if re.fullmatch(r"(volta|voltar)( a)?( musica| faixa)|musica anterior", t):
        return atalho("midia_anterior")
    if re.fullmatch(r"(minimiza|minimizar) tudo|(mostra|mostrar) a area de trabalho", t):
        return atalho("minimizar_tudo")
    if re.search(r"\b(cancela|cancelar|cancele|para|parar|aborta|nao)\b.*\b(deslig|reinici)", t):
        return desligar_pc("cancelar")
    if re.fullmatch(r"que horas? (sao|e)|(me )?(fala|diz) a hora", t):
        return datetime.datetime.now().strftime("São %H:%M.")
    if re.fullmatch(r"que dia (e|eh) hoje|qual a data( de hoje)?", t):
        dias = ["segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo"]
        h = datetime.date.today()
        return f"Hoje é {dias[h.weekday()]}, {h.day:02d}/{h.month:02d}."
    return None


def _argumentos_validos(funcao, argstr):
    """Usa só os argumentos que a função conhece (a IA às vezes inventa, ex: {"": {}})."""
    import inspect
    try:
        args = json.loads(argstr or "{}")
    except Exception:
        args = {}
    if not isinstance(args, dict):
        return {}
    aceitos = inspect.signature(funcao).parameters
    return {k: v for k, v in args.items() if k in aceitos}


# Jeitos que o Whisper escreve "Claude" (ele ouve "clóud")
_CLAUDE_ERRADO = r"(?:cloud|cloude|clouds|claud|claudi|claudy|clode|clod|clóude|clóudi|clawd|claudio|cláudio)"


def _corrigir_transcricao(texto):
    """Conserta nomes que o Whisper costuma errar (só quando o contexto deixa claro)."""
    texto = re.sub(rf"\b{_CLAUDE_ERRADO}(\s+code)\b", lambda m: "Claude" + m.group(1).replace("c", "C", 1), texto,
                   flags=re.I)
    texto = re.sub(rf"\b(pro|pra|para o|ao|no|o|com o|abre o|abrir o|abra o|chama o|usa o|usar o)\s+{_CLAUDE_ERRADO}\b",
                   lambda m: m.group(1) + " Claude", texto, flags=re.I)
    return re.sub(r"\bqualquer ?(?:o )?c?lima\b|\bqual ?quer ?ima\b", "Qual o clima", texto, flags=re.I)


PODE_IGNORAR = True     # False no primeiro comando depois de "Hey Orion" (aí a fala é com certeza com ele)


_JA_PEDIU = [0]         # quantas vezes este pedido foi até a IA (para o log)
MEXEM_EM_ARQUIVOS = {"escrever_arquivo", "criar_pasta", "mover_arquivo", "copiar_arquivo", "renomear_arquivo",
                     "organizar_pasta", "desfazer_arquivo"}


def perguntar(texto, pode_ignorar=True):
    inicio, _JA_PEDIU[0] = time.time(), 0
    try:
        resposta = _perguntar(texto, pode_ignorar)
    except Exception:
        if historico and historico[-1]["role"] == "user":
            historico.pop()                   # ficou sem resposta
        raise
    if pode_ignorar and not resposta.strip().upper().startswith("IGNORAR"):
        log(f"COMANDO: {texto}")              # no modo conversa só anota depois de saber que era com ele
    log(f"pensou em {time.time() - inicio:.2f}s ({f'{_JA_PEDIU[0]} ida(s) à IA' if _JA_PEDIU[0] else 'sem IA'})")
    if resposta and not resposta.strip().upper().startswith("IGNORAR"):
        EXTRAS.anotar_conversa(texto, resposta)
    return resposta


def _perguntar(texto, pode_ignorar=True):
    global historico, TURNO, GRUPOS_ANTERIORES, PODE_IGNORAR
    TURNO += 1
    PODE_IGNORAR = pode_ignorar
    texto = _corrigir_transcricao(texto)
    if not pode_ignorar:
        log(f"COMANDO: {texto}")
    local = comando_local(texto)
    if local:
        local = COMANDOS.pergunta_pronta(local) or local
        print("   ⚡ resolvido sem IA")
        if local != "IGNORAR":
            _registrar(texto, local)
        return local
    historico.append({"role": "user", "content": texto})
    historico = historico[-config.TAMANHO_HISTORICO:]
    ferramentas, GRUPOS_ANTERIORES = _ferramentas_para(texto)
    msgs = [{"role": "system", "content": prompt_sistema(GRUPOS_ANTERIORES)}] + [
        {"role": m["role"], "content": (m.get("content") or "")[:400]} for m in historico]
    GRUPOS_ANTERIORES = GRUPOS_ANTERIORES - {"base"}
    pesado = "codigo" in GRUPOS_ANTERIORES          # só código precisa de resposta longa (o Groq conta a reserva no limite)
    leve = not GRUPOS_ANTERIORES and len(texto) < 140

    pedidos, feitos, ja_feito = COMANDOS.quantos_pedidos(texto), 0, {}
    for _ in range(8):  # até 8 rodadas de ferramentas (código: escreve, roda, corrige...)
        _JA_PEDIU[0] += 1
        resp = chat(messages=msgs, tools=ferramentas, tool_choice="auto", temperature=0.5, _leve=leve,
                    max_tokens=config.MAX_TOKENS_RESPOSTA if pesado else (450 if leve else 800))
        m = resp["choices"][0]["message"]
        chamadas = m.get("tool_calls") or []
        if not chamadas:
            resposta = (m.get("content") or "").strip() or "Feito."
            if ja_feito and resposta.upper().startswith("IGNORAR"):
                resposta = " ".join(dict.fromkeys(ja_feito.values()))
            if pode_ignorar and resposta.upper().startswith("IGNORAR"):
                historico.pop()               # não era com ele: não guarda nem manda de contexto depois
                return resposta
            if not pode_ignorar and resposta.upper().startswith("IGNORAR"):
                resposta = "Não entendi direito, pode repetir?"
            historico.append({"role": "assistant", "content": resposta})
            salvar_json(ARQ_HISTORICO, historico)
            return resposta

        msgs.append({"role": "assistant", "content": m.get("content") or "", "tool_calls": chamadas})
        resultados = []
        for tc in chamadas:
            nome, argstr = tc["function"]["name"], tc["function"].get("arguments") or "{}"
            if (nome, argstr) in ja_feito and nome in SIMPLES:
                resultado, repetiu = ja_feito[nome, argstr], True      # a IA pediu a mesma ação de novo: não repete
            else:
                repetiu = False
                try:
                    resultado = FUNCOES[nome](**_argumentos_validos(FUNCOES[nome], argstr))
                except Exception as e:
                    resultado = f"Erro: {e}"
                if nome in MEXEM_EM_ARQUIVOS:
                    INDICE.esquecer()
                feitos += 1
            print(f"   ⚙ {nome}({argstr}) -> {resultado}")
            log(f"ferramenta {nome}({argstr}) -> {resultado}")
            msgs.append({"role": "tool", "tool_call_id": tc["id"], "content": str(resultado)})
            resultados.append((nome, str(resultado)))
            ja_feito[nome, argstr] = str(resultado)
        # pediu confirmação: a pergunta já vem pronta, não precisa da IA só para repetir
        pergunta = next((p for p in (COMANDOS.pergunta_pronta(r) for _, r in resultados) if p), None)
        # se foram só ações simples e deram certo, responde aqui sem chamar a IA de novo
        # (a não ser que ele tenha pedido mais coisas na mesma frase: "abre o X e aumenta o volume")
        simples = all(n in SIMPLES and not any(f in r for f in FALHAS) for n, r in resultados)
        if pergunta or (simples and (feitos >= pedidos or repetiu)):
            resposta = pergunta or " ".join(dict.fromkeys(ja_feito.values()))
            historico.append({"role": "assistant", "content": resposta})
            salvar_json(ARQ_HISTORICO, historico)
            return resposta
    return "Me enrolei aqui, pode repetir?"


# ============================================================
#  OUVIDO (microfone + Whisper)
# ============================================================
TAXA = 16000
BLOCO = int(TAXA * 0.1)  # 100 ms


def _volume(dados):
    """Volume (RMS) de um bloco do microfone. Roda 10x por segundo, então tem que ser leve."""
    a = array.array("h", bytes(dados))
    if not a:
        return 0.0
    soma = math.sumprod(a, a) if hasattr(math, "sumprod") else sum(x * x for x in a)   # sumprod: Python 3.12+
    return math.sqrt(soma / len(a))


def calibrar_ruido():
    import sounddevice as sd
    print("Calibrando microfone (fique em silêncio 1 segundo)...")
    vols = []
    with sd.RawInputStream(samplerate=TAXA, channels=1, dtype="int16", blocksize=BLOCO) as s:
        for _ in range(10):
            dados, _ = s.read(BLOCO)
            vols.append(_volume(dados))
    return max(sum(vols) / len(vols) * 3, 300)


FALANDO = threading.Event()   # ligado enquanto o Jarvis está falando
TRAVA = threading.Lock()


def gravar(limiar, espera=8):
    """Espera você começar a falar e grava até ficar em silêncio.
    espera=None -> espera para sempre (modo palavra de ativação)."""
    import sounddevice as sd
    blocos, falando, silencio, inicio = [], False, 0.0, time.time()
    with sd.RawInputStream(samplerate=TAXA, channels=1, dtype="int16", blocksize=BLOCO) as s:
        while True:
            dados, _ = s.read(BLOCO)
            dados = bytes(dados)
            if FALANDO.is_set():  # não escuta a própria voz
                blocos, falando, silencio = [], False, 0.0
                continue
            if _volume(dados) > limiar:
                falando, silencio = True, 0.0
            elif falando:
                silencio += 0.1
            if falando:
                blocos.append(dados)
                if silencio >= config.SILENCIO_PARA_PARAR or len(blocos) * 0.1 > config.TEMPO_MAXIMO_FALA:
                    break
            elif espera is not None and time.time() - inicio > espera:
                return None  # ninguém falou
    if len(blocos) * 0.1 < 0.6:
        return None  # barulho curto (clique, tosse...)
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(TAXA)
        w.writeframes(b"".join(blocos))
    return buf.getvalue()


def _para_wav(blocos):
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(TAXA)
        w.writeframes(b"".join(blocos))
    return buf.getvalue()


URL_MODELO_VOSK = "https://alphacephei.com/vosk/models/vosk-model-small-pt-0.3.zip"


class Porteiro:
    """Detector LOCAL do "Hey Orion" (Vosk, offline, ~2% de CPU).
    Só as falas em que ele ouve "Orion" vão para a internet (Whisper). O resto nem sai do PC:
    não forma fila, não gasta a cota grátis e não atrasa a chamada."""

    def __init__(self):
        self.modelo = None
        self.gramatica = None
        self.status = "desligado"
        self.pasta = DADOS / "vosk-pt"
        threading.Thread(target=self._preparar, daemon=True).start()

    @property
    def pronto(self):
        return self.modelo is not None and self.gramatica is not None

    def _preparar(self):
        try:
            import vosk
        except Exception:
            self.status = "indisponível (pacote vosk não instalado)"
            log("detector local: pacote vosk não instalado, usando só a internet")
            return
        try:
            vosk.SetLogLevel(-1)
            raiz = self._modelo_completo()
            if raiz is None:
                self.status = "baixando modelo de voz (31 MB)…"
                log("detector local: baixando modelo de voz em português (só na primeira vez)")
                self._baixar()
                raiz = self._modelo_completo()
                if raiz is None:
                    raise RuntimeError("modelo baixado está incompleto")
            self.modelo = vosk.Model(str(raiz))
            self.vosk = vosk
            self.montar_gramatica()
        except Exception as e:
            self.modelo = None
            self.status = "indisponível (erro)"
            log(f"detector local indisponível: {e!r}")

    # "Mintaka" não existe no vocabulário do detector: ele procura estas sequências, que têm o mesmo som
    SOM_MINTAKA = ("mim taca", "minta cá", "minta ca", "mim tá cá", "min taca")
    # palavras comuns parecidas, para ele ter o que escolher quando NÃO é o nome (também reduz os falsos "Orion")
    ISCAS = ("minta", "minha", "minha taça", "minha tia", "menta", "mina", "me", "me taca", "me ataca", "cá", "cara", "a",
             "isso", "que", "não", "vinte", "minha placa", "minha taxa", "eu", "você", "gente", "para", "para mim", "mano",
             "em", "indica", "tá", "mim")

    ARQUIVOS_MODELO = ("final.mdl", "Gr.fst", "HCLr.fst", "ivector/final.ie")

    def _modelo_completo(self):
        """Pasta do modelo se ele estiver inteiro; None se faltar algo (download interrompido)."""
        for raiz in [self.pasta, *self.pasta.glob("*")] if self.pasta.exists() else []:
            if raiz.is_dir() and all((raiz / a).is_file() and (raiz / a).stat().st_size > 0
                                     for a in self.ARQUIVOS_MODELO):
                return raiz
        return None

    def _baixar(self):
        """Baixa e extrai numa pasta temporária; só troca quando terminou tudo."""
        import shutil
        import zipfile
        parcial = DADOS / "vosk-pt.zip.part"
        temporaria = DADOS / "vosk-pt.tmp"
        shutil.rmtree(temporaria, ignore_errors=True)
        with urllib.request.urlopen(URL_MODELO_VOSK, timeout=60) as r, open(parcial, "wb") as f:
            shutil.copyfileobj(r, f)
        with zipfile.ZipFile(parcial) as z:
            z.extractall(temporaria)
        shutil.rmtree(self.pasta, ignore_errors=True)
        os.replace(temporaria, self.pasta)
        parcial.unlink(missing_ok=True)

    def _conhece(self, palavra):
        try:
            return self.vosk._c.vosk_model_find_word(self.modelo._handle, palavra.encode("utf-8")) >= 0
        except Exception:
            return False

    def montar_gramatica(self):
        """Lista de frases que ele procura (chamada de novo se você mudar o nome do assistente)."""
        if self.modelo is None:
            return
        nomes = [n for n in dict.fromkeys(["orion", _normalizar(config.NOME_ASSISTENTE).strip()]) if n and self._conhece(n)]
        if not nomes:
            self.gramatica = None
            self.status = f"indisponível (o detector não conhece o nome {config.NOME_ASSISTENTE})"
            return
        prefixos = [p for p in ("ei", "rei", "hei", "oi", "e") if self._conhece(p)]
        frases = [f"{p} {n}" for p in prefixos for n in nomes] + nomes
        frases += [f"{p} {n}" for p in prefixos for n in self.SOM_MINTAKA] + [*self.SOM_MINTAKA, *self.ISCAS, "[unk]"]
        self.nomes, self.prefixos = nomes, prefixos
        self.gramatica = json.dumps(frases, ensure_ascii=False)      # o Vosk não entende \\u00e1 no lugar do á
        self.status = "ativo"
        log(f"detector local ativo ({', '.join(nomes)}, mintaka)")

    def reconhecedor(self):
        return self.vosk.KaldiRecognizer(self.modelo, TAXA, self.gramatica) if self.pronto else None

    def ouviu_mintaka(self, texto_local):
        return any(f" {som} " in f" {texto_local or ''} " for som in self.SOM_MINTAKA)

    def nivel(self, texto_local):
        """'forte' = ouviu "ei/rei/oi Orion"; 'fraco' = só "Orion" ou o som de "Mintaka" (o Whisper precisa confirmar);
        None = não chamou."""
        if texto_local is None:
            return None
        palavras = texto_local.split()
        for i, p in enumerate(palavras):
            if p in self.nomes:
                # "e Orion" é fraco: pode ser "e o rio". Forte só com ei/rei/hei/oi.
                return "forte" if i > 0 and palavras[i - 1] in ("ei", "rei", "hei", "oi") else "fraco"
        return "fraco" if self.ouviu_mintaka(texto_local) else None


PORTEIRO = None   # criado pelo app (orion_app) ao iniciar


class Fala:
    """Uma frase gravada: o áudio, quando terminou e o que o detector local ouviu."""
    __slots__ = ("wav", "fim", "local")

    def __init__(self, wav, local):
        self.wav, self.fim, self.local = wav, time.time(), local


class Ouvido:
    """Fica gravando o tempo todo numa thread separada e entrega cada frase falada numa fila.
    Assim nada se perde enquanto ele transcreve ou pensa."""

    def __init__(self):
        self.fila = queue.Queue()
        self.ruido = None
        self.nivel = 0.0       # volume atual do microfone
        self.gravando = False  # True enquanto você está falando
        threading.Thread(target=self._rodar, daemon=True).start()

    def _rodar(self):
        import sounddevice as sd
        while True:
            try:
                with sd.RawInputStream(samplerate=TAXA, channels=1, dtype="int16", blocksize=BLOCO) as s:
                    self._escutar(s)
            except Exception as e:
                print(f"   [microfone] {e} — tentando de novo...")
                time.sleep(2)

    def _escutar(self, s):
        antes = deque(maxlen=4)            # 0,4 s antes da fala (não corta o "Hey")
        blocos, gravando, silencio = [], False, 0.0
        calib = []
        rec = None
        pico, parcial, parcial_t = 0.0, "", 0.0
        while True:
            dados = bytes(s.read(BLOCO)[0])
            if FALANDO.is_set():           # não escuta a própria voz
                blocos, gravando, silencio, rec = [], False, 0.0, None
                self.gravando = False
                antes.clear()
                continue
            v = _volume(dados)
            self.nivel = v
            self.gravando = gravando
            if self.ruido is None:         # calibra no primeiro 1 s
                calib.append(v)
                if len(calib) >= 10:
                    self.ruido = sum(calib) / len(calib)
                continue
            limiar = max(self.ruido * config.SENSIBILIDADE, config.VOLUME_MINIMO)
            if not gravando:
                if v > limiar:
                    gravando, silencio = True, 0.0
                    pico, parcial, parcial_t = v, "", time.time()
                    blocos = list(antes) + [dados]
                    rec = PORTEIRO.reconhecedor() if PORTEIRO else None
                    if rec:
                        for b in blocos:
                            rec.AcceptWaveform(b)
                else:
                    self.ruido = self.ruido * 0.97 + v * 0.03   # se adapta ao barulho do ambiente
                    antes.append(dados)
            else:
                blocos.append(dados)
                # fim da fala: o volume caiu bem em relação à SUA voz (funciona mesmo com ventilador, música
                # ou jogo ao fundo, que antes nunca deixavam ficar "em silêncio")
                if v > pico:
                    pico = v
                else:
                    pico = max(pico * 0.985, limiar)          # o pico vai baixando devagar
                quieto = v <= max(limiar * 0.6, pico * 0.22)
                silencio = silencio + 0.1 if quieto else 0.0
                if rec:
                    # e pelas palavras: se nenhuma palavra nova chega há um tempo, você terminou
                    if rec.AcceptWaveform(dados):
                        parcial_t = time.time()
                    else:
                        try:
                            p = json.loads(rec.PartialResult()).get("partial", "")
                        except Exception:
                            p = parcial
                        if p != parcial:
                            parcial, parcial_t = p, time.time()
                            if PORTEIRO.nivel(p):              # chamou: já deixa as conexões abertas
                                aquecer()
                parou_palavras = rec is not None and parcial and time.time() - parcial_t > 1.4 and len(blocos) > 12
                if silencio >= config.SILENCIO_PARA_PARAR or parou_palavras or len(blocos) * 0.1 > config.TEMPO_MAXIMO_FALA:
                    duracao = len(blocos) * 0.1 - silencio
                    if duracao >= 0.4:
                        local = None
                        if rec:
                            try:
                                local = json.loads(rec.FinalResult()).get("text", "")
                            except Exception:
                                local = None
                        self.fila.put(Fala(_para_wav(blocos), local))
                    rec = None
                    blocos, gravando, silencio = [], False, 0.0
                    antes.clear()

    def proxima_fala(self, espera=None):
        try:
            return self.fila.get(timeout=espera)
        except queue.Empty:
            return None

    def proxima(self, espera=None):
        fala = self.proxima_fala(espera)
        return fala.wav if fala else None

    def limpar(self):
        """Joga fora o que ficou na fila (evita reabrir várias vezes com chamadas antigas)."""
        try:
            while True:
                self.fila.get_nowait()
        except queue.Empty:
            pass


def bip(freq=1100, ms=110):
    """Bip rápido avisando que ele está ouvindo (bem mais rápido que falar 'Pois não?')."""
    FALANDO.set()
    try:
        import winsound
        winsound.Beep(freq, ms)
    except Exception:
        print("\a", end="", flush=True)
    finally:
        time.sleep(0.08)
        FALANDO.clear()


ALUCINACOES = ("obrigado", "obrigada", "legendas pela comunidade", "amara.org", "inscreva-se",
               "tchau", "valeu", "e ai", "ate a proxima", "legenda", "transcricao", "...", "musica")


IDIOMA_OUVIDO = ["portuguese"]   # idioma da última fala (o modo tradutor usa)


DICA_MINTAKA = "Ei, Mintaka. Ei, Orion."


def transcrever(wav, forcar=False, idioma="pt", dica=""):
    """idioma=None: o Whisper descobre o idioma sozinho (modo tradutor).
    dica: como se escrevem os nomes próprios da fala (só usar quando o detector local já ouviu o nome)."""
    limite = uuid.uuid4().hex
    partes = []
    campos = [("model", config.MODELO_VOZ), ("response_format", "verbose_json"), ("temperature", "0")]
    if idioma:
        campos.append(("language", idioma))
    if dica:
        campos.append(("prompt", dica))
    for nome, valor in campos:
        partes.append(f'--{limite}\r\nContent-Disposition: form-data; name="{nome}"\r\n\r\n{valor}\r\n'.encode())
    partes.append(f'--{limite}\r\nContent-Disposition: form-data; name="file"; filename="fala.wav"\r\n'
                  f'Content-Type: audio/wav\r\n\r\n'.encode() + wav + b"\r\n")
    partes.append(f"--{limite}--\r\n".encode())
    inicio = time.time()
    r = _requisicao("/audio/transcriptions", b"".join(partes), f"multipart/form-data; boundary={limite}")
    demora = time.time() - inicio
    texto = (r.get("text") or "").strip()
    IDIOMA_OUVIDO[0] = (r.get("language") or ("portuguese" if idioma == "pt" else "")).lower()
    # descarta quando o próprio Whisper acha que não tinha fala (barulho, música, respiração)
    segs = r.get("segments") or []
    if segs:
        sem_fala = sum(s.get("no_speech_prob", 0) for s in segs) / len(segs)
        confianca = sum(s.get("avg_logprob", 0) for s in segs) / len(segs)
        curto = " ".join(_normalizar(texto).split())
        curta_esperada = esperando_resposta() and (re.fullmatch(SIM, curto) or re.fullmatch(NAO, curto))
        if (sem_fala > 0.5 or confianca < -1.0) and separar_comando(texto) is None and not forcar and not curta_esperada:
            log(f"descartado (ruído, sem_fala={sem_fala:.2f}, conf={confianca:.2f})")
            return ""
    norm = _normalizar(texto).strip()
    palavras = norm.split()
    if dica and palavras == _normalizar(dica).split():      # só repetiu a dica: não tinha fala de verdade
        log("descartado (o Whisper repetiu a dica)")
        return ""
    so_nomes = palavras and all(_e_nome(p) for p in palavras)   # "Orion. Orion. Orion."
    if not norm or ((norm in ALUCINACOES or so_nomes) and not forcar):
        log("descartado (alucinação comum)")
        return ""
    if demora > 1.5:
        log(f"transcrição demorou {demora:.1f}s")
    return texto


# ============================================================
#  VOZ (edge-tts)
# ============================================================
def _tocar_mp3(arq, ao_comecar=None):
    """Toca mp3 usando o próprio Windows (sem pygame). ao_comecar(duração) é chamado na hora que o som sai."""
    import ctypes
    mci = ctypes.windll.winmm.mciSendStringW
    mci("close jarvisvoz", None, 0, 0)
    if mci(f'open "{arq}" type mpegvideo alias jarvisvoz', None, 0, 0) != 0:
        raise RuntimeError("não consegui abrir o áudio")
    if ao_comecar:
        dur = 0.0
        try:
            buf = ctypes.create_unicode_buffer(32)
            mci("set jarvisvoz time format milliseconds", None, 0, 0)
            if mci("status jarvisvoz length", buf, 32, 0) == 0:
                dur = int(buf.value or 0) / 1000
        except Exception:
            pass
        ao_comecar(dur)
    erro = mci("play jarvisvoz wait", None, 0, 0)
    mci("close jarvisvoz", None, 0, 0)
    if erro != 0:
        raise RuntimeError(f"erro ao tocar áudio ({erro})")


def _falar_windows(texto):
    """Plano B: voz nativa do Windows (se o edge-tts não estiver instalado)."""
    cmd = ("Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; "
           "$v = $s.GetInstalledVoices() | Where-Object { $_.VoiceInfo.Culture.Name -eq 'pt-BR' } | Select-Object -First 1; "
           "if ($v) { $s.SelectVoice($v.VoiceInfo.Name) }; $s.Speak($env:JARVIS_TEXTO)")
    subprocess.run(["powershell", "-NoProfile", "-Command", cmd],
                   env={**os.environ, "JARVIS_TEXTO": texto},
                   creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))


_TRAVA_VOZ = threading.Lock()


def falar(texto):
    with _TRAVA_VOZ:                 # uma fala de cada vez (ex: "Testar voz" enquanto ele responde)
        FALANDO.set()
        try:
            _falar(texto)
        finally:
            time.sleep(0.3)
            FALANDO.clear()
            if REVERTER.get("armar"):            # acabou de avisar da resolução nova: agora conta os 15 s
                REVERTER["armar"] = False
                _armar_reversao(ESPERA_MANTER)


def _pedacos_fala(texto):
    """Divide em pedaços: o 1º é curtinho (para começar a falar rápido), os outros juntam frases."""
    frases = [f.strip() for f in re.split(r"(?<=[.!?…:;])\s+|\n+", texto) if f.strip()]
    pedacos, atual = [], ""
    for f in frases:
        if not pedacos and not atual:
            if len(f) > 100:                                # 1ª frase longa: corta numa vírgula
                corte = f.find(", ", 25, 100)
                if corte > 0:
                    pedacos.append(f[:corte + 1])
                    f = f[corte + 2:]
                else:
                    pedacos.append(f)
                    continue
            else:
                pedacos.append(f)
                continue
        if atual and len(atual) + len(f) > 260:
            pedacos.append(atual)
            atual = f
        else:
            atual = (atual + " " + f).strip()
    if atual:
        pedacos.append(atual)
    return pedacos or [texto]


def _sintetizar(texto, arq):
    """Gera o mp3 e devolve também quando cada palavra começa/termina (para a animação seguir a voz)."""
    audio, palavras = VOZ_RAPIDA.sintetizar(texto, VOZ_TEMP.get("voz") or config.VOZ, config.VELOCIDADE_VOZ)
    if not audio:
        raise RuntimeError("o servidor de voz não mandou áudio")
    Path(arq).write_bytes(audio)
    return arq, palavras


VOZ_TEMP = {}       # {"voz": "en-US-..."} enquanto o modo tradutor fala em outro idioma
VOZ_AGORA = {}      # o que está sendo falado agora (a animação lê daqui)


def _posicoes_palavras(pedaco, palavras):
    """Onde cada palavra termina dentro do texto do pedaço (para a legenda acender no lugar certo)."""
    fins, cursor, baixo = [], 0, pedaco.lower()
    for _ini, _dur, txt in palavras:
        achou = baixo.find((txt or "").lower(), cursor) if txt else -1
        if achou >= 0 and achou - cursor < 40:
            cursor = achou + len(txt)
        else:
            cursor = min(len(pedaco), cursor + len(txt or "") + 1)
        fins.append(cursor)
    return fins


def estado_da_fala():
    """(intensidade 0-1, fração do texto já falada) enquanto ele fala; None se não tem informação."""
    v = VOZ_AGORA
    if not v or "inicio" not in v:
        return None
    dt = time.time() - v["inicio"]
    if dt < 0:
        return 0.12, v["antes"] / max(1, v["total"])
    palavras, dur, tam = v.get("palavras") or [], v.get("dur") or 0.0, v.get("tam") or 0
    # as marcas das palavras só valem se baterem com a duração real do áudio
    if palavras and dur:
        fim = palavras[-1][0] + palavras[-1][1]
        confiavel = 0.5 * dur <= fim <= 1.3 * dur
    else:
        confiavel = bool(palavras)
    if not confiavel:
        if not dur:
            return None
        p = min(1.0, dt / dur)
        frac = min(1.0, (v["antes"] + tam * p) / max(1, v["total"]))
        return 0.35 + 0.45 * abs(math.sin(dt * 8.5)), frac
    nivel, falado = 0.12, 0
    fins = v.get("fins") or []
    for k, (ini, dur_p, txt) in enumerate(palavras):
        if dt < ini:
            break
        falado = fins[k] if k < len(fins) else falado + len(txt) + 1
        if dt <= ini + max(dur_p, 0.08):
            p = (dt - ini) / max(dur_p, 0.08)
            forca = min(1.0, 0.55 + len(txt) * 0.06)       # palavras longas "batem" mais forte
            nivel = 0.25 + 0.75 * forca * math.sin(math.pi * min(1.0, p)) ** 0.6
    frac = min(1.0, (v["antes"] + falado) / max(1, v["total"]))
    return nivel, frac


def _falar(texto):
    print(f"\n🤖 {config.NOME_ASSISTENTE}: {texto}\n")
    texto = re.sub(r"```.*?```", " (código no arquivo) ", texto, flags=re.S)
    limpo = re.sub(r"[*#`_>\[\]]", "", texto).strip()
    if not limpo:
        return
    import importlib.util
    if importlib.util.find_spec("edge_tts") is None:
        try:
            _falar_windows(limpo)
        except Exception as e:
            print(f"   (não consegui falar: {e})")
        return
    import queue
    inicio = time.time()
    pedacos = _pedacos_fala(limpo)
    fila = queue.Queue()
    base = Path(tempfile.gettempdir()) / f"orion_{int(time.time() * 1000)}"

    def produzir():                              # prepara os áudios em sequência, sem esperar tocar
        for i, p in enumerate(pedacos):
            try:
                fila.put((i, *_sintetizar(p, Path(f"{base}_{i}.mp3"))))
                if i + 1 < len(pedacos):
                    VOZ_RAPIDA.aquecer()             # conexão pronta para o próximo pedaço
            except Exception as e:
                fila.put(e)
                return
        fila.put(None)
    threading.Thread(target=produzir, daemon=True).start()
    primeiro = True
    falados = 0
    while True:
        item = fila.get()
        if item is None:
            break
        if isinstance(item, Exception):
            log(f"voz: edge-tts falhou ({item!r}); usando a voz do Windows")
            try:
                _falar_windows(" ".join(pedacos[falados:]))
            except Exception as e:
                print(f"   (não consegui falar: {e})")
            break
        i, arq, palavras = item
        item = arq
        if primeiro:
            log(f"voz: começou a falar em {time.time() - inicio:.1f}s ({len(pedacos)} pedaço(s))")
            primeiro = False
        VOZ_AGORA.clear()
        VOZ_AGORA.update(inicio=time.time() + 0.3, palavras=palavras, total=len(limpo), tam=len(pedacos[i]),
                         fins=_posicoes_palavras(pedacos[i], palavras), antes=sum(len(p) + 1 for p in pedacos[:i]))
        try:
            _tocar_mp3(item, ao_comecar=lambda d: VOZ_AGORA.update(inicio=time.time() + 0.03, dur=d))
        except Exception as e:
            log(f"voz: não consegui tocar o áudio ({e!r}); usando a voz do Windows")
            try:
                _falar_windows(pedacos[falados])
            except Exception:
                pass
        finally:
            falados += 1
            VOZ_AGORA.clear()
            try:
                item.unlink(missing_ok=True)
            except OSError:
                pass


# ============================================================
#  LOOP PRINCIPAL
# ============================================================
def processar(texto):
    if not texto:
        return
    with TRAVA:
        print(f"🧑 Você: {texto}")
        try:
            falar(perguntar(texto))
        except RateLimitError:
            falar("Todos os meus modelos gratuitos estão no limite agora. Me dá um minutinho.")
        except APIError as e:
            print(f"   [erro da API] {e}")
            falar("Tive um problema para falar com o servidor.")


def _normalizar(t):
    t = unicodedata.normalize("NFD", t.lower())
    t = "".join(c for c in t if unicodedata.category(c) != "Mn")
    return re.sub(r"[^a-z0-9 ]", " ", t)


def _nomes_base():
    return set(config.NOMES_BASE) | {_normalizar(config.NOME_ASSISTENTE).replace(" ", "")}


def _e_nome(p):
    if p in config.PALAVRAS_ATIVACAO or p in _nomes_base() or p in config.NOMES_EXATOS:
        return True
    return len(p) >= 4 and any(SequenceMatcher(None, p, n).ratio() >= 0.72
                               for n in _nomes_base() if n not in config.NOMES_EXATOS)


# Palavras que NÃO são o nome mesmo parecendo (evita "e o rio", "ora bolas"...)
NAO_E_NOME = {"rio", "rios", "ri", "rei", "reino", "rato", "ora", "oras", "orem", "oreia", "ouro", "orar"}


def _soa_como_nome(p):
    """Jeitos que o Whisper escreve "Orion"/"Jarvis" quando a pronúncia sai diferente:
    oraiu, oreo, oren, oraion, orayon, oriu... / jarbas, djarvis..."""
    if p in NAO_E_NOME:
        return False
    return bool(re.fullmatch(r"h?or[aeiy][aeiouy]{0,3}[nmu]?s?", p) or re.fullmatch(r"d?jar[vb][aeiy]s?", p))


def separar_comando(texto):
    """Se o texto chama o assistente ("Hey Orion"), devolve o que veio depois ('' se só chamou).
    Se não chama, devolve None.
    - Precisa de um "Hey" (ou parecido) antes do nome.
    - Depois de um "Hey" forte (hey, ei, rei, oi, e aí...) aceita pronúncias diferentes (Orayon, Oreo, Oraiu).
    - Vale no começo da frase ou no FINAL dela ("…blá blá, hey Orion")."""
    palavras = _normalizar(texto).split()
    originais = texto.split()
    n = len(palavras)
    prefixos = set(config.PREFIXOS_ATIVACAO)
    fortes = prefixos - {"e", "ai", "a"}
    limite = getattr(config, "POSICAO_MAXIMA_CHAMADA", 4)
    for i, p in enumerate(palavras):
        ant = palavras[i - 1] if i > 0 else ""
        ant2 = " ".join(palavras[i - 2:i]) if i > 1 else ""
        forte = ant in fortes or ant2 in ("e ai", "e rei", "e hey", "e ei")
        fraco = ant in prefixos
        livre = (i == 0 and config.ACEITAR_NOME_NO_INICIO) or not config.EXIGIR_HEY
        usadas = 0
        if p in config.NOMES_EXATOS and (fraco or ant in ("em", "eai", "hein")):     # o Whisper escreve "Em Mintaka"
            usadas = 1
        elif (forte and (_e_nome(p) or _soa_como_nome(p))) or ((fraco or livre) and _e_nome(p)):
            usadas = 1
        elif (forte or ant == "e") and p in ("o", "oh", "ho") and i + 1 < n and palavras[i + 1] not in NAO_E_NOME \
                and (_e_nome(p + palavras[i + 1]) or _soa_como_nome(p + palavras[i + 1])):   # "o Rion", "o Raios"
            usadas = 2
        elif any(p.startswith(h) and (_e_nome(p[len(h):]) or _soa_como_nome(p[len(h):]))
                 for h in fortes if len(h) >= 2):                                              # "heyorion"
            usadas = 1
        if not usadas:
            continue
        depois = n - (i + usadas)
        nome_claro = p in config.PALAVRAS_ATIVACAO or p in _nomes_base() or p in config.NOMES_EXATOS
        if i <= limite or depois <= 1 or (forte and nome_claro):
            resto = (originais if len(originais) == len(palavras) else palavras)[i + usadas:]
            return " ".join(resto).strip(" ,.!?…")
    return None


def parece_chamada(texto):
    """O detector local jurou ouvir "Hey Orion": confere se o Whisper escreveu algo com cara de chamada
    ("Rei óleo", "E aí, Oro", "Ei, Orum") e não uma frase qualquer de vídeo ("É pior.", "Ei, eu não...")."""
    p = _normalizar(texto).split()
    fortes = set(config.PREFIXOS_ATIVACAO) - {"e", "ai", "a"}
    for i in range(min(len(p) - 1, 4)):
        chamou = p[i] in fortes or (p[i] == "e" and p[i + 1] == "ai")
        prox = p[i + 2] if p[i] == "e" and p[i + 1] == "ai" and i + 2 < len(p) else p[i + 1]
        if chamou and prox not in ("eu", "e", "ai") and re.match(r"h?i?o", prox):
            return True
    return False


def tirar_chamada(texto):
    """O detector local ouviu "Hey Orion" mas o Whisper escreveu outra coisa ("Rei óleo, abre...").
    Tira as 1-2 primeiras palavras (a chamada) e devolve o resto como comando."""
    originais = texto.split()
    norm = _normalizar(texto).split()
    if len(originais) != len(norm):
        originais = norm
    corte = 0
    for i, p in enumerate(norm[:3]):
        if p in config.PREFIXOS_ATIVACAO or p.startswith("o") or p.startswith("hor") or _e_nome(p):
            corte = i + 1
        else:
            break
    return " ".join(originais[max(corte, 1):]).strip(" ,.!?…")


def eh_dispensa(texto):
    """'Dispensado', 'pode minimizar', 'fecha o orb'... -> esconder o Orion."""
    t = " ".join(p for p in _normalizar(texto).split() if not _e_nome(p))   # tira "Orion" da frase
    palavra = _normalizar(config.PALAVRA_DISPENSAR or "").strip()
    if palavra and len(t.split()) <= 6 and re.search(rf"\b{re.escape(palavra)}\b", t):
        return True
    if re.fullmatch(r"(ok |beleza |valeu |obrigado |vlw )?(pode )?(se )?(minimiza|minimizar|esconde|esconder|"
                    r"some|some dai|sumir|descansa|dorme|vai dormir|pode ir|pode sair|ja terminei|terminamos|era so isso|so isso)"
                    r"( ai| agora| ja| por enquanto)?( obrigado| valeu)?", t):
        return True
    # só um agradecimento ("valeu", "obrigado", "ok valeu", "valeu mesmo"...) = terminou, pode fechar
    if re.fullmatch(r"((ok|okay|beleza|blz|ta bom|ta|show|perfeito|otimo|massa|top|certo|entendi|boa|isso) )*"
                    r"(valeu|vlw|obrigad[oa]|brigad[oa]|obg|falou|tmj|agradecid[oa])"
                    r"( (mesmo|demais|ai|cara|mano|irmao|parceiro|meu|amigo|viu|tchau|ate mais))*", t):
        return True
    return bool(re.search(r"(minimiza|minimizar|esconde|esconder|fecha|fechar|some com)( o| a)? (seu |sua )?"
                          r"(orb|orbe|bolinha|pop ?up)", t))


def eh_sair(texto):
    """Pedido para desligar o programa de vez."""
    t = re.sub(r"\s+", " ", _normalizar(texto)).strip()
    verbo = r"\b(desliga|desligar|encerra|encerrar|finaliza|fecha|fechar)( o| a)? "
    if re.search(verbo + r"(seu |sua )?(proprio )?(orion|mintaka|jarvis|assistente)\b(?! de foco)", t):
        return True
    if re.search(verbo + r"(seu |sua )(proprio )?(aplicativo|app|programa)\b", t):   # precisa do "seu"
        return True
    return t in ("desliga", "desligar", "desliga ai")


def atualizar_chaves():
    """Relê chave.txt / chave_gemini.txt (depois de mudar nas Configurações)."""
    global CHAVE
    CHAVE = _ler_chave("chave.txt") or CHAVE
    PROVEDORES["groq"] = (PROVEDORES["groq"][0], CHAVE)
    PROVEDORES["gemini"] = (PROVEDORES["gemini"][0], _ler_chave("chave_gemini.txt"))
    ESFRIANDO.clear()


def ouvir_texto(limiar, espera=8):
    wav = gravar(limiar, espera)
    if not wav:
        return ""
    return transcrever(wav)


def ler_teclado():
    """Roda em paralelo: permite digitar enquanto ele escuta."""
    while True:
        try:
            entrada = input().strip()
        except (EOFError, KeyboardInterrupt):
            os._exit(0)
        if entrada.lower() in ("sair", "exit", "tchau"):
            falar("Até mais.")
            os._exit(0)
        if entrada.lower() == "memoria":
            print("\n".join(f" - {f}" for f in memoria) or " (vazia)")
        elif entrada:
            processar(entrada)


def _chamada_valida(wav):
    texto = transcrever(wav)
    if not texto:
        return None, ""
    return separar_comando(texto), texto


def modo_ativacao():
    nome = config.NOME_ASSISTENTE
    print("=" * 62)
    print(f"  {nome.upper()} ONLINE  ·  {config.SIGNIFICADO_NOME}")
    print(f'  Fale: "Ei, {nome}, abre o Discord"  ou  "Ei, {nome}" + bip + comando')
    print("  Também dá para digitar aqui. 'sair' = encerrar | 'memoria'")
    print("=" * 62)
    ouvido = Ouvido()
    RECURSOS.iniciar_relogio(lambda texto, atrasado: falar(("Lembrete atrasado: " if atrasado else "Lembrete: ") + texto))
    threading.Thread(target=ler_teclado, daemon=True).start()
    falar(f"{nome} online.")
    print(f"👂 Escutando... (diga \"Hey {nome}\")")
    while True:
        try:
            wav = ouvido.proxima()
            comando, texto = _chamada_valida(wav)
            if comando is not None:
                log(f"ATIVADO por: {texto}")
            if comando is None:
                if texto:
                    print(f"   (ignorado: \"{texto}\")")
                continue
            if not comando:               # só chamou: bip e já ouve
                bip()
                print("🎤 Pode falar...")
                wav = ouvido.proxima(espera=config.ESPERA_COMANDO)
                if not wav:
                    bip(500, 150)
                    print("   (não ouvi nada, voltando a escutar)")
                    continue
                texto = transcrever(wav)
                repetido = separar_comando(texto)   # se repetiu "Hey Jarvis ..." no comando
                comando = repetido if repetido else texto
                if not comando:
                    continue
            processar(comando)
            print(f"👂 Escutando... (diga \"Hey {nome}\")")
        except RateLimitError:
            falar("Atingi o limite gratuito de transcrição. Vou dar uma pausa de um minuto.")
            time.sleep(60)
        except APIError as e:
            print(f"   [erro da API] {e}")
            time.sleep(2)
        except KeyboardInterrupt:
            break
        except Exception as e:
            print(f"   [erro] {e}")
            time.sleep(1)


def modo_enter():
    print("=" * 55)
    print(f"  {config.NOME_ASSISTENTE.upper()} ONLINE")
    print("  [Enter]  = falar pelo microfone")
    print("  digite   = mandar texto")
    print("  'sair'   = encerrar | 'memoria' = ver o que ele sabe")
    print("=" * 55)
    limiar = None
    falar(f"{config.NOME_ASSISTENTE} online. Como posso ajudar?")
    while True:
        try:
            entrada = input("> ").strip()
        except (EOFError, KeyboardInterrupt):
            break
        if entrada.lower() in ("sair", "exit", "tchau"):
            falar("Até mais.")
            break
        if entrada.lower() == "memoria":
            print("\n".join(f" - {f}" for f in memoria) or " (vazia)")
            continue
        if entrada:
            processar(entrada)
            continue
        try:
            if limiar is None:
                limiar = calibrar_ruido()
            print("🎤 Pode falar...")
            texto = ouvir_texto(limiar)
            if not texto:
                print("   (não ouvi nada)")
                continue
            processar(texto)
        except RateLimitError:
            falar("Atingi o limite gratuito de transcrição por agora.")
        except Exception as e:
            print(f"   [erro no microfone] {e}")


def main():
    if config.MODO_ESCUTA == "ativacao":
        modo_ativacao()
    else:
        modo_enter()


if __name__ == "__main__":
    main()
