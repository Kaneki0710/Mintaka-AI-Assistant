"""
Barra de tarefas do Orion (o programa fica em barra/orion_barra.exe, feito em Rust).

- Opcional: só abre se BARRA_ATIVA estiver ligada nas Configurações.
- Customização fica em dados/barra.json (a barra relê sozinha quando o arquivo muda).
- O Orion manda o estado dele (dormindo/ouvindo/pensando/falando + volume da voz) para a bolinha pulsar.
- Se algo der errado, restaurar_windows() devolve a barra do Windows do jeito que estava.
"""
import ctypes
import json
import os
import subprocess
import time

import config
import orion_caminhos as C

EXE = C.RAIZ / "barra" / "orion_barra.exe"
ARQ = C.DADOS / "barra.json"
ARQ_ANTES = C.DADOS / "barra_windows_antes.txt"
WM_ESTADO = 0x8000 + 1
WM_FECHAR = 0x8000 + 2
SEM_JANELA = getattr(subprocess, "CREATE_NO_WINDOW", 0)
MODOS = {"dormindo": 0, "ouvindo": 1, "pensando": 2, "falando": 3}

# Estilos da barra (iguais aos de `usar_preset` em barra/src/config.rs). Cada um define tudo o que muda o
# jeito da barra, senão sobra coisa do estilo anterior (cantos, pontinho, flutuante...). As chaves menu_* são
# o Iniciar que combina com o estilo: só a voz e os plugins usam (`aplicar_preset`); a tela de Estilo usa
# `aplicar_estilo_barra`, que deixa o Iniciar como está.
_BASE = {"mostrar_rotulos": False, "posicao": "baixo", "flutuante": False, "indicador": "linha",
         "dock_sem_topo": False, "dock_lado": "baixo", "opacidade": 255}
PRESETS = {
    # Windows 10: reta, colada na borda, linha embaixo dos apps abertos
    "win10": {
        **_BASE, "estilo": "win10", "alinhamento": "esquerda", "altura": 40, "cantos": 0, "tamanho_icone": 24,
        "cor_fundo": "#101010", "cor_botao_hover": "#2b2b2b", "cor_botao_ativo": "#333333", "linha_topo": False,
        "mostrar_data": True, "menu_posicao": "barra", "menu_formato": "win10",
    },
    "win11": {
        **_BASE, "estilo": "win11", "alinhamento": "centro", "altura": 48, "cantos": 4, "tamanho_icone": 24,
        "cor_fundo": "#1c1c1c", "cor_botao_hover": "#2d2d2d", "cor_botao_ativo": "#2d2d2d", "linha_topo": True,
        "mostrar_data": True, "menu_posicao": "centro", "menu_formato": "win11",
    },
    "classico": {
        **_BASE, "estilo": "win10", "alinhamento": "esquerda", "altura": 40, "mostrar_rotulos": True, "cantos": 0,
        "tamanho_icone": 20, "cor_fundo": "#101010", "cor_botao_hover": "#2b2b2b", "cor_botao_ativo": "#383838",
        "linha_topo": False, "mostrar_data": True, "menu_posicao": "barra", "menu_formato": "win10",
    },
    # dock embaixo (com ampliação) + barra em cima
    "dock": {
        **_BASE, "estilo": "dock", "alinhamento": "centro", "altura": 58, "cantos": 8, "tamanho_icone": 40,
        "cor_fundo": "#1e1f26", "cor_botao_hover": "#2e2f38", "cor_botao_ativo": "#2e2f38", "cantos_barra": 18,
        "margem": 6, "opacidade": 210, "indicador": "ponto", "linha_topo": True, "mac_ampliar": True,
        "mostrar_data": True, "menu_posicao": "centro", "menu_formato": "pesquisa",
    },
    # GNOME: barra preta em cima (Atividades, relógio no meio, bandeja) + dock embaixo sem ampliar
    "gnome": {
        **_BASE, "estilo": "gnome", "alinhamento": "centro", "altura": 56, "cantos": 10, "tamanho_icone": 36,
        "cor_fundo": "#141414", "cor_botao_hover": "#3a3a3a", "cor_botao_ativo": "#3a3a3a", "cantos_barra": 16,
        "margem": 6, "opacidade": 235, "indicador": "ponto", "linha_topo": False, "mac_ampliar": False,
        "topo_altura": 28, "menu_formato": "gnome", "menu_posicao": "centro", "menu_cantos": 12,
    },
    # KDE Plasma: painel flutuante embaixo
    "kde": {
        **_BASE, "estilo": "win10", "alinhamento": "esquerda", "altura": 44, "cantos": 6, "tamanho_icone": 24,
        "flutuante": True, "margem": 6, "cantos_barra": 10, "cor_fundo": "#1b1e24", "cor_botao_hover": "#2c313a",
        "cor_botao_ativo": "#323844", "linha_topo": True, "menu_formato": "kde", "menu_posicao": "barra",
        "menu_cantos": 8, "menu_largura": 640, "menu_altura": 560,
    },
    # Minimal: só uma pílula pequena no meio, do tamanho dos ícones
    "minimal": {
        **_BASE, "estilo": "minimal", "alinhamento": "centro", "altura": 48, "cantos": 8, "tamanho_icone": 26,
        "cor_fundo": "#161616", "cor_botao_hover": "#262626", "cor_botao_ativo": "#2e2e2e", "cantos_barra": 14,
        "margem": 10, "opacidade": 235, "indicador": "ponto", "linha_topo": True, "mac_ampliar": False,
        "menu_formato": "pesquisa", "menu_posicao": "centro", "menu_cantos": 14,
    },
}
ESTILOS_DOCK = ("dock", "gnome", "minimal")     # estilos em que a barra de baixo é um dock
PADRAO = {
    **PRESETS["win10"], "posicao": "baixo", "largura_botao": 170, "cor_destaque": "#60cdff", "cor_texto": "#ffffff",
    "opacidade": 255, "botao_iniciar": True, "orion_na_barra": True, "mostrar_relogio": True,
    "mostrar_segundos": False, "mostrar_area_de_trabalho": True, "substituir_barra_windows": True,
    "atalho_orion": "ctrl+alt+o", "fixados": [], "mostrar_bandeja": True, "animacoes": True,
    "menu_ativo": True, "menu_tecla_windows": True, "menu_largura": 640, "menu_altura": 700, "menu_colunas": 6,
    "menu_mostrar_todos": True, "menu_fixados": [], "usar_destaque_windows": False, "efeito_vidro": False,
    "flutuante": False, "margem": 8, "cantos_barra": 10, "linha_topo": True, "indicador": "linha",
    "mostrar_setinha": True, "velocidade_animacao": 1.0, "orb_tamanho": 30, "orb_respirar": True,
    "ocultos": [], "bandeja_fixos": [],
    "clique_meio_fecha": True, "relogio_12h": False, "mostrar_dia_semana": False, "ocultar_tela_cheia": True,
    "rodinha_troca_janela": False, "agrupar": True, "alt_tab": True, "win_tab": True, "menu_cantos": 10, "menu_opacidade": 251, "menu_pesquisa_web": True,
    "menu_formato": "win11", "menu_buscador": "google", "menu_pesquisa_config": True, "menu_mostrar_recentes": False,
    "menu_recentes": [],
    # pesquisa do Iniciar: arquivos e pastas (igual a Config em barra/src/config.rs)
    "busca_arquivos": True, "busca_subpastas": True, "busca_niveis": 3, "busca_aprender": True,
    "busca_pastas": ["shell:Desktop", "shell:Personal", "shell:Downloads", "shell:My Pictures", "shell:My Music",
                     "shell:My Video"],
    # sino das notificações; notif_avisos troca os avisos do Windows pelos do Orion (só liga se a pessoa quiser)
    "mostrar_notificacoes": True, "notif_avisos": False, "notif_som": True,
    # limpeza automática da memória: ligada, acima de quantos %, de quantos em quantos minutos no mínimo, avisar
    "memoria_auto": False, "memoria_limite": 80, "memoria_intervalo": 10, "memoria_avisar": False,
    "musica": False,             # o que está tocando (o plugin Música liga)
    "mac_ampliar": True, "mac_ampliacao": 1.6, "dock_ocultar": False, "topo_altura": 28, "topo_mostrar_app": True,
    "fonte": "JetBrains Mono",
    "dock_lado": "baixo",        # estilo Dock: "baixo", "esquerda" ou "direita"
    "dock_tela_toda": False,     # estilo Dock: fundo do dock de uma ponta à outra da tela
    "dock_sem_topo": False,      # estilo Dock: sem a barra de cima
    "monitores": "principal",      # barra/dock: "principal" ou "todos" (uma em cada monitor)
    "topo_monitores": "principal",  # barra de cima do estilo Dock: "principal", "todos" ou "nenhum"
    "apps_por_monitor": False,     # em todos os monitores: cada barra mostra só os apps abertos nela
    "monitor_painel": True,      # clique no monitor: painel com gráficos (False = menu simples)   # fonte dos textos da barra (sem ela, a barra usa Segoe UI)
    "topo_monitor": [],   # uso do sistema na barra de cima do estilo Dock (o plugin Monitor do sistema liga)
}


def ler():
    try:
        d = {**PADRAO, **json.loads(ARQ.read_text(encoding="utf-8"))}
    except Exception:
        d = dict(PADRAO)
    if d.get("estilo") == "mac":
        d["estilo"] = "dock"          # nome antigo do estilo Dock
    return d


def salvar(**valores):
    d = ler()
    d.update(valores)
    d["atalho_orion"] = config.ATALHO_CHAMAR or "ctrl+alt+o"
    ARQ.write_text(json.dumps(d, ensure_ascii=False, indent=2), encoding="utf-8")
    return d


def aplicar_preset(nome):
    """Estilo pronto completo: barra e menu Iniciar que combinam com ele."""
    nome = "dock" if nome == "mac" else nome
    return salvar(**PRESETS.get(nome, PRESETS["win10"]))


def aplicar_estilo_barra(nome):
    """Só a barra de um estilo pronto: o menu Iniciar escolhido continua o mesmo."""
    p = PRESETS.get("dock" if nome == "mac" else nome, PRESETS["win10"])
    return salvar(**{k: v for k, v in p.items() if not k.startswith("menu_")})


# o que define o "jeito" de cada barra (cores ficam de fora: o tema pode ter trocado)
_FORMA_BARRA = ("estilo", "posicao", "alinhamento", "mostrar_rotulos", "flutuante", "altura")


def estilo_barra_atual(b=None):
    """Qual estilo pronto tem a barra igual à de agora (None = personalizada)."""
    b = b or ler()
    if b.get("estilo") == "mac":
        return "dock"
    if b.get("estilo") in ESTILOS_DOCK:
        return b["estilo"]      # o dock arruma posição e tamanho sozinho
    for nome, p in PRESETS.items():
        if all(p.get(k, PADRAO.get(k)) == b.get(k) for k in _FORMA_BARRA):
            return nome
    return None


def _janela():
    try:
        return ctypes.windll.user32.FindWindowW("OrionBarra", None)
    except Exception:
        return 0


def rodando():
    return bool(_janela())


def iniciar():
    if not EXE.exists():
        return "Não achei o programa da barra (barra/orion_barra.exe)."
    if rodando():
        return "A barra do Mintaka já está aberta."
    novo = EXE.with_name("orion_barra_novo.exe")   # atualização deixada enquanto a barra estava aberta
    if novo.exists():
        try:
            novo.replace(EXE)
        except OSError:
            pass
    salvar()                                  # garante o arquivo de configuração e o atalho atual
    # --pai: se o Orion fechar (ou travar e morrer), a barra fecha sozinha e devolve a do Windows
    subprocess.Popen([str(EXE), str(ARQ), "--pai", str(os.getpid())], cwd=str(EXE.parent), creationflags=SEM_JANELA)
    return "Barra do Mintaka ligada."


def parar():
    h = _janela()
    if h:
        ctypes.windll.user32.PostMessageW(h, WM_FECHAR, 0, 0)
        for _ in range(20):
            time.sleep(0.1)
            if not rodando():
                break
    if rodando() or _processo_vivo():
        # travou: fecha à força (o Windows libera tudo que era dela)
        subprocess.run(["taskkill", "/IM", EXE.name, "/F"], capture_output=True, creationflags=SEM_JANELA)
        time.sleep(0.3)
    restaurar_windows()
    return "Barra do Mintaka desligada. A do Windows voltou."


class _PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [("dwSize", ctypes.c_ulong), ("cntUsage", ctypes.c_ulong), ("th32ProcessID", ctypes.c_ulong),
                ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", ctypes.c_ulong),
                ("cntThreads", ctypes.c_ulong), ("th32ParentProcessID", ctypes.c_ulong),
                ("pcPriClassBase", ctypes.c_long), ("dwFlags", ctypes.c_ulong), ("szExeFile", ctypes.c_wchar * 260)]


def _processo_vivo():
    """Vê se o orion_barra.exe está rodando direto pelo Windows, sem abrir o tasklist
    (abrir processo a cada poucos segundos fazia o cursor piscar com o "carregando")."""
    try:
        k = ctypes.windll.kernel32
        k.CreateToolhelp32Snapshot.restype = ctypes.c_void_p
        snap = k.CreateToolhelp32Snapshot(0x2, 0)          # TH32CS_SNAPPROCESS
        if not snap or snap == ctypes.c_void_p(-1).value:
            return False
        try:
            e = _PROCESSENTRY32W()
            e.dwSize = ctypes.sizeof(e)
            ok = k.Process32FirstW(ctypes.c_void_p(snap), ctypes.byref(e))
            alvo = EXE.name.lower()
            while ok:
                if e.szExeFile.lower() == alvo:
                    return True
                ok = k.Process32NextW(ctypes.c_void_p(snap), ctypes.byref(e))
        finally:
            k.CloseHandle(ctypes.c_void_p(snap))
    except Exception:
        pass
    return False


def _barra_windows_escondida():
    try:
        h = ctypes.windll.user32.FindWindowW("Shell_TrayWnd", None)
        return bool(h) and not ctypes.windll.user32.IsWindowVisible(h)
    except Exception:
        return False


def restaurar_windows():
    """Devolve a barra do Windows se ela ficou escondida (ex.: a do Orion fechou de um jeito estranho)."""
    if rodando():
        return
    if ARQ_ANTES.exists() and EXE.exists():
        subprocess.run([str(EXE), "--restaurar", str(ARQ)], cwd=str(EXE.parent), timeout=10,
                       creationflags=SEM_JANELA)
    else:
        try:
            u = ctypes.windll.user32
            for classe in ("Shell_TrayWnd", "Shell_SecondaryTrayWnd"):
                h = u.FindWindowW(classe, None)
                if h:
                    u.ShowWindow(h, 8)            # SW_SHOWNA
        except Exception:
            pass


class Estado:
    """Manda o estado do Orion para a bolinha da barra (só quando muda; a barra anima sozinha)."""

    def __init__(self):
        self.h, self.busca, self.ultimo = 0, 0.0, None

    def enviar(self, modo, nivel=0.0):
        if not getattr(config, "BARRA_ATIVA", False):
            return
        agora = time.monotonic()
        if not self.h or agora - self.busca > 3:
            self.h, self.busca = _janela(), agora
        if not self.h:
            return
        m = MODOS.get(modo, 0)
        n = int(max(0.0, min(1.0, nivel)) * 100) if m == 3 else 0
        n -= n % 5                                # mudanças pequenas de volume não viram mensagem
        if (m, n) == self.ultimo:
            return
        self.ultimo = (m, n)
        if not ctypes.windll.user32.PostMessageW(self.h, WM_ESTADO, m, n):
            self.h = 0


def ao_iniciar_orion():
    """Chamado quando o Orion abre: liga a barra se estiver ativada, ou conserta a do Windows se ficou escondida.
    Depois fica de olho: se a barra cair, devolve a do Windows e liga a do Orion de novo."""
    try:
        if getattr(config, "BARRA_ATIVA", False):
            iniciar()
        else:
            restaurar_windows()
    except Exception:
        pass
    quedas = []
    while True:
        time.sleep(4)
        try:
            marca = ARQ.with_name("barra_fechada.txt")
            if marca.exists():            # você fechou pelo menu dela: fica desligada
                marca.unlink(missing_ok=True)
                config.salvar(BARRA_ATIVA=False)
                restaurar_windows()
                continue
            if not getattr(config, "BARRA_ATIVA", False) or rodando():
                continue
            if _processo_vivo():          # está abrindo/fechando agora
                continue
            agora = time.time()
            quedas = [q for q in quedas if agora - q < 120]
            if len(quedas) >= 3:          # caiu 3 vezes em 2 min: deixa a do Windows e para de tentar
                if _barra_windows_escondida():   # só mexe se a do Windows ainda estiver sumida
                    restaurar_windows()
                continue
            restaurar_windows()
            quedas.append(agora)
            iniciar()
        except Exception:
            pass


NOMES_ESTILO = {"win10": "Windows 10", "win11": "Windows 11", "classico": "clássico", "dock": "Dock", "gnome": "GNOME",
                "kde": "KDE Plasma", "minimal": "Minimal"}

# opções que o Orion pode mudar por voz (as listas, como apps fixados, ficam de fora)
OPCOES_VOZ = {k: v for k, v in PADRAO.items() if isinstance(v, (bool, int, float, str))
              and k not in ("atalho_orion", "estilo")}


def _converter(atual, valor):
    """Converte o valor falado para o tipo da opção (sim/não, número, texto)."""
    t = str(valor).strip().lower()
    if isinstance(atual, bool):
        if t in ("true", "sim", "ligar", "liga", "ligado", "ativar", "ativado", "on", "1"):
            return True
        if t in ("false", "não", "nao", "desligar", "desliga", "desligado", "desativar", "off", "0"):
            return False
        raise ValueError("use sim ou não")
    if isinstance(atual, (int, float)):
        n = float(t.replace(",", ".").rstrip("%x px"))
        return int(round(n)) if isinstance(atual, int) else n
    return str(valor).strip()


def ajustar_barra(opcao="", valor=""):
    """Ferramenta de voz: muda uma opção da barra (ex.: opacidade, mac_ampliacao, dock_ocultar).
    Sem opção: lista os valores atuais."""
    atual = ler()
    if not opcao:
        return "Dados para você consultar (não leia em voz alta): opções atuais da barra: " + ", ".join(f"{k}={atual.get(k)}" for k in OPCOES_VOZ)
    k = opcao.strip().lower().replace(" ", "_")
    if k not in OPCOES_VOZ:
        return f"Nome de opção desconhecido: {opcao}. Opções: {', '.join(OPCOES_VOZ)}"
    try:
        v = _converter(OPCOES_VOZ[k], valor)
    except (ValueError, TypeError) as e:
        return f"Valor inválido para {k}: {valor} ({e})."
    if k == "opacidade" and isinstance(v, int) and v <= 100 and str(valor).strip().endswith("%"):
        v = round(v * 2.55)                     # "80%" vira 0-255
    salvar(**{k: v})
    return f"Pronto: {k} = {v} na barra."


def barra_de_tarefas(acao="ligar", estilo=""):
    """Ferramenta de voz: ligar/desligar a barra e trocar o estilo (win10, win11, classico)."""
    a = (acao or "").lower()
    msgs = []
    if estilo:
        e = estilo.lower().replace(" ", "")
        nome = ("dock" if "mac" in e or "dock" in e else "win11" if "11" in e
                else "classico" if "class" in e or "rotul" in e else "gnome" if "gnome" in e
                else "kde" if "kde" in e or "plasma" in e else "minimal" if "minim" in e else "win10")
        aplicar_preset(nome)
        msgs.append(f"Estilo {NOMES_ESTILO[nome]} aplicado.")
    if a.startswith(("desl", "tira", "fecha", "remove", "volta")):
        config.salvar(BARRA_ATIVA=False)
        msgs.append(parar())
    elif a.startswith(("lig", "ativ", "abre", "mostra", "coloca")) or not msgs:
        config.salvar(BARRA_ATIVA=True)
        msgs.append(iniciar())
    return " ".join(msgs)
