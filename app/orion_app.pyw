"""
ORION — app de fundo.
Fica escondido ouvindo. Ao ouvir "Hey Orion", aparece o orb (a constelação de Órion)
acima da barra de tarefas. Fale "Dispensado" (ou "pode minimizar") para ele se esconder.
Ícone perto do relógio -> Configurações, pausar, sair.
"""
import math
import os
import random
import re
import sys
import threading
import time
import tkinter as tk
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

import ctypes
from ctypes import wintypes

_DADOS = Path(__file__).resolve().parent.parent / "dados"
_PEDIDO_CONFIG = _DADOS / "abrir_config.pedido"

# --- reiniciar: a cópia nova espera a antiga fechar antes de pegar o lugar dela ---
if "--esperar" in sys.argv:
    try:
        _pid_antigo = int(sys.argv[sys.argv.index("--esperar") + 1])
        _h = ctypes.windll.kernel32.OpenProcess(0x00100000, False, _pid_antigo)   # SYNCHRONIZE
        if _h:
            ctypes.windll.kernel32.WaitForSingleObject(_h, 20000)
            ctypes.windll.kernel32.CloseHandle(_h)
    except (ValueError, IndexError):
        pass

# --- só uma cópia aberta por vez: abrir de novo = abrir as Configurações do que já está rodando ---
_mutex = ctypes.windll.kernel32.CreateMutexW(None, False, "ORION_APP_UNICO")
if ctypes.windll.kernel32.GetLastError() == 183:
    try:
        _DADOS.mkdir(exist_ok=True)
        _PEDIDO_CONFIG.write_text("1")
    except Exception:
        ctypes.windll.user32.MessageBoxW(0, "O Mintaka já está aberto (diga \"Ei, Mintaka\").", "Mintaka", 0x40)
    sys.exit(0)


def _garantir_dependencias():
    """Na primeira vez (ou se faltar algo), instala os pacotes numa janela visível."""
    import importlib.util
    import subprocess
    pacotes = {"sounddevice": "sounddevice", "pyautogui": "pyautogui", "pystray": "pystray",
               "PIL": "pillow", "edge_tts": "edge-tts", "vosk": "vosk"}
    faltando = [pip for mod, pip in pacotes.items() if importlib.util.find_spec(mod) is None]
    if not faltando:
        return
    ctypes.windll.user32.MessageBoxW(
        0, "Primeira vez abrindo o Mintaka: vou instalar o que ele precisa (" + ", ".join(faltando) +
        ").\nVai abrir uma janela preta, é só esperar ela fechar.", "Mintaka", 0x40)
    python = Path(sys.executable)
    if python.name.lower() == "pythonw.exe" and python.with_name("python.exe").exists():
        python = python.with_name("python.exe")
    subprocess.run([str(python), "-m", "pip", "install", *faltando],
                   creationflags=getattr(subprocess, "CREATE_NEW_CONSOLE", 0))


_garantir_dependencias()

try:
    ctypes.windll.shcore.SetProcessDpiAwareness(1)
except Exception:
    pass

import config          # noqa: E402
import jarvis as J     # noqa: E402
import orion_sons as SONS  # noqa: E402
import orion_barra as BARRA  # noqa: E402
BARRA_ESTADO = BARRA.Estado()

ARQ_PID = J.DADOS / "orion.pid"
ARQ_PID.write_text(str(os.getpid()))


# ============================================================
#  ESTADO COMPARTILHADO (thread da voz <-> tela)
# ============================================================
class Estado:
    modo = "dormindo"      # dormindo | ouvindo | pensando | falando
    voce = ""
    resposta = ""
    pausado = False
    sair = False
    chamado = False        # chamado pelo ícone em vez da voz
    dispensar = False      # pedido para esconder (clique no orb)
    pedir_pausa = False
    abrir_config = False
    previa_ate = 0.0       # mostrar o orb de exemplo (Configurações)


E = Estado()
APP = None


def estado(modo, voce=None, resposta=None):
    E.modo = modo
    if voce is not None:
        E.voce = voce
    if resposta is not None:
        E.resposta = resposta


# ============================================================
#  VOZ (thread de fundo)
# ============================================================
def som_dispensar():
    """O som de fechar toca quando a sessão termina (ver sessao())."""
    pass


def esperar_fala(ouvido, segundos):
    fim = time.time() + segundos
    while (time.time() < fim or ouvido.gravando) and not E.sair and not E.dispensar:
        wav = ouvido.proxima(espera=0.15)
        if wav:
            return wav
    return None


def transcrever_seguro(wav, dica=""):
    try:
        return J.transcrever(wav, dica=dica)
    except J.RateLimitError:
        J.log("limite de transcrição atingido, pausando 60 s")
        if E.modo != "dormindo":
            estado("falando", resposta="Limite de transcrição atingido, vou pausar um minuto.")
            J.falar("Limite de transcrição atingido, vou pausar um minuto.")
            estado("dormindo", "", "")
        time.sleep(60)
    except Exception as e:
        J.log(f"erro ao transcrever: {e!r}")
    return ""


def responder(comando, direto=False):
    """Responde um comando. Devolve False se a conversa deve acabar.
    direto=True: é o primeiro comando depois de "Hey Orion" (com certeza é com ele, não pode ignorar)."""
    if J.eh_sair(comando):
        J.log(f"SAIR por: {comando}")
        estado("falando", comando, "Desligando. Até mais.")
        J.falar("Desligando. Até mais.")
        SONS.tocar("desligar", esperar=True)
        E.sair = True
        return False
    if re.search(r"\breinici\w*\s+(o\s+)?(orion|mintaka|assistente|voce|você)\b", comando.lower()):
        J.log(f"REINICIAR por: {comando}")
        estado("falando", comando, "Reiniciando. Já volto.")
        J.falar("Reiniciando. Já volto.")
        reiniciar_orion()
        return False
    if J.eh_dispensa(comando):
        J.log(f"DISPENSADO por: {comando}")
        som_dispensar()
        return False
    estado("pensando", comando, "")
    try:
        resposta = J.perguntar(comando, pode_ignorar=not direto)
    except J.RateLimitError as e:
        J.log(f"sem modelo livre: {e}")
        gemini = bool(J._ler_chave("chave_gemini.txt"))
        resposta = ("Meus modelos gratuitos estão no limite agora. Me dá um minutinho." if gemini else
                    "Bati o limite grátis por minuto. Me dá um minutinho. Dica: uma chave grátis do Gemini nas "
                    "Configurações me dá o dobro de fôlego.")
    except J.APIError as e:
        J.log(f"erro da API: {e}")
        resposta = "Tive um problema para falar com o servidor."
    except Exception as e:
        J.log(f"erro: {e!r}")
        resposta = "Deu um erro aqui. Está anotado no log."
    if resposta.strip().upper().startswith("IGNORAR"):
        J.log("ignorado (não era comigo)")
        return False
    estado("falando", resposta=resposta)
    J.falar(resposta)
    return True


def proximo_comando(ouvido, segundos):
    """Espera a próxima fala e devolve o texto (sem o 'Hey Orion', se tiver)."""
    wav = esperar_fala(ouvido, segundos)
    if not wav:
        return ""
    if not J.EXTRAS.e_o_dono(wav):
        return ""
    estado("pensando", "…")
    texto = transcrever_seguro(wav)
    if not texto:
        return ""
    repetido = J.separar_comando(texto)
    return repetido if repetido else texto


def sessao(ouvido, comando):
    """Uma 'sessão' com o orb aberto: comando, respostas e modo conversa."""
    E.dispensar = False
    J.aquecer()                           # abre as conexões da voz e da IA antes de precisar delas
    if not comando:                       # só chamou o nome
        estado("ouvindo", "", "")
        if config.SONS:
            SONS.tocar("abrir", esperar=True)     # o som de abrir já avisa que ele está ouvindo
        else:
            J.bip()
        comando = proximo_comando(ouvido, config.ESPERA_COMANDO)
    else:
        SONS.tocar("abrir")
    direto = True                          # o 1º comando depois do "Hey Orion" é com certeza com ele
    while comando and not E.sair and not E.dispensar:
        continuar = responder(comando, direto)
        direto = False
        if J.RECURSOS.DITADO["ativo"]:        # "escreve o que eu falar"
            ditar(ouvido)
            break
        if J.EXTRAS.TRADUTOR["ativo"]:        # "modo tradutor em inglês"
            traduzir_ao_vivo(ouvido)
            break
        if not continuar or not config.MODO_CONVERSA:
            break
        estado("ouvindo", "", None)
        J.aquecer()
        comando = proximo_comando(ouvido, config.CONVERSA_SEGUNDOS)
    E.dispensar = False
    if not E.sair:
        SONS.tocar("fechar")
    ouvido.limpar()                      # chamadas repetidas que ficaram na fila não reabrem o orb
    estado("dormindo", "", "")


def ditar(ouvido):
    """Modo ditado: tudo que você fala é digitado onde o cursor estiver, até dizer 'pronto'."""
    J.log("ditado ligado")
    escrito = ""
    while J.RECURSOS.DITADO["ativo"] and not E.sair and not E.dispensar:
        estado("ouvindo", escrito[-80:], "✍  Ditando… diga “pronto” para parar")
        wav = esperar_fala(ouvido, 40)
        if not wav:
            break                                  # 40 s sem falar: encerra
        texto = transcrever_seguro(wav)
        if not texto:
            continue
        if not J.RECURSOS.processar_ditado(texto):
            break
        escrito = (escrito + " " + texto).strip()
    J.RECURSOS.DITADO["ativo"] = False
    J.log("ditado encerrado")
    estado("falando", "", "Ditado encerrado.")
    J.falar("Ditado encerrado.")


def avisar_lembrete(texto, atrasado):
    """Chamado pelo relógio dos lembretes: o orb aparece e ele fala."""
    frase = ("Lembrete atrasado: " if atrasado else "Lembrete: ") + texto
    J.log(frase)
    estava_dormindo = E.modo == "dormindo"
    try:
        import winsound
        J.FALANDO.set()
        for _ in range(2):
            winsound.Beep(1320, 120)
            time.sleep(0.08)
    except Exception:
        pass
    finally:
        J.FALANDO.clear()
    if estava_dormindo:
        estado("falando", "⏰  Lembrete", texto)
    J.falar(frase)
    if estava_dormindo and E.modo == "falando":
        time.sleep(2)                              # deixa o lembrete na tela um pouquinho
        estado("dormindo", "", "")


def avisar(texto):
    """Avisos que o Orion dá sozinho (chuva, disco cheio, versão nova, notificação, instalação pronta)."""
    J.log(f"aviso: {texto}")
    estava_dormindo = E.modo == "dormindo"
    if estava_dormindo:
        estado("falando", "🔔  Aviso", texto)
        if config.SONS:
            SONS.tocar("abrir", esperar=True)
    J.falar(texto)
    if estava_dormindo and E.modo == "falando":
        time.sleep(1.5)
        estado("dormindo", "", "")
        if config.SONS:
            SONS.tocar("fechar")


def traduzir_ao_vivo(ouvido):
    """Modo tradutor: cada fala é traduzida e repetida no outro idioma, até 'para de traduzir'."""
    X = J.EXTRAS
    nome = X.IDIOMAS[X.TRADUTOR["idioma"]][1]
    J.log(f"modo tradutor ligado ({nome})")
    while X.TRADUTOR["ativo"] and not E.sair and not E.dispensar:
        estado("ouvindo", "", f"🌐  Tradutor português ⇄ {nome}… diga “para de traduzir” para sair")
        wav = esperar_fala(ouvido, 90)
        if not wav:
            break                                        # 90 s sem ninguém falar: encerra
        estado("pensando", "…")
        try:
            texto = J.transcrever(wav, idioma=None)
        except Exception as e:
            J.log(f"tradutor: {e!r}")
            continue
        if not texto:
            continue
        if re.fullmatch(X.PARAR_TRADUTOR, re.sub(r"[^\w ]", "", J._normalizar(texto)).strip()):
            break
        try:
            traducao, voz = X.traduzir(texto, J.IDIOMA_OUVIDO[0])
        except Exception as e:
            J.log(f"tradutor: {e!r}")
            traducao, voz = "", None
        if not traducao:
            continue
        estado("falando", texto, traducao)
        J.VOZ_TEMP["voz"] = voz
        try:
            J.falar(traducao)
        finally:
            J.VOZ_TEMP.clear()
    X.TRADUTOR["ativo"] = False
    J.log("modo tradutor desligado")
    estado("falando", "", "Modo tradutor desligado.")
    J.falar("Modo tradutor desligado.")


def iniciar_atalho():
    """Tecla de atalho global (ex: Ctrl+Alt+O) para chamar ou esconder o Orion."""
    combo = (config.ATALHO_CHAMAR or "").lower().replace(" ", "")
    if not combo:
        return
    mods, vk = 0x4000, 0                           # 0x4000 = não repetir segurando a tecla
    for parte in combo.split("+"):
        if parte in ("ctrl", "control"):
            mods |= 0x2
        elif parte == "alt":
            mods |= 0x1
        elif parte == "shift":
            mods |= 0x4
        elif parte in ("win", "windows"):
            mods |= 0x8
        elif parte in ("espaco", "space"):
            vk = 0x20
        elif re.fullmatch(r"f([1-9]|1[0-2])", parte):
            vk = 0x70 + int(parte[1:]) - 1
        elif len(parte) == 1 and parte.isalnum():
            vk = ord(parte.upper())
    if not vk:
        J.log(f"atalho inválido: {config.ATALHO_CHAMAR}")
        return

    def rodar():
        u = ctypes.windll.user32
        if not u.RegisterHotKey(None, 1, mods, vk):
            J.log(f"atalho {config.ATALHO_CHAMAR} já está em uso por outro programa")
            return
        J.log(f"atalho {config.ATALHO_CHAMAR} ativo")
        msg = wintypes.MSG()
        while u.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
            if msg.message == 0x0312:              # apertou o atalho
                if E.modo == "dormindo":
                    E.chamado = True
                else:
                    E.dispensar = True             # apertou de novo com o orb aberto: esconde
    threading.Thread(target=rodar, daemon=True).start()


FALA_VELHA = 5.0   # segundos: falas mais antigas que isso (fila acumulada) são descartadas


_AVISO_CHAVE = [0.0]
_ASSISTENTE_ABERTO = [None]


def abrir_configuracao_inicial():
    """Abre o "Vamos configurar o seu Orion" (só uma janela por vez). Roda na thread da interface."""
    janela = _ASSISTENTE_ABERTO[0]
    try:
        if janela is not None and janela.winfo_exists():
            janela.deiconify()
            janela.lift()
            janela.focus_force()
            return
    except Exception:
        pass
    try:
        import orion_config_ui
        _ASSISTENTE_ABERTO[0] = orion_config_ui.configurar_orion(APP)
    except Exception as e:
        J.log(f"erro na configuração inicial: {e!r}")


def sem_chave():
    """Sem a chave do Groq ele não entende a voz: avisa (no máximo 1x por minuto) e abre a configuração."""
    if J.CHAVE:
        return False
    if time.time() - _AVISO_CHAVE[0] > 60:
        _AVISO_CHAVE[0] = time.time()
        msg = "Falta a sua chave grátis do Groq. Abri a configuração para você colar."
        estado("falando", "", msg)
        J.falar(msg)
        estado("dormindo", "", "")
        if APP:
            APP.root.after(0, abrir_configuracao_inicial)
    return True


def loop_voz():
    if J.PORTEIRO is None:
        J.PORTEIRO = J.Porteiro()
    ouvido = J.Ouvido()
    if APP:
        APP.ouvido = ouvido
    J.RECURSOS.iniciar_relogio(avisar_lembrete)
    J.EXTRAS.iniciar_vigia(avisar)
    threading.Thread(target=BARRA.ao_iniciar_orion, daemon=True).start()   # barra do Orion (se estiver ligada)
    estado("falando", "", f"{config.NOME_ASSISTENTE} online.")
    J.falar(f"{config.NOME_ASSISTENTE} online.")
    estado("dormindo", "", "")
    J.log("app iniciado")
    J.preparar_em_segundo_plano()
    while not E.sair:
        try:
            if E.chamado:
                E.chamado = False
                if not sem_chave():
                    sessao(ouvido, "")
                continue
            fala = ouvido.proxima_fala(espera=0.3)
            if not fala or E.pausado:
                continue
            if time.time() - fala.fim > FALA_VELHA:          # ficou presa na fila: já passou da hora
                continue
            nivel = None
            porteiro = J.PORTEIRO
            if porteiro and porteiro.pronto and fala.local is not None:
                nivel = porteiro.nivel(fala.local)
                if not nivel:
                    continue                                  # não ouviu "Orion": nem manda para a internet
            if not J.CHAVE:                                   # sem chave não dá para entender a fala
                if nivel == "forte":
                    sem_chave()
                continue
            if not J.EXTRAS.e_o_dono(fala.wav):              # "só obedecer minha voz" (desligado = sempre passa)
                continue
            texto = transcrever_seguro_forcado(fala.wav) if nivel == "forte" else \
                transcrever_seguro(fala.wav, J.DICA_MINTAKA if porteiro and porteiro.pronto
                                   and porteiro.ouviu_mintaka(fala.local) else "")
            comando = J.separar_comando(texto) if texto else None
            if comando is None and nivel == "forte" and texto and not J.parece_chamada(texto):
                J.log("ignorado (detector local achou 'Orion', mas o Whisper escreveu outra coisa)")
            elif comando is None and nivel == "forte":        # o detector local ouviu "ei Orion" com certeza
                comando = J.tirar_chamada(texto) if texto else ""
                J.log(f"ATIVADO pelo detector local ('{fala.local}'); o Whisper escreveu: {texto}")
            elif comando is not None:
                J.log(f"ATIVADO por: {texto}" + (f"  [local: {fala.local}]" if fala.local else ""))
            if comando is None:
                continue
            sessao(ouvido, comando)
        except Exception as e:
            J.log(f"erro no loop de voz: {e!r}")
            estado("dormindo", "", "")
            time.sleep(1)


def transcrever_seguro_forcado(wav):
    try:
        return J.transcrever(wav, forcar=True)
    except J.RateLimitError:
        return transcrever_seguro(wav)
    except Exception as e:
        J.log(f"erro ao transcrever: {e!r}")
        return ""


from orion_tema import tema, mistura, icone_imagem  # noqa: E402

CHAVE_TRANSP = "#010203"

ENTRADA = 0.55   # segundos subindo da barra de tarefas
SAIDA = 0.30     # segundos afundando de volta
ENTRADA_GAL = 0.8   # galáxia: "big bang" do centro para fora
SAIDA_GAL = 0.55    # galáxia: implode girando para o núcleo


def ease_out_back(p):
    """Sobe passando um pouquinho do ponto e volta (o 'quique')."""
    c1 = 1.9
    return 1 + (c1 + 1) * (p - 1) ** 3 + c1 * (p - 1) ** 2


def ease_in(p):
    return p * p


# ============================================================
#  TELA
# ============================================================
class App:
    def __init__(self):
        self.ouvido = None
        self.nivel = 0.0
        self.visivel = False
        self.alpha = 0.0
        self.ultimo_ativo = 0.0
        self.aneis = []
        self.ultimo_anel = 0.0
        self.rot = -0.12
        self.legenda_atual = None
        self.bandeja = None
        self.t_entrada = 0.0
        self.t_saida = None
        self.pulso_feito = True
        self.escala = 1.0
        self.desloc_atual = None
        self.t_alvo = None        # compasso da animação
        self.fator = 1.0          # 1 = normal; maior quando está no centro da Área de Trabalho
        self.central = False
        self.gal = None           # visual "Galáxia" (opcional)
        self.gal_janela = None
        self.gal_falhou = False
        self.menu_pedido = False

        r = self.root = tk.Tk()
        r.title("ORION_OVERLAY")
        r.overrideredirect(True)
        r.attributes("-topmost", True)
        r.configure(bg=CHAVE_TRANSP)
        r.attributes("-transparentcolor", CHAVE_TRANSP)
        r.attributes("-alpha", 0.0)
        self.c = tk.Canvas(r, bg=CHAVE_TRANSP, highlightthickness=0)
        self.c.pack()
        self.construir()
        r.update()

        # não rouba o foco, não aparece na barra de tarefas nem no Alt+Tab
        self.hwnd = ctypes.windll.user32.GetParent(r.winfo_id())
        estilo = ctypes.windll.user32.GetWindowLongW(self.hwnd, -20)
        ctypes.windll.user32.SetWindowLongW(self.hwnd, -20, estilo | 0x08000000 | 0x00000080 | 0x00000008)
        self._mostrar(False)

        self.menu = tk.Menu(r, tearoff=0)
        self.menu.add_command(label="Configurações", command=self.abrir_config)
        self.menu.add_command(label="Pausar escuta", command=self.alternar_pausa)
        self.menu.add_separator()
        self.menu.add_command(label="Sair do Mintaka", command=lambda: setattr(E, "sair", True))
        self.c.bind("<Button-3>", lambda e: self.menu.tk_popup(e.x_root, e.y_root))
        self.c.bind("<Button-1>", lambda e: setattr(E, "dispensar", True))   # clicou = dispensar

        r.after(30, self.quadro)

    # ---------- montagem (uma vez; depois só move) ----------
    def construir(self):
        c = self.c
        c.delete("all")
        s = self.s = float(config.TAMANHO_BOLINHA) * self.fator
        self.R = 58 * s
        f = min(s, 1.4)                       # a legenda cresce só até um limite (orb gigante = letra normal)
        self.W = int(max(2 * self.R + 20, 340 * f))
        self.cx = self.W / 2
        self.cy = self.R + 8
        self.H = int(self.cy + self.R + 12 + 150 * f)
        c.configure(width=self.W, height=self.H)
        self._posicionar()
        T = self.T = tema()

        def oval(**kw):
            return c.create_oval(0, 0, 0, 0, **kw)

        # Orb "Leve": poucas peças e quase todas só mudam de posição (o mais leve possível no tkinter)
        self.i_painel = oval(fill=T["painel"], outline="")
        self.i_glow = [oval(fill=T["painel"], outline="") for _ in range(3)]          # brilho interno
        self.i_aneis = [oval(outline=T["acento"], width=max(1, 1.4 * s), state="hidden") for _ in range(3)]
        self.i_ondas = [c.create_polygon(0, 0, 0, 0, 0, 0, smooth=True, fill="", outline=cor,
                                         width=max(1, w * s)) for cor, w in ((T["acento2"], 1.3), (T["acento"], 2.0))]
        self.i_nucleo = oval(fill=mistura(T["quente"], "#ffffff", 0.35), outline="")
        self.i_arcos = [c.create_arc(0, 0, 0, 0, style="arc", outline=cor, width=max(1, 2.4 * s), extent=ext,
                                     state="hidden") for cor, ext in ((T["acento"], 70), (T["acento2"], 40))]
        self.i_borda = c.create_arc(0, 0, 0, 0, style="arc", outline=T["borda"], width=max(1, 1.6 * s),
                                    start=90, extent=359.9)
        self.p_in_atual, self.p_out_atual = 1.0, 0.0
        self.n_ant = 0.0
        # legenda
        self.i_leg_fundo = c.create_polygon(0, 0, 0, 0, 0, 0, smooth=True, fill=T["painel"], outline=T["borda"],
                                            width=1.5, state="hidden")
        self.i_leg1 = c.create_text(0, 0, text="", fill="#9fb0cf", anchor="n", justify="center",
                                    font=("Segoe UI", max(8, int(9 * f))), state="hidden")
        self.i_leg2 = c.create_text(0, 0, text="", fill="#eef4ff", anchor="n", justify="center",
                                    font=("Segoe UI", max(8, int(10 * f))), state="hidden")
        self._cache = {}
        self._cw = str(c)                       # nome do canvas no Tcl (para o desenho em lote)
        self.legenda_atual = None
        tk_hwnd = getattr(self, "hwnd", None)
        if self._galaxia_ligada():
            try:
                import orion_galaxia
                if self.gal_janela is None:           # criada uma vez só e reaproveitada
                    self.gal_janela = orion_galaxia.JanelaTransparente(
                        ao_clicar=lambda: setattr(E, "dispensar", True),
                        ao_clicar_direito=lambda: setattr(self, "menu_pedido", True))
                if self.gal is None:
                    self.gal = orion_galaxia.Galaxia()
                self.gal.construir(s, T)
                self.W, self.H, self.cx, self.cy = self.gal.W, self.gal.H, self.gal.cx, self.gal.cy
                self._posicionar()
                if tk_hwnd:
                    ctypes.windll.user32.ShowWindow(tk_hwnd, 0)     # a bolinha fica escondida
            except Exception as e:
                self._desligar_galaxia(e)
        else:
            if self.gal_janela:
                self.gal_janela.esconder()
            if tk_hwnd and self.visivel:
                ctypes.windll.user32.ShowWindow(tk_hwnd, 4)

    def _galaxia_ligada(self):
        return getattr(config, "VISUAL", "") == "galaxia" and not self.gal_falhou

    def _desligar_galaxia(self, erro):
        """Se a galáxia der qualquer problema, volta para o orb normal (e anota no log)."""
        J.log(f"visual galáxia desligado por erro: {erro!r}")
        self.gal_falhou = True
        try:
            if self.gal_janela:
                self.gal_janela.esconder()
        except Exception:
            pass
        self.gal = None
        self.construir()

    def _cfg(self, item, **kw):
        """itemconfig só quando muda (mais leve)."""
        chave = tuple(sorted(kw.items()))
        if self._cache.get(item) != chave:
            self._cache[item] = chave
            self.c.itemconfigure(item, **kw)

    # ---------- janela ----------
    def _area_util(self):
        area = wintypes.RECT()
        ctypes.windll.user32.SystemParametersInfoW(0x30, 0, ctypes.byref(area), 0)
        return area

    def _conferir_tela(self, t):
        """Se a resolução ou a barra de tarefas mudou, recentraliza (2x por segundo, só com ele aberto)."""
        if t - getattr(self, "_ultima_conferida", 0) < 0.5:
            return
        self._ultima_conferida = t
        a = self._area_util()
        agora = (a.left, a.top, a.right, a.bottom)
        if agora != getattr(self, "_area_vista", agora):
            J.log(f"tela mudou para {agora}: reposicionando")
            self._posicionar()
        self._area_vista = agora

    def _posicionar(self):
        area = self._area_util()
        self._area_vista = (area.left, area.top, area.right, area.bottom)
        self.base_x = (area.left + area.right) // 2 - self.W // 2
        if self.central:     # orb no meio da tela (a legenda fica embaixo dele)
            self.base_y = (area.top + area.bottom) // 2 - int(self.cy)
        else:                # acima da barra de tarefas
            self.base_y = area.bottom - self.H - 6
        self.root.geometry(f"{self.W}x{self.H}+{self.base_x}+{self.base_y}")
        self.desloc_atual = (0, 0)

    def _deslocar(self, dy, dx=0):
        d = (int(dx), int(dy))
        if d != self.desloc_atual:
            self.desloc_atual = d
            self.root.geometry(f"+{self.base_x + d[0]}+{self.base_y + d[1]}")

    def _escolher_modo(self):
        """Na Área de Trabalho (sem programas na frente) -> grande no centro; senão, normal na barra."""
        central = bool(config.ORB_CENTRAL) and J.area_de_trabalho_visivel()
        fator = float(config.TAMANHO_CENTRAL) if central else 1.0
        if central != self.central or fator != self.fator:
            self.central, self.fator = central, fator
            self.construir()

    def _mostrar(self, sim):
        if sim:
            self._posicionar()
            if not (self._galaxia_ligada() and self.gal):       # na galáxia quem aparece é a outra janela
                ctypes.windll.user32.ShowWindow(self.hwnd, 4)          # mostra sem ativar
                ctypes.windll.user32.SetWindowPos(self.hwnd, -1, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010)
        else:
            ctypes.windll.user32.ShowWindow(self.hwnd, 0)
            if self.gal_janela:
                try:
                    self.gal_janela.esconder()
                except Exception:
                    pass
            self.aneis.clear()
        self.visivel = sim

    def _alpha(self, valor):
        """Só muda a transparência da janela quando o valor muda (evita 30 chamadas por segundo à toa)."""
        if valor != getattr(self, "_alpha_atual", None):
            self._alpha_atual = valor
            self.root.attributes("-alpha", valor)

    def alternar_pausa(self):
        E.pausado = not E.pausado
        try:
            self.menu.entryconfig(1, label="Retomar escuta" if E.pausado else "Pausar escuta")
        except Exception:
            pass
        J.log("escuta pausada" if E.pausado else "escuta retomada")

    def abrir_config(self):
        try:
            import orion_config_ui
            orion_config_ui.abrir(self, E)
        except Exception as e:
            J.log(f"erro ao abrir configurações: {e!r}")

    # ---------- animação ----------
    def _nivel_alvo(self, t, modo):
        if modo == "ouvindo" and self.ouvido and self.ouvido.ruido is not None:
            ruido = max(self.ouvido.ruido, 80)
            return max(0.0, min(1.0, (self.ouvido.nivel - ruido) / (ruido * 5 + 900)))
        if modo == "falando":
            fala = J.estado_da_fala()            # segue as palavras de verdade da voz
            if fala:
                return fala[0]
            return 0.35 + 0.45 * abs(math.sin(t * 8.5)) * (0.6 + 0.4 * math.sin(t * 2.3)) + random.uniform(0, 0.08)
        if modo == "pensando":
            return 0.15 + 0.05 * math.sin(t * 3)
        return 0.1

    def quadro(self):
        """Laço da animação num compasso fixo: o próximo quadro é marcado pela hora certa,
        não "X ms depois de terminar" (assim não acumula atraso nem fica irregular)."""
        try:
            self._quadro()
            modo = E.modo
            BARRA_ESTADO.enviar(modo, self._nivel_alvo(time.perf_counter(), modo) if modo == "falando" else 0.0)
        except Exception as e:
            J.log(f"erro na animação: {e!r}")
        if E.sair:
            if not getattr(self, "_barra_parada", False):
                self._barra_parada = True
                # a barra é do Orion: fecha junto (e a do Windows volta)
                threading.Thread(target=BARRA.parar, daemon=True).start()
            self.root.after(600, self.root.destroy)
            return
        agora = time.perf_counter()
        if not self.visivel:
            self.t_alvo = None
            self.root.after(100, self.quadro)
            return
        if self.gal is not None and self._galaxia_ligada():
            intervalo = 1 / 40 if self.gal.custo < 0.012 else 1 / 30      # 40 fps se o PC aguenta
        else:
            intervalo = 1 / 40
        if self.t_alvo is None or agora - self.t_alvo > 0.1:              # começou agora ou atrasou muito
            self.t_alvo = agora
        self.t_alvo += intervalo
        if self.t_alvo < agora:                                            # pula o quadro perdido em vez de correr
            self.t_alvo = agora + intervalo / 2
        self.root.after(max(1, int((self.t_alvo - agora) * 1000)), self.quadro)

    def _quadro(self):
        if _PEDIDO_CONFIG.exists():          # abriram o Orion.exe de novo (ou a barra pediu) -> mostra as Configurações
            pagina = ""
            try:
                pagina = _PEDIDO_CONFIG.read_text(encoding="utf-8").strip()
                _PEDIDO_CONFIG.unlink()
            except Exception:
                pass
            if pagina == "reiniciar":           # pedido da barra (menu da bolinha / do Iniciar)
                reiniciar_orion()
                return
            E.abrir_config = pagina if pagina and pagina not in ("1", "ide", "orion_code") else True
        if E.pedir_pausa:
            E.pedir_pausa = False
            self.alternar_pausa()
        if E.abrir_config:
            pagina = E.abrir_config if isinstance(E.abrir_config, str) else None
            E.abrir_config = False
            self.abrir_config()
            if pagina:
                try:
                    import orion_config_ui as U
                    if U._janela is not None:
                        U._janela.mostrar(pagina)
                except Exception:
                    pass
        if self.menu_pedido:                 # clique direito na galáxia
            self.menu_pedido = False
            self.menu.tk_popup(*self.root.winfo_pointerxy())
        t = time.time()
        modo = E.modo
        if modo == "dormindo" and t < E.previa_ate:
            modo = "falando"
        ativo = modo != "dormindo"
        if ativo and not self.visivel:
            self._escolher_modo()
            self._mostrar(True)
            self.t_entrada, self.t_saida, self.pulso_feito = t, None, False
            self.nivel = 0.0
        if not self.visivel:
            return
        if ativo:
            self.t_saida = None
        elif self.t_saida is None:
            self.t_saida = t
        self._conferir_tela(t)

        galaxia = self._galaxia_ligada() and self.gal is not None
        # --- entrada: sobe da barra de tarefas com um quique ---
        p_in = min(1.0, (t - self.t_entrada) / (ENTRADA_GAL if galaxia else ENTRADA))
        e_in = ease_out_back(p_in)
        # --- saída: afunda e some ---
        p_out = min(1.0, (t - self.t_saida) / (SAIDA_GAL if galaxia else SAIDA)) if self.t_saida else 0.0
        if p_out >= 1.0:
            self._alpha(0.0)
            self._mostrar(False)
            return
        e_out = ease_in(p_out)
        sobe = 46 * self.s
        flutua_y = flutua_x = 0.0
        if self.central:      # flutuando no meio da tela: sobe e desce devagar e balança de leve
            flutua_y = math.sin(t * 1.5) * 9 * self.s + math.sin(t * 0.55) * 4 * self.s
            flutua_x = math.sin(t * 0.8 + 1.0) * 5 * self.s
            self.rot += math.sin(t * 0.9) * 0.0015          # a constelação "balança" junto
        desloc_y = (1 - e_in) * sobe + e_out * sobe * 0.7 + flutua_y
        alpha = round(min(1.0, p_in * 2.2) * (1 - e_out), 2)
        if galaxia:              # a própria galáxia anima a entrada/saída; a janela só sobe um pouquinho
            desloc_y = (1 - ease_out_back(p_in)) * sobe * 0.35 + flutua_y
            alpha = round(min(1.0, p_in * 5) * (1 - p_out ** 3), 2)
        if not galaxia:
            self._deslocar(desloc_y, flutua_x)
            self._alpha(alpha)
        respira = 1 + 0.02 * math.sin(t * 2.4)                      # pulsando devagar
        self.escala = max(0.3, (0.55 + 0.45 * e_in) * (1 - 0.45 * e_out) * respira)
        self.p_in_atual, self.p_out_atual = p_in, p_out

        # pulso de luz quando termina de chegar
        if p_in >= 1.0 and not self.pulso_feito:
            self.pulso_feito = True
            self.aneis += [t, t - 0.18, t - 0.36]
            self.nivel = max(self.nivel, 0.9)

        alvo = self._nivel_alvo(t, modo if ativo else "dormindo")
        # suavização pelo tempo real entre quadros (mesma "maciez" a 30 ou 40 fps)
        dt = max(0.001, min(0.1, t - getattr(self, "t_nivel", t - 0.03)))
        self.t_nivel = t
        k = 22 if alvo > self.nivel else 8                    # sobe rápido, desce devagar
        self.nivel += (alvo - self.nivel) * (1 - math.exp(-k * dt))
        modo_desenho = modo if ativo else "dormindo"
        if galaxia:
            try:
                l1, l2, revelar = self._textos_legenda(modo_desenho)
                img = self.gal.desenhar(t, modo_desenho, self.nivel, 1 + 0.015 * math.sin(t * 2.4), l1, l2,
                                        entrada=p_in, saida=p_out, revelar=revelar)
                self.gal_janela.mostrar(img, self.base_x + int(flutua_x), self.base_y + int(desloc_y), alpha)
            except Exception as e:
                self._desligar_galaxia(e)
                self._mostrar(True)
            return
        self.desenhar(t, modo_desenho)

    def desenhar(self, t, modo):
        """Orb Leve: disco de vidro escuro, anel de onda que segue a voz, spinner ao pensar."""
        cx, cy, T = self.cx, self.cy, self.T
        lote = self._lote = []                 # tudo vira UM comando para o tkinter (bem mais leve e liso)
        co, cfg = self._co, self._cfg_lote
        n = max(0.0, min(1.0, self.nivel))
        R = self.R * self.escala
        q = round(n * 20) / 20                                   # cor muda em degraus (menos itemconfigure)
        co(self.i_painel, cx - R, cy - R, cx + R, cy + R)

        # brilho interno respirando com a voz
        for k, (item, raio, base, ganho, cor) in enumerate(zip(
                self.i_glow, (0.80, 0.58, 0.36), (0.06, 0.11, 0.17), (0.12, 0.20, 0.36),
                (T["acento"], T["acento"], mistura(T["acento"], "#ffffff", 0.35)))):
            rr = R * raio * (1 + 0.05 * q + 0.015 * math.sin(t * 1.6 + k))
            co(item, cx - rr, cy - rr, cx + rr, cy + rr)
            cfg(item, fill=mistura(T["painel"], cor, round(base + ganho * q, 2)))

        # anel de onda: duas linhas fechadas que se deformam com a intensidade da voz
        amp = R * (0.025 + 0.17 * n) * (1.6 - 0.6 * self.p_in_atual)
        vel = {"pensando": 0.6, "falando": 1.3, "ouvindo": 1.0}.get(modo, 0.7)
        for k, item in enumerate(self.i_ondas):
            base = R * (0.60 - 0.04 * k)
            fase = t * vel + k * 1.7
            a = amp * (0.7 if k == 0 else 1.0)
            pts = []
            for i in range(48):
                th = i * 0.1308997                                # 2*pi/48
                r = base + a * (0.55 * math.sin(3 * th + fase * 2.1) + 0.3 * math.sin(5 * th - fase * 3.3)
                                + 0.15 * math.sin(8 * th + fase * 5.0))
                pts += (cx + r * math.cos(th), cy + r * math.sin(th))
            co(item, *pts)

        # núcleo
        rn = R * (0.07 + 0.07 * n)
        co(self.i_nucleo, cx - rn, cy - rn, cx + rn, cy + rn)

        # spinner quando está pensando
        for k, item in enumerate(self.i_arcos):
            if modo == "pensando":
                rr = R * (0.84 - 0.08 * k)
                co(item, cx - rr, cy - rr, cx + rr, cy + rr)
                lote.append(f"{self._cw} itemconfigure {item} -start {(-t * 260 if k == 0 else t * 170) % 360:.1f}")
                cfg(item, state="normal")
            else:
                cfg(item, state="hidden")

        # ondas saindo a cada "batida" da voz
        batida = n > (0.3 if modo == "ouvindo" else 0.7) and self.n_ant <= (0.3 if modo == "ouvindo" else 0.7)
        if modo in ("ouvindo", "falando") and batida and t - self.ultimo_anel > 0.25:
            self.aneis.append(t)
            self.ultimo_anel = t
        self.n_ant = n
        self.aneis = sorted(b for b in self.aneis if t - b < 0.9)[-len(self.i_aneis):]
        for k, item in enumerate(self.i_aneis):
            if k < len(self.aneis):
                idade = (t - self.aneis[k]) / 0.9
                rr = R * (0.62 + 0.36 * (1 - (1 - idade) ** 3))
                co(item, cx - rr, cy - rr, cx + rr, cy + rr)
                cfg(item, state="normal", outline=mistura(T["acento"], T["painel"], round(idade, 1)))
            else:
                cfg(item, state="hidden")

        # borda: se "desenha" ao abrir e se recolhe ao fechar
        varre = 359.9 * min(1.0, self.p_in_atual * 1.3) * (1 - self.p_out_atual)
        rb = R - 1
        co(self.i_borda, cx - rb, cy - rb, cx + rb, cy + rb)
        lote.append(f"{self._cw} itemconfigure {self.i_borda} -extent {max(0.1, varre):.2f} "
                    f"-start {90 - t * 20 * (1 - self.p_in_atual):.2f}")
        cfg(self.i_borda, outline=mistura(T["borda"], T["acento"], round(0.2 + 0.8 * q, 2)))
        if lote:
            self.c.tk.eval("\n".join(lote))
        self._legenda(modo)

    def _co(self, item, *pontos):
        self._lote.append(f"{self._cw} coords {item} " + " ".join(f"{v:.1f}" for v in pontos))

    def _cfg_lote(self, item, **kw):
        """Como _cfg (só quando muda), mas entra no lote do quadro."""
        chave = tuple(sorted(kw.items()))
        if self._cache.get(item) != chave:
            self._cache[item] = chave
            self._lote.append(f"{self._cw} itemconfigure {item} " + " ".join(f"-{k} {{{v}}}" for k, v in kw.items()))

    def _paginas(self, texto, limite=175):
        """Divide uma resposta longa em páginas que cabem na legenda (de preferência no fim das frases)."""
        if getattr(self, "_pag_cache", (None,))[0] == texto:
            return self._pag_cache[1]
        paginas, atual = [], ""
        for frase in re.split(r"(?<=[.!?…;:])\s+", texto.strip()):
            for palavra in frase.split():
                if atual and len(atual) + 1 + len(palavra) > limite:
                    paginas.append(atual)
                    atual = palavra
                else:
                    atual = (atual + " " + palavra).strip()
            if atual and len(atual) > limite * 0.55:             # frase terminou e a página já está boa
                paginas.append(atual)
                atual = ""
        if atual:
            paginas.append(atual)
        paginas = paginas or [texto]
        self._pag_cache = (texto, paginas)
        return paginas

    def _textos_legenda(self, modo):
        """(linha de cima, resposta, quanto da resposta já foi falado 0-1)."""
        l1, l2, revelar = "", "", 1.0
        if config.MOSTRAR_LEGENDA:
            if E.voce and E.voce != "…":
                l1 = E.voce
            if E.resposta:
                l2 = E.resposta
            if not l1 and not l2 and modo == "ouvindo":
                l1 = "Pode falar…"
        l1 = l1 if len(l1) <= 120 else l1[:117] + "…"
        if len(l2) > 180:
            # resposta longa: mostra a página que está sendo falada agora (antes mostrava só o começo)
            paginas = self._paginas(l2)
            fala = J.estado_da_fala() if modo == "falando" else None
            pos = (fala[1] if fala else 0.0) * len(l2)
            inicio = 0
            for k, pg in enumerate(paginas):
                fim = inicio + len(pg) + 1
                if pos < fim or k == len(paginas) - 1:
                    revelar = max(0.0, min(1.0, (pos - inicio) / max(1, len(pg)))) if fala else 1.0
                    l2 = pg if len(paginas) == 1 or k == len(paginas) - 1 else pg + " …"
                    if k:
                        l1 = ""                                       # nas páginas seguintes, só a resposta
                    break
                inicio = fim
        elif modo == "falando":
            fala = J.estado_da_fala()
            revelar = fala[1] if fala else 1.0
        return l1, l2, revelar

    def _legenda(self, modo):
        c = self.c
        l1, l2, _ = self._textos_legenda(modo)
        if (l1, l2) == self.legenda_atual:
            return
        self.legenda_atual = (l1, l2)
        if not l1 and not l2:
            for i in (self.i_leg_fundo, self.i_leg1, self.i_leg2):
                self._cfg(i, state="hidden")
            return
        largura = min(self.W - 24, int(440 * min(self.s, 1.4)))
        topo = self.cy + self.R + 10
        x1, x2 = self.cx - largura / 2, self.cx + largura / 2
        y = topo + 9
        for item, texto in ((self.i_leg1, l1), (self.i_leg2, l2)):
            if texto:
                c.coords(item, self.cx, y)
                c.itemconfigure(item, text=texto, width=largura - 24)
                self._cfg(item, state="normal")
                caixa = c.bbox(item)
                y = (caixa[3] if caixa else y + 18) + 4
            else:
                c.itemconfigure(item, text="")
                self._cfg(item, state="hidden")
        fundo = min(y + 6, self.H - 2)
        r = 14
        pts = [x1 + r, topo, x2 - r, topo, x2, topo, x2, topo + r, x2, fundo - r, x2, fundo,
               x2 - r, fundo, x1 + r, fundo, x1, fundo, x1, fundo - r, x1, topo + r, x1, topo]
        c.coords(self.i_leg_fundo, *pts)
        self._cfg(self.i_leg_fundo, state="normal")

    def reconstruir(self):
        """Depois de mudar tema/tamanho nas Configurações."""
        self.construir()


def reiniciar_orion():
    """Abre uma cópia nova do Orion (que espera esta fechar) e fecha esta. A barra fecha junto e a nova abre de novo."""
    import subprocess
    try:
        subprocess.Popen([sys.executable, str(Path(__file__).resolve()), "--esperar", str(os.getpid())],
                         cwd=str(Path(__file__).resolve().parent),
                         creationflags=0x00000008 | 0x00000200)   # DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    except Exception as e:
        J.log(f"não consegui reiniciar: {e!r}")
        return False
    J.log("reiniciando o Mintaka")
    E.sair = True
    return True


# ============================================================
#  ÍCONE PERTO DO RELÓGIO
# ============================================================
def iniciar_bandeja():
    try:
        import pystray
        img = icone_imagem(ctypes.windll.user32.GetSystemMetrics(49))      # tamanho do ícone da bandeja neste zoom
    except Exception:
        J.log("ícone da bandeja indisponível (pystray/pillow não instalados)")
        return None

    def chamar(icon, item):
        E.chamado = True

    def configs(icon, item):
        E.abrir_config = True

    def pausar(icon, item):
        E.pedir_pausa = True

    def sair(icon, item):
        SONS.tocar("desligar", esperar=True)
        E.sair = True
        icon.stop()

    def reiniciar(icon, item):
        if reiniciar_orion():
            icon.stop()

    menu = pystray.Menu(
        pystray.MenuItem("Falar com o Mintaka", chamar, default=True),
        pystray.MenuItem("Configurações", configs),
        pystray.MenuItem(lambda i: "Retomar escuta" if E.pausado else "Pausar escuta", pausar),
        pystray.Menu.SEPARATOR,
        pystray.MenuItem("Reiniciar o Mintaka", reiniciar),
        pystray.MenuItem("Sair", sair),
    )

    class Icone(pystray.Icon):
        def _on_notify(self, wparam, lparam):
            if lparam == 0x405:                  # NIN_BALLOONUSERCLICK: clicou na notificação de versão nova
                E.abrir_config = "sobre"
            else:
                super()._on_notify(wparam, lparam)

    icone = Icone("orion", img, J.CAMINHOS.NOME, menu)
    threading.Thread(target=icone.run, daemon=True).start()

    def notificar(titulo, texto):
        try:
            icone.notify(texto, titulo)
            return True
        except Exception as e:
            J.log(f"notificação: {e!r}")
            return False
    J.EXTRAS.NOTIFICAR[0] = notificar
    return icone


# ============================================================
def _corrigir_atalho_inicio():
    """Se 'Abrir com o Windows' estava ligado na versão antiga, aponta o atalho para o Orion.exe."""
    try:
        import orion_config_ui
        if orion_config_ui.iniciar_com_windows_ativo():
            orion_config_ui.definir_iniciar_com_windows(True)
            J.log("atalho de inicialização atualizado para o Orion.exe")
    except Exception as e:
        J.log(f"não consegui atualizar o atalho de inicialização: {e!r}")


if __name__ == "__main__":
    # Animação lisa: o relógio do Windows passa a acordar o programa a cada 1 ms (em vez de 15,6 ms)
    # e a animação consegue a vez com mais frequência quando outras partes (voz, rede) estão trabalhando.
    try:
        ctypes.windll.winmm.timeBeginPeriod(1)
        import atexit
        atexit.register(lambda: ctypes.windll.winmm.timeEndPeriod(1))
    except Exception:
        pass
    sys.setswitchinterval(0.0005)
    if J.CAMINHOS.MIGROU:
        J.log("pasta reorganizada (app/, dados/, ferramentas/); arquivos velhos em _versao_antiga/")
        threading.Thread(target=_corrigir_atalho_inicio, daemon=True).start()
    APP = App()
    APP.bandeja = iniciar_bandeja()
    APP.E = E
    SONS.preparar()                                # gera os efeitos sonoros em segundo plano
    if not config.ja_escolheu("CONFIGURADO") or not J.CHAVE:   # primeira vez (ou sem chave): "Vamos configurar"
        APP.root.after(1200, abrir_configuracao_inicial)
    iniciar_atalho()
    threading.Thread(target=loop_voz, daemon=True).start()
    try:
        APP.root.mainloop()
    finally:
        J.log("app encerrado")
        try:
            if APP.bandeja:
                APP.bandeja.stop()
        except Exception:
            pass
        try:
            ARQ_PID.unlink()
        except Exception:
            pass
        os._exit(0)
