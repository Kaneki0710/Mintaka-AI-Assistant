# ============================================================
#  CONFIGURAÇÕES DO ORION — valores padrão (pasta app/)
#  Dica: quase tudo aqui dá para mudar pela janela de Configurações
#  (ícone do Orion perto do relógio -> Configurações). O que você muda lá
#  fica salvo em configuracoes.json e tem prioridade sobre este arquivo.
# ============================================================

NOME_ASSISTENTE = "Mintaka"
SIGNIFICADO_NOME = "Assistente de voz com o nome de uma estrela do cinturão de Órion"
SEU_NOME = ""  # ex: "Ana" — se deixar vazio, ele te chama de "senhor"

# Modelos de IA, em ordem de preferência. Quando um bate o limite grátis,
# ele pula para o próximo na hora (cada modelo tem o próprio limite).
# Os do Gemini só funcionam se você criar o arquivo chave_gemini.txt.
# ordem de uso: primeiro os do Groq (respondem em 1-2 s), depois a reserva do Gemini (mais lenta e às vezes lotada)
MODELOS = [
    ("groq", "openai/gpt-oss-120b"),
    ("groq", "qwen/qwen3.8-27b"),
    ("groq", "openai/gpt-oss-20b"),
    ("gemini", "gemini-3.5-flash-lite"),
    ("gemini", "gemini-3.6-flash"),
]
MODELO_VOZ = "whisper-large-v3-turbo"   # fala -> texto

# Voz que ele usa para falar (outras: "pt-BR-FranciscaNeural", "pt-BR-ThalitaNeural")
VOZ = "pt-BR-AntonioNeural"
VELOCIDADE_VOZ = "+20%"  # "+0%" normal, "+20%" mais rápido, "-10%" mais lento

# Como ele escuta:
#   "ativacao" = fica sempre ouvindo; você fala "Hey Jarvis, abre o Discord" (igual "Ok Google")
#   "enter"    = só escuta quando você aperta Enter
MODO_ESCUTA = "ativacao"

# Jeitos que o nome pode ser entendido (sem acento, minúsculo).
# Se ele não te reconhecer, olhe no terminal como ele escreveu o nome e adicione aqui.
# Funciona tanto "Hey Orion" quanto "Hey Jarvis".
PALAVRAS_ATIVACAO = ["orion", "orium", "oriom", "orio", "oryon", "orian", "orions", "orayon", "orayan", "oraion", "oreon",
                     "jarvis", "jarves", "jarvi", "jarviz", "javis", "djarvis", "jarbas", "jervis"]

# Para chamar é preciso falar "Hey" antes do nome ("Hey Jarvis").
# Jeitos que o "Hey" pode ser entendido:
PREFIXOS_ATIVACAO = ["hey", "hei", "ei", "ey", "rei", "hay", "e", "ai", "oi", "hi", "rey"]
EXIGIR_HEY = True   # False = basta falar o nome em qualquer parte da frase
ACEITAR_NOME_NO_INICIO = False  # True = aceita "Orion, abre..." sem o Hey (dispara mais à toa)
POSICAO_MAXIMA_CHAMADA = 4      # o "Hey Orion" precisa estar nas primeiras palavras da frase
# Nomes "de verdade": ele também aceita palavras parecidas (Orayon, Oreon, Javis...)
NOMES_BASE = ["orion", "jarvis"]
# "Mintaka" só vale escrito assim: aceitar parecidos faria "minta" e "minha taça" chamarem o assistente
NOMES_EXATOS = ["mintaka", "mintaca", "mintacca", "mintakka", "mentaka", "mintaika"]

# ------------------------------------------------------------
#  App (bolinha)
# ------------------------------------------------------------
MODO_CONVERSA = True    # depois de responder, continua ouvindo sem precisar do "Hey Orion"
CONVERSA_SEGUNDOS = 8   # por quanto tempo

PERSONALIDADE = "padrao"   # padrao, jarvis, serio, engracado, direto, amigavel
AVISOS = True              # avisa sozinho: chuva chegando, disco cheio, memória alta, versão nova
LER_NOTIFICACOES = False   # lê em voz alta as notificações novas do Windows (WhatsApp, Discord...)
SO_MINHA_VOZ = False       # só obedece a voz cadastrada nas Configurações
RIGOR_VOZ = 5              # 1 = aceita vozes parecidas ... 10 = bem rigoroso
BARRA_ATIVA = False        # barra de tarefas do Orion (opcional; troca a do Windows enquanto estiver ligada)
PALAVRA_DISPENSAR = "dispensado"   # fale isso (ou "pode minimizar") para ele se esconder
MOSTRAR_LEGENDA = True  # mostra o que você falou e a resposta embaixo da bolinha
TAMANHO_BOLINHA = 1.0   # 1.0 normal, 1.3 maior, 0.8 menor
TEMA = "gelo_dourado"   # gelo_dourado | nebulosa | neon | supernova
SONS = True             # efeitos sonoros ao abrir/fechar
VOLUME_SONS = 70        # 0 a 100
VISUAL = "galaxia"      # "galaxia" (visual completo) ou "leve" (orb otimizado, mais leve para o PC)
MUSICA_ONDE = "youtube"            # "youtube", "youtube music" ou "spotify"
MUSICA_PADRAO = "músicas mais tocadas Brasil"   # quando você só diz "toca uma música"
CLAUDE_ENVIAR_SOZINHO = True       # "pergunta pro Claude…": já envia a pergunta (False = só deixa escrita)
CIDADE = ""             # para o clima (ele pergunta e salva na primeira vez)
ATALHO_CHAMAR = "ctrl+alt+o"   # tecla para chamar o Orion sem falar (vale ao reiniciar). Vazio = desligado

# Modelos que enxergam imagens (para "o que é isso na minha tela?")
MODELOS_VISAO = [
    ("groq", "qwen/qwen3.8-27b"),
    ("gemini", "gemini-3.6-flash"),
]

# Rotinas: "Hey Orion, modo estudo". Cada passo abre um programa ("abrir", nome da lista PROGRAMAS)
# ou um site ("site" + "navegador"), manda para um monitor ("principal", "secundario", "1", "2") e maximiza.
ROTINAS = {
    "estudo": {
        "frase": "Modo estudo pronto. Bons estudos!",
        "passos": [
            {"abrir": "vs code", "monitor": "principal", "maximizar": True},
            {"site": "https://www.udemy.com/home/my-courses/learning/", "navegador": "edge",
             "monitor": "secundario", "maximizar": True},
        ],
    },
}

ORB_CENTRAL = True      # na Área de Trabalho (sem programas na frente) o orb aparece grande no centro
TAMANHO_CENTRAL = 2.0   # quanto ele aumenta nesse caso

# Quantas mensagens recentes da conversa ele mantém como contexto
TAMANHO_HISTORICO = 6   # menos histórico = gasta menos limite
MAX_TOKENS_RESPOSTA = 2500   # alto o suficiente para escrever arquivos de código inteiros

# Microfone: segundos de silêncio para considerar que você parou de falar
SILENCIO_PARA_PARAR = 0.9
TEMPO_MAXIMO_FALA = 15  # segundos (falas maiores são cortadas)
ESPERA_COMANDO = 7      # depois do "Hey Orion" + bip, quanto tempo ele espera você falar

# Sensibilidade do microfone:
#   ele não te ouve direito  -> DIMINUA a SENSIBILIDADE (ex: 2.0) ou o VOLUME_MINIMO (ex: 150)
#   ele reage a qualquer barulho -> AUMENTE (ex: 4.0 / 500)
SENSIBILIDADE = 2.5
VOLUME_MINIMO = 250

# ------------------------------------------------------------
#  Programas que o Orion pode abrir (nome falado -> comando/caminho)
#  Os instalados (Menu Iniciar, Área de Trabalho, Loja) ele já acha sozinho: aqui é só para nomes e caminhos seus.
# ------------------------------------------------------------
PROGRAMAS = {
    "bloco de notas": "notepad.exe",
    "calculadora": "calc.exe",
    "explorador de arquivos": "explorer.exe",
    "gerenciador de tarefas": "taskmgr.exe",
    "chrome": r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    "discord": r"%LOCALAPPDATA%\Discord\Update.exe --processStart Discord.exe",
    "steam": r"C:\Program Files (x86)\Steam\steam.exe",
    "vs code": r"%LOCALAPPDATA%\Programs\Microsoft VS Code\Code.exe",
    "obs": r"C:\Program Files\obs-studio\bin\64bit\obs64.exe",
}

# ------------------------------------------------------------
#  Scripts Python seus que o Orion pode rodar (nome -> caminho do .py)
#  Exemplo:
#  "backup das fotos": r"C:\Users\SeuUsuario\scripts\backup_fotos.py",
# ------------------------------------------------------------
SCRIPTS = {
}

def _pasta_do_windows(guid, padrao):
    """Acha a pasta de verdade do usuário (mesmo se ele mudou a Área de Trabalho de lugar)."""
    from pathlib import Path
    try:
        import ctypes
        import uuid

        class GUID(ctypes.Structure):
            _fields_ = [("Data1", ctypes.c_ulong), ("Data2", ctypes.c_ushort), ("Data3", ctypes.c_ushort),
                        ("Data4", ctypes.c_ubyte * 8)]

        u = uuid.UUID(guid)
        g = GUID(u.fields[0], u.fields[1], u.fields[2], (ctypes.c_ubyte * 8)(*u.bytes[8:]))
        caminho = ctypes.c_wchar_p()
        if ctypes.windll.shell32.SHGetKnownFolderPath(ctypes.byref(g), 0, None, ctypes.byref(caminho)) == 0:
            resultado = caminho.value
            ctypes.windll.ole32.CoTaskMemFree(caminho)
            return resultado
    except Exception:
        pass
    return str(Path.home() / padrao)


# ------------------------------------------------------------
#  Pastas onde o Orion pode procurar, abrir, ler e editar arquivos
#  (apelido -> caminho). Ele NÃO mexe em nada fora daqui.
#  A primeira da lista é a pasta padrão.
# ------------------------------------------------------------
PASTAS = {
    "area de trabalho": _pasta_do_windows("B4BFCC3A-DB2C-424C-B029-7FE99A87C641", "Desktop"),
    "documentos": _pasta_do_windows("FDD39AD0-238F-46AF-ADB4-6C85480369C7", "Documents"),
    "downloads": _pasta_do_windows("374DE290-123F-4565-9164-39C4925E467B", "Downloads"),
    "imagens": _pasta_do_windows("33E28130-4E1E-4676-835A-98395C3BC3BB", "Pictures"),
}
# Outras pastas você libera por voz ("Hey Orion, libera a pasta X") ou em Configurações -> Pastas.
# Elas ficam salvas em dados/pastas_extras.json.


# ============================================================
#  Configurações feitas pela janela (não mexa daqui para baixo)
# ============================================================
import json as _json
import orion_caminhos as _caminhos

ARQ_PERSONALIZADAS = _caminhos.DADOS / "configuracoes.json"
EDITAVEIS = {"SEU_NOME", "NOME_ASSISTENTE", "VOZ", "VELOCIDADE_VOZ", "MODO_CONVERSA", "CONVERSA_SEGUNDOS",
             "PALAVRA_DISPENSAR", "MOSTRAR_LEGENDA", "TAMANHO_BOLINHA", "TEMA", "SENSIBILIDADE",
             "ORB_CENTRAL", "TAMANHO_CENTRAL", "CIDADE", "ATALHO_CHAMAR", "VISUAL",
             "SONS", "VOLUME_SONS", "CONFIGURADO",
             "PERSONALIDADE", "AVISOS", "LER_NOTIFICACOES", "SO_MINHA_VOZ", "RIGOR_VOZ",
             "BARRA_ATIVA"}


def _carregar_personalizadas():
    try:
        dados = _json.loads(ARQ_PERSONALIZADAS.read_text(encoding="utf-8"))
    except Exception:
        return
    # até a 1.1 o app se chamava Orion e esse nome ficava gravado sem a pessoa escolher: agora vale o nome novo
    if dados.get("NOME_ASSISTENTE") == "Orion" and not dados.get("NOME_ESCOLHIDO"):
        del dados["NOME_ASSISTENTE"]
    for k, v in dados.items():
        if k in EDITAVEIS:
            globals()[k] = v


# o que o Orion pode mudar sozinho por voz (CONFIGURADO e BARRA_ATIVA têm caminho próprio)
EDITAVEIS_VOZ = sorted(EDITAVEIS - {"CONFIGURADO", "BARRA_ATIVA"})


def salvar(**valores):
    """Muda configurações na hora e guarda no configuracoes.json."""
    try:
        dados = _json.loads(ARQ_PERSONALIZADAS.read_text(encoding="utf-8"))
    except Exception:
        dados = {}
    if "NOME_ASSISTENTE" in valores:
        dados["NOME_ESCOLHIDO"] = True                # escolhido depois da troca de nome do app (ver _carregar_personalizadas)
    for k, v in valores.items():
        if k in EDITAVEIS:
            dados[k] = v
            globals()[k] = v
    ARQ_PERSONALIZADAS.write_text(_json.dumps(dados, ensure_ascii=False, indent=2), encoding="utf-8")


def ja_escolheu(chave):
    """True se o usuário já salvou essa configuração alguma vez (ex: para perguntar o visual só na 1ª vez)."""
    try:
        return chave in _json.loads(ARQ_PERSONALIZADAS.read_text(encoding="utf-8"))
    except Exception:
        return False


_carregar_personalizadas()
