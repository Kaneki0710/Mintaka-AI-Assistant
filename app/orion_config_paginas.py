"""Páginas das Configurações do Orion (geral, voz, escuta, aparência, pastas, integrações, barra, chaves,
plugins, sobre) e as ações delas. A classe Configuracoes herda de PaginasConfig."""
import os
import subprocess
import sys
import io
import threading
import time
import tkinter as tk
import wave
import webbrowser
from pathlib import Path
from tkinter import filedialog

import config
import jarvis as J
import orion_tema

from orion_ui_widgets import (
    Caixa,
    bola,
    GradeImagens,
    BarraTitulo,
    Alternador,
    BORDA,
    Botao,
    CARTAO,
    CAMPO,
    CONTROLE,
    CONTROLE_BORDA,
    Campo,
    Escolhas,
    Deslizador,
    FUNDO,
    GradeTemas,
    ICONES,
    Lista,
    PainelPlugins,
    Seletor,
    TEXTO,
    TEXTO2,
    TEXTO3,
    UI,
    aplicar_paleta,
    confirmar,
    icone_plugin,
    orb_imagem,
    ret_arredondado,
)

VOZES = [
    ("pt-BR-AntonioNeural", "Antonio (masculina)"),
    ("pt-BR-FranciscaNeural", "Francisca (feminina)"),
    ("pt-BR-ThalitaNeural", "Thalita (feminina)"),
]

VISUAIS = [("galaxia", "Galáxia (completo)"), ("leve", "Leve (orb otimizado)")]


ICONES_PERSONALIDADE = {"padrao": "estrela", "jarvis": "robo", "serio": "serio", "engracado": "engracado",
                        "direto": "raio", "amigavel": "coracao"}


def versao_do_windows():
    """Ex.: "Windows 11 Pro, versão 24H2 (compilação 26100.2314)"."""
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") as k:
            def ler(nome):
                try:
                    return str(winreg.QueryValueEx(k, nome)[0])
                except OSError:
                    return ""
            nome, versao, comp, rev = (ler(n) for n in ("ProductName", "DisplayVersion", "CurrentBuild", "UBR"))
    except OSError:
        return "Windows"
    if comp.isdigit() and int(comp) >= 22000:        # no Windows 11 o registro continua dizendo "Windows 10"
        nome = nome.replace("Windows 10", "Windows 11")
    return (nome or "Windows") + (f", versão {versao}" if versao else "") + (
        f" (compilação {comp}{'.' + rev if rev else ''})" if comp else "")


class PaginasConfig:
    """Métodos das páginas; usados pela janela Configuracoes (orion_config_ui)."""

    # ícone e subtítulo do cartão de cada seção (pelo título)
    SECOES = {
        "Perfil": ("pessoa", "Como o assistente chama você e de onde você é."),
        "Personalidade": ("rosto", "Escolha como o assistente deve se comunicar."),
        "Inicialização": ("energia", "Quando o assistente abre e quando ele escuta."),
        "Memória do PC": ("velocidade", "Limpeza automática do que os apps em segundo plano não estão usando."),
        "Recursos e integrações": ("integracoes", "Atalhos para os recursos extras do assistente."),
        "Fala": ("voz", "Voz neural, velocidade e teste."),
        "Efeitos sonoros": ("som", "Sons ao aparecer e ao ser dispensado."),
        "Conversa": ("conversa", "Como ele continua ouvindo depois de responder."),
        "Microfone": ("mic", "Palavra de ativação e sensibilidade."),
        "Tema": ("aparencia", "A cor do tema vale para o orb e para todas as janelas do assistente."),
        "Visual": ("olho", "Galáxia completa ou orb leve."),
        "Orb": ("tamanho", "Tamanho do orb na tela."),
        "Área de trabalho": ("monitor", "O orb grande no centro da tela vazia."),
        "Legenda": ("legenda", "O que você falou e a resposta, embaixo do orb."),
        "Pastas autorizadas": ("pasta", "Onde o assistente pode procurar, abrir e editar arquivos."),
        "Alertas": ("sino", "Avisos automáticos e notificações do Windows."),
        "Reconhecimento do locutor": ("rosto", "Responder só à sua voz."),
        "E-mail": ("email", "Leitura de e-mails (somente leitura)."),
        "OBS Studio": ("camera", "Gravar, salvar replay e trocar de cena por voz."),
        "WhatsApp": ("zap", "Contatos para mandar mensagens por voz."),
        "Geral": ("barra", "Ligar a barra e escolher o estilo dela."),
        "Estilo Dock": ("aparencia", "Opções do dock e da barra de cima."),
        "Layout": ("tamanho", "Posição, tamanho e formato da barra."),
        "Cores": ("aparencia", "Destaque, fundo, opacidade e fonte."),
        "Monitores": ("monitor", "Em quais telas a barra aparece."),
        "Animações e orb": ("velocidade", "Movimento e o orb na barra."),
        "Itens exibidos": ("olho", "O que aparece na barra."),
        "Menu Iniciar": ("windows", "Estilo do Iniciar, recentes e tamanho."),
        "Pesquisa do Iniciar": ("conversa", "O que a pesquisa acha: arquivos, configurações e web."),
        "Pastas da pesquisa": ("pasta", "Onde o Iniciar procura apps e arquivos."),
        "Relógio": ("relogio", "Formato da hora e da data."),
        "Notificações da barra": ("sino", "O sino da barra e os avisos novos."),
        "Comportamento": ("mao", "Alt + Tab, Win + Tab, tela cheia, cliques e roda do mouse."),
        "Provedores de IA": ("chaves", "Chaves grátis dos serviços que entendem e respondem."),
        "Plugins de fora da loja": ("plugins", "Instalar um plugin a partir de um arquivo."),
        "Versão e atualizações": ("windows", "O Mintaka procura versões novas sozinho e avisa quando sai uma."),
        "Código aberto": ("info", "O projeto no GitHub."),
        "Diagnóstico": ("log", "Registro de atividade e pasta de instalação."),
        "Comandos de voz": ("mic", "Alguns exemplos do que dá para pedir."),
    }

    # Páginas grandes viram uma categoria (estilo Configurações do Windows 11): cartões que abrem subpáginas.
    # pagina: [(id, título, descrição, ícone, seções da pagina_* que a subpágina mostra)]
    SUBPAGINAS = {
        "aparencia": [
            ("tema", "Tema", "Cores do orb e de todas as janelas do assistente.", "aparencia", ["Tema"]),
            ("orb", "Orb e visual", "Galáxia ou orb leve, tamanho e o orb na área de trabalho.", "olho",
             ["Visual", "Orb", "Área de trabalho"]),
            ("legenda", "Legenda", "O que você falou e a resposta, embaixo do orb.", "legenda", ["Legenda"]),
        ],
        "integracoes": [
            ("alertas", "Alertas", "Avisos automáticos e notificações do Windows.", "sino", ["Alertas"]),
            ("locutor", "Reconhecimento do locutor", "Responder só à sua voz.", "rosto", ["Reconhecimento do locutor"]),
            ("email", "E-mail", "Leitura de e-mails (somente leitura).", "email", ["E-mail"]),
            ("obs", "OBS Studio", "Gravar, salvar replay e trocar de cena por voz.", "camera", ["OBS Studio"]),
            ("whatsapp", "WhatsApp", "Contatos para mandar mensagens por voz.", "zap", ["WhatsApp"]),
        ],
        "barra": [
            ("estilo", "Estilo", "Estilo da barra, estilo do menu Iniciar e opções do Dock.", "barra",
             ["Geral", "Estilo Dock", "Menu Iniciar"]),
            ("pesquisa", "Pesquisa do Iniciar", "Arquivos, pastas de busca, subpastas e pesquisa na web.", "\ue721",
             ["Pesquisa do Iniciar", "Pastas da pesquisa"]),
            ("layout", "Layout e tamanho", "Posição, alinhamento, altura, ícones e cantos.", "tamanho", ["Layout"]),
            ("cores", "Cores e transparência", "Destaque, fundo, opacidade, fonte e efeito vidro.", "aparencia", ["Cores"]),
            ("itens", "Itens da barra e relógio", "O que aparece na barra e o formato da hora.", "\ue8fd",
             ["Itens exibidos", "Relógio"]),
            ("notificacoes", "Notificações", "Sino com contador e avisos no estilo do Mintaka.", "sino",
             ["Notificações da barra"]),
            ("monitores", "Vários monitores", "Em quais telas a barra e o dock aparecem.", "monitor", ["Monitores"]),
            ("comportamento", "Comportamento e animações", "Alt + Tab, Win + Tab, tela cheia, cliques, animações e orb.",
             "\ue962", ["Comportamento", "Animações e orb"]),
        ],
    }

    # Coluna da direita (como nas Configurações do Windows 10). Destino: página do Orion ("barra/cores"),
    # página das Configurações do Windows ("ms-settings:...") ou site. A subpágina sem entrada usa a do pai.
    RELACIONADAS = {
        "geral": [("Voz e áudio", "voz"), ("Escuta e ativação", "escuta"), ("Chaves de API", "chaves"),
                  ("Aplicativos de inicialização do Windows", "ms-settings:startupapps")],
        "voz": [("Escuta e ativação", "escuta"), ("Som do Windows", "ms-settings:sound"),
                ("Volume dos aplicativos", "ms-settings:apps-volume"), ("Fala do Windows", "ms-settings:speech")],
        "escuta": [("Voz e áudio", "voz"), ("Reconhecimento do locutor", "integracoes/locutor"),
                   ("Privacidade do microfone", "ms-settings:privacy-microphone"),
                   ("Microfone (Som do Windows)", "ms-settings:sound")],
        "aparencia": [("Temas da barra", "temas"), ("Cores da barra", "barra/cores"),
                      ("Cores do Windows", "ms-settings:colors"),
                      ("Plano de fundo", "ms-settings:personalization-background")],
        "aparencia/legenda": [("Voz e áudio", "voz"), ("Legendas do Windows", "ms-settings:easeofaccess-closedcaptioning")],
        "integracoes": [("Chaves de API", "chaves"), ("Escuta e ativação", "escuta"),
                        ("Notificações do Windows", "ms-settings:notifications")],
        "integracoes/alertas": [("Voz e áudio", "voz"), ("Notificações do Windows", "ms-settings:notifications"),
                                ("Assistente de foco", "ms-settings:quiethours")],
        "integracoes/locutor": [("Escuta e ativação", "escuta"),
                                ("Privacidade do microfone", "ms-settings:privacy-microphone")],
        "integracoes/email": [("Chaves de API", "chaves"), ("Email e contas", "ms-settings:emailandaccounts")],
        "integracoes/obs": [("Plugins", "plugins"), ("Capturas do Windows", "ms-settings:gaming-gamedvr")],
        "pastas": [("Plugins", "plugins"),
                   ("Acesso ao sistema de arquivos", "ms-settings:privacy-broadfilesystemaccess"),
                   ("Armazenamento", "ms-settings:storagesense")],
        "barra": [("Temas da barra", "temas"), ("Plugins", "plugins"),
                  ("Barra de tarefas do Windows", "ms-settings:taskbar"), ("Cores do Windows", "ms-settings:colors"),
                  ("Personalização do Windows", "ms-settings:personalization")],
        "barra/estilo": [("Temas da barra", "temas"), ("Layout e tamanho", "barra/layout"),
                         ("Menu Iniciar do Windows", "ms-settings:personalization-start"),
                         ("Barra de tarefas do Windows", "ms-settings:taskbar")],
        "barra/pesquisa": [("Estilo do menu Iniciar", "barra/estilo"), ("Acesso a pastas do assistente", "pastas"),
                           ("Pesquisa do Windows", "ms-settings:cortana-windowssearch")],
        "barra/layout": [("Vários monitores", "barra/monitores"), ("Vídeo e escala", "ms-settings:display"),
                         ("Barra de tarefas do Windows", "ms-settings:taskbar")],
        "barra/cores": [("Temas da barra", "temas"), ("Tema do assistente", "aparencia/tema"),
                        ("Cores do Windows", "ms-settings:colors"),
                        ("Efeitos de transparência", "ms-settings:easeofaccess-visualeffects")],
        "barra/itens": [("Plugins (monitor do sistema)", "plugins"), ("Data e hora", "ms-settings:dateandtime"),
                        ("Formato regional", "ms-settings:regionformatting"),
                        ("Ícones da bandeja do Windows", "ms-settings:taskbar")],
        "barra/notificacoes": [("Notificações do Windows", "ms-settings:notifications"),
                               ("Permissão para ler as notificações", "ms-settings:privacy-notifications"),
                               ("Assistente de foco (não perturbe)", "ms-settings:quiethours")],
        "barra/monitores": [("Layout e tamanho", "barra/layout"), ("Vídeo (monitores)", "ms-settings:display"),
                            ("Barra de tarefas do Windows", "ms-settings:taskbar")],
        "barra/comportamento": [("Orb e visual", "aparencia/orb"), ("Multitarefa", "ms-settings:multitasking"),
                                ("Mouse", "ms-settings:mousetouchpad"),
                                ("Efeitos visuais", "ms-settings:easeofaccess-visualeffects")],
        "temas": [("Cores da barra", "barra/cores"), ("Estilo da barra", "barra/estilo"), ("Plugins", "plugins"),
                  ("Cores do Windows", "ms-settings:colors")],
        "plugins": [("Temas da barra", "temas"), ("Barra de tarefas", "barra"), ("Acesso a pastas", "pastas"),
                    ("Aplicativos instalados", "ms-settings:appsfeatures")],
        "chaves": [("Integrações", "integracoes"), ("Geral", "geral")],
        "sobre": [("Geral", "geral"), ("Sobre o PC", "ms-settings:about"),
                  ("Windows Update", "ms-settings:windowsupdate")],
    }
    _DOCS = "https://github.com/Kaneki0710/Mintaka-AI-Assistant/blob/main/docs/"
    _COMENTARIOS = ("Relatar um problema ou sugerir algo", "https://github.com/Kaneki0710/Mintaka-AI-Assistant/issues")
    _PLUGIN_DOC = ("Como fazer um plugin que mexe nesta tela", _DOCS + "plugins.md")
    AJUDA = {
        "_busca": [("Todas as ajudas do Mintaka", _DOCS + "README.md"), _COMENTARIOS],
        "geral": [("Como usar a página Geral", _DOCS + "configuracoes/geral.md"), _COMENTARIOS],
        "voz": [("Como usar Voz e áudio", _DOCS + "configuracoes/voz.md"), _COMENTARIOS],
        "escuta": [("Como usar Escuta e ativação", _DOCS + "configuracoes/escuta.md"), _COMENTARIOS],
        "aparencia": [("Como usar a Aparência", _DOCS + "configuracoes/aparencia.md"), _COMENTARIOS],
        "integracoes": [("Como usar as Integrações", _DOCS + "configuracoes/integracoes.md"),
                        ("Plugins com comandos de voz", _DOCS + "plugins.md"), _COMENTARIOS],
        "pastas": [("Como usar o Acesso a pastas", _DOCS + "configuracoes/pastas.md"), _COMENTARIOS],
        "barra": [("Como usar a Barra de tarefas", _DOCS + "configuracoes/barra.md"), _PLUGIN_DOC,
                  ("Como fazer um tema para a barra", _DOCS + "plugins.md#temas-da-barra"), _COMENTARIOS],
        "temas": [("Como usar os Temas da barra", _DOCS + "configuracoes/temas.md"),
                  ("Como fazer um tema para a barra", _DOCS + "plugins.md#temas-da-barra"), _COMENTARIOS],
        "plugins": [("Como usar os Plugins", _DOCS + "configuracoes/plugins.md"),
                    ("Como fazer um plugin", _DOCS + "plugins.md"), _COMENTARIOS],
        "chaves": [("Como pegar e usar as chaves", _DOCS + "configuracoes/chaves.md"), _COMENTARIOS],
        "sobre": [("Todas as ajudas do Mintaka", _DOCS + "README.md"), _COMENTARIOS],
    }

    def _esquecer(self, pagina):
        """Tira da memória a página e as subpáginas dela (ex.: cores mudaram e precisam ser redesenhadas)."""
        for k in [k for k in self._cache if k == pagina or k.startswith(pagina + "/")]:
            self._cache.pop(k)

    # ---------- páginas ----------
    def pagina_geral(self):
        self.secao("Perfil")
        self.linha("pessoa", "Seu nome", "Como o assistente se dirige a você. Em branco, usa \"senhor\".",
                   lambda p: Campo(p, config.SEU_NOME, lambda v: self.salvar(SEU_NOME=v), self.acento).pack())
        self.linha("robo", "Nome do assistente", f"Palavra de ativação: \"Ei, {config.NOME_ASSISTENTE}\".",
                   lambda p: Campo(p, config.NOME_ASSISTENTE, self._mudar_nome, self.acento).pack())
        self.linha("pasta", "Cidade", "Usada para previsão do tempo e alertas de chuva.",
                   lambda p: Campo(p, config.CIDADE, lambda v: self.salvar(CIDADE=v), self.acento).pack())
        import orion_extras as X
        self.secao("Personalidade")
        self.linha("robo", "Estilo de resposta", "Também muda por voz, por exemplo: \"fica no modo Jarvis\".",
                   lambda p: Escolhas(p, [(n, k, ICONES_PERSONALIDADE.get(k, "estrela"))
                                          for k, (n, _) in X.PERSONALIDADES.items()],
                                      getattr(config, "PERSONALIDADE", "padrao"),
                                      lambda v: self.salvar(PERSONALIDADE=v), self.acento, bloco=True).pack(fill="x"),
                   cheio=True)
        self.secao("Inicialização")
        self.linha("windows", "Iniciar com o Windows", "Abre o assistente automaticamente ao entrar no Windows.",
                   lambda p: Alternador(p, iniciar_com_windows_ativo(), self._alternar_inicio, self.acento).pack())
        self.linha("pausa", "Pausar escuta", "Desativa o microfone, inclusive a palavra de ativação, até ser retomada.",
                   lambda p: Alternador(p, self.E.pausado, self._pausar, self.acento).pack())
        import orion_barra as BARRA
        b = BARRA.ler()
        self.secao("Memória do PC")
        self.linha("velocidade", "Limpar a memória sozinho", "Nunca fecha apps e não age em tela cheia. Precisa da barra de tarefas "
                   "do Mintaka ligada. Para limpar na hora, clique com o botão direito na barra e abra Memória.",
                   lambda p: Alternador(p, b["memoria_auto"], lambda v: self._barra(memoria_auto=v), self.acento).pack())
        self.linha("velocidade", "Limpar quando passar de", "Quanto da memória precisa estar em uso para a limpeza começar.",
                   lambda p: Deslizador(p, 50, 95, max(50, min(95, int(b["memoria_limite"]))), 5, lambda v: f"{int(v)}%",
                                        lambda v: self._barra(memoria_limite=int(v)), self.acento).pack())
        self.linha("relogio", "Esperar entre as limpezas", "Tempo mínimo até limpar de novo, se a memória continuar cheia.",
                   lambda p: Seletor(p, [("5 min", 5), ("10 min", 10), ("30 min", 30), ("1 hora", 60)], b["memoria_intervalo"],
                                     lambda v: self._barra(memoria_intervalo=int(v)), self.acento).pack())
        self.linha("sino", "Avisar quando limpar", "Mostra um aviso com quanto de memória foi liberado.",
                   lambda p: Alternador(p, b["memoria_avisar"], lambda v: self._barra(memoria_avisar=v), self.acento).pack())
        self.secao("Recursos e integrações", largo=True)
        atalhos = [("Alertas e clima", ("integracoes", "Alertas automáticos"), "nuvem"),
                   ("Notificações do Windows", ("integracoes", "Ler notificações em voz alta"), "sino"),
                   ("WhatsApp", ("integracoes", "Contatos salvos"), "zap"),
                   ("Leitura de e-mails", ("integracoes", "Endereço"), "email"),
                   ("OBS e captura", ("integracoes", "Senha do WebSocket"), "camera"),
                   ("Só a minha voz", ("integracoes", "Responder apenas à minha voz"), "rosto"),
                   ("Arquivos e pastas", ("pastas", ""), "pasta"),
                   ("Barra de tarefas", ("barra", ""), "barra"),
                   ("Plugins e temas", ("plugins", ""), "plugins")]
        self.linha("", None, None, lambda p: Escolhas(p, atalhos, None, lambda v: self._ir(*v), self.acento,
                                                      colunas=3, minimo=170).pack(fill="x"), cheio=True)

    def pagina_voz(self):
        self.secao("Fala")
        self.linha("voz", "Voz", "Voz neural da Microsoft. Requer conexão com a internet.",
                   lambda p: Lista(p, VOZES, config.VOZ, lambda v: self.salvar(VOZ=v)).pack())

        def vel(p):
            atual = int(str(config.VELOCIDADE_VOZ).replace("%", "") or 0)
            Deslizador(p, -20, 40, atual, 5, lambda v: f"{int(v):+d}%",
                       lambda v: self.salvar(VELOCIDADE_VOZ=f"{int(v):+d}%"), self.acento).pack()
        self.linha("velocidade", "Velocidade da fala", None, vel)
        self.linha("voz", "Testar voz", "Reproduz uma frase com a voz e a velocidade atuais.",
                   lambda p: Botao(p, "Testar", self._testar_voz).pack())
        self.secao("Efeitos sonoros")
        self.linha("voz", "Sons de abertura e fechamento", "Efeito sonoro quando o assistente aparece e quando é dispensado.",
                   lambda p: Alternador(p, config.SONS, lambda v: self.salvar(SONS=v), self.acento).pack())
        self.linha("velocidade", "Volume dos efeitos", None,
                   lambda p: Deslizador(p, 10, 100, int(config.VOLUME_SONS), 5, lambda v: f"{int(v)}%",
                                        lambda v: self.salvar(VOLUME_SONS=int(v)), self.acento).pack())
        self.linha("voz", "Testar efeitos", None, lambda p: Botao(p, "Reproduzir", self._testar_sons).pack())

    def pagina_escuta(self):
        self.secao("Conversa")
        self.linha("conversa", "Modo conversa",
                   "Após responder, continua ouvindo sem exigir a palavra de ativação.",
                   lambda p: Alternador(p, config.MODO_CONVERSA, lambda v: self.salvar(MODO_CONVERSA=v),
                                        self.acento).pack())
        self.linha("conversa", "Tempo de espera", "Por quanto tempo o modo conversa aguarda uma nova fala.",
                   lambda p: Deslizador(p, 3, 20, config.CONVERSA_SEGUNDOS, 1, lambda v: f"{int(v)} s",
                                        lambda v: self.salvar(CONVERSA_SEGUNDOS=int(v)), self.acento).pack())
        self.linha("mao", "Palavra para dispensar",
                   "Encerra a interação e oculta o orb. \"Pode minimizar\" e \"fecha o orb\" também funcionam.",
                   lambda p: Campo(p, config.PALAVRA_DISPENSAR, lambda v: v and self.salvar(PALAVRA_DISPENSAR=v),
                                   self.acento, largura=18).pack())
        self.linha("mao", "Atalho de teclado", "Ativa ou oculta o assistente sem falar. Exemplos: ctrl+alt+o, ctrl+shift+espaco, "
                   "f9. Aplicado após reiniciar. Em branco, desativado.",
                   lambda p: Campo(p, config.ATALHO_CHAMAR, lambda v: self.salvar(ATALHO_CHAMAR=v.lower()),
                                   self.acento, largura=18).pack())
        self.secao("Microfone")
        estado_det = J.PORTEIRO.status if J.PORTEIRO else "desligado"
        self.linha("mic", "Detecção local da palavra de ativação",
                   "Reconhecida no próprio computador, sem internet. Apenas o comando seguinte é enviado para a nuvem.",
                   lambda p: tk.Label(p, text=estado_det.capitalize(), bg=CARTAO,
                                      fg=self.acento if estado_det == "ativo" else TEXTO3, font=UI.fonte(10)).pack())

        def sens(p):
            # 1 = pouco sensível (ignora barulho) ... 10 = muito sensível
            atual = round(1 + (5.0 - float(config.SENSIBILIDADE)) / 0.39)
            Deslizador(p, 1, 10, max(1, min(10, atual)), 1, lambda v: f"{int(v)}",
                       lambda v: self.salvar(SENSIBILIDADE=round(5.0 - (v - 1) * 0.39, 2)), self.acento).pack()
        self.linha("mic", "Sensibilidade do microfone",
                   "Aumente se a sua voz não for detectada; diminua se ruídos ativarem o assistente.", sens)

    def pagina_aparencia(self):
        self.secao("Tema", largo=True)

        def temas(p):
            ops = []
            for chave, T in orion_tema.TEMAS.items():
                try:
                    img = orb_imagem(T, 32)
                except Exception:
                    img = None
                ops.append((T["nome"], chave, img))
            Escolhas(p, ops, config.TEMA, self._mudar_tema, self.acento, bloco=True, alt=112,
                     minimo=120).pack(fill="x")
        self.linha("aparencia", "Cor do assistente", "Muda o orb e a cor de destaque desta tela e das outras janelas.",
                   temas, cheio=True)
        self.secao("Visual")
        self.linha("olho", "Estilo",
                   "Galáxia: animação completa, reage à voz. "
                   "Leve: orb minimalista, com menor uso de processamento.",
                   lambda p: Escolhas(p, [("Galáxia", "galaxia", "galaxia"), ("Leve", "leve", "leve")],
                                      "galaxia" if config.VISUAL == "galaxia" else "leve",
                                      self._mudar_visual, self.acento).pack())
        self.secao("Orb")
        self.linha("tamanho", "Tamanho", None,
                   lambda p: self.escala(p, [("Pequeno", 0.8), ("Médio", 1.0), ("Grande", 1.3)],
                                         round(float(config.TAMANHO_BOLINHA), 1), self._mudar_tamanho,
                                         0.6, 1.6, 0.1, lambda v: f"{v:.1f}x").pack())
        self.secao("Área de trabalho")
        self.linha("olho", "Orb central",
                   "Sem nenhuma janela em primeiro plano, o orb aparece ampliado no centro da tela.",
                   lambda p: Alternador(p, config.ORB_CENTRAL, lambda v: self.salvar(ORB_CENTRAL=v), self.acento).pack())
        self.linha("tamanho", "Tamanho do orb central", None,
                   lambda p: self.escala(p, [("Médio", 1.8), ("Grande", 2.4), ("Máximo", 3.0)],
                                         round(float(config.TAMANHO_CENTRAL), 1),
                                         lambda v: self.salvar(TAMANHO_CENTRAL=round(v, 1)),
                                         1.2, 3.0, 0.1, lambda v: f"{v:.1f}x").pack())
        self.secao("Legenda")
        self.linha("legenda", "Mostrar legenda", "Exibe a transcrição da sua fala e a resposta abaixo do orb.",
                   lambda p: Alternador(p, config.MOSTRAR_LEGENDA, lambda v: self.salvar(MOSTRAR_LEGENDA=v),
                                        self.acento).pack())
        self.linha("olho", "Pré-visualizar", "Exibe o orb por 3 segundos com as opções atuais.",
                   lambda p: Botao(p, "Pré-visualizar", self._previa).pack())

    def pagina_pastas(self):
        self.secao("Pastas autorizadas", largo=True)
        fixas = {k.lower() for k in config.PASTAS}
        extras = J.carregar_json(J.ARQ_PASTAS, {})
        for apelido, caminho in J._raizes().items():
            def ctrl(p, a=apelido):
                if a in fixas:
                    tk.Label(p, text="Padrão", bg=CARTAO, fg=TEXTO3, font=UI.fonte(9)).pack()
                else:
                    Botao(p, "Remover", lambda: self._remover_pasta(a)).pack()
            self.linha("pasta", apelido.capitalize(), str(caminho), ctrl)
        self.linha("pasta", "Liberar outra pasta", "As pastas padrão são definidas em config.py. As pastas adicionadas "
                   "aqui podem ser removidas a qualquer momento." if not extras else
                   "O assistente pede confirmação antes de liberar.",
                   lambda p: Botao(p, "Adicionar pasta", self._adicionar_pasta, acento=self.acento,
                                   icone="\ue710").pack())

    def pagina_integracoes(self):
        import orion_extras as X
        self.secao("Alertas")
        self.linha("sino", "Alertas automáticos", "Previsão de chuva (requer cidade), disco quase cheio, memória alta e "
                   "atualizações. Silenciados das 23h às 7h.",
                   lambda p: Alternador(p, getattr(config, "AVISOS", True), lambda v: self.salvar(AVISOS=v),
                                        self.acento).pack())
        self.linha("sino", "Ler notificações em voz alta", "Lê as notificações do Windows (WhatsApp, Discord e outros) quando chegam. "
                   "Com a opção desativada, diga \"lê minhas notificações\".",
                   lambda p: Alternador(p, getattr(config, "LER_NOTIFICACOES", False),
                                        lambda v: self.salvar(LER_NOTIFICACOES=v), self.acento).pack())
        self.secao("Reconhecimento do locutor")
        tem = X.voz_cadastrada()
        self.linha("rosto", "Perfil de voz" + (": cadastrado" if tem else ": não cadastrado"),
                   "Leia três frases para criar o perfil. Os dados ficam apenas neste computador.",
                   lambda p: Botao(p, "Refazer" if tem else "Cadastrar", self._cadastrar_voz,
                                   acento=None if tem else self.acento).pack())
        self.linha("rosto", "Responder apenas à minha voz", "Ignora TV e outras pessoas. Se a sua voz for recusada, "
                   "reduza o rigor ou refaça o perfil.",
                   lambda p: Alternador(p, getattr(config, "SO_MINHA_VOZ", False), self._so_minha_voz,
                                        self.acento).pack())
        self.linha("velocidade", "Rigor da verificação", "1 aceita vozes semelhantes; 10 exige correspondência alta.",
                   lambda p: Deslizador(p, 1, 10, int(getattr(config, "RIGOR_VOZ", 5)), 1, lambda v: f"{int(v)}",
                                        lambda v: self.salvar(RIGOR_VOZ=int(v)), self.acento).pack())
        integ = X.integracoes()
        em = integ.get("email") or {}
        self.secao("E-mail")
        self.linha("email", "Endereço", "Gmail, Yahoo, iCloud, UOL, BOL e outros. Acesso somente leitura: nada é apagado, marcado ou enviado.",
                   lambda p: Campo(p, em.get("endereco", ""), lambda v: self._integ("email", endereco=v.strip()),
                                   self.acento, largura=26).pack())
        self.linha("chaves", "Senha de app", "Diferente da senha da conta. No Gmail, gere em myaccount.google.com/apppasswords "
                   "(requer verificação em duas etapas).",
                   lambda p: Campo(p, em.get("senha", ""), lambda v: self._integ("email", senha=v.replace(" ", "")),
                                   self.acento, largura=26, oculto=True).pack())
        self.linha("email", "Testar conexão", None,
                   lambda p: Botao(p, "Testar", lambda: self._testar("E-mail", lambda: X.ler_emails(1))).pack())
        ob = integ.get("obs") or {}
        self.secao("OBS Studio")
        self.linha("camera", "Senha do WebSocket", "No OBS, abra Ferramentas > Configurações do servidor WebSocket, ative o "
                   "servidor e copie a senha.",
                   lambda p: Campo(p, ob.get("senha", ""), lambda v: self._integ("obs", senha=v.strip()),
                                   self.acento, largura=22, oculto=True).pack())
        self.linha("camera", "Porta", "Padrão: 4455.",
                   lambda p: Campo(p, str(ob.get("porta", 4455)),
                                   lambda v: v.isdigit() and self._integ("obs", porta=int(v)), self.acento,
                                   largura=8).pack())
        self.linha("camera", "Testar conexão", "Comandos disponíveis: \"começa a gravar\", \"salva o replay\", \"muda pra cena Jogo\".",
                   lambda p: Botao(p, "Testar", lambda: self._testar("OBS", lambda: X.obs("status"))).pack())
        self.secao("WhatsApp")
        contatos = X._ler("contatos.json", {})
        nomes = ", ".join(c["nome"] for c in contatos.values()) or "Nenhum contato salvo"
        self.linha("zap", "Contatos salvos", f"{nomes}. Para adicionar, diga: \"salva o número do João: 11 91234-5678\".",
                   lambda p: None)

    def _integ(self, nome, **valores):
        import orion_extras as X
        X.salvar_integracao(nome, **valores)
        self.salvo()

    def _testar(self, nome, fn):
        self.salvo("Testando…")

        def rodar():
            try:
                r = fn()
            except Exception as e:
                r = f"Erro: {e}"
            self.top.after(0, lambda: confirmar(self.top, f"Teste: {nome}", r[:600], so_ok=True, acento=self.acento))
        threading.Thread(target=rodar, daemon=True).start()

    def _so_minha_voz(self, v):
        import orion_extras as X
        if v and not X.voz_cadastrada():
            confirmar(self.top, "Cadastre sua voz primeiro",
                      "Clique em Cadastrar e leia as 3 frases. Depois ligue esta opção.", so_ok=True, acento=self.acento)
            self.mostrar(self.atual if str(self.atual).startswith("integracoes") else "integracoes/locutor")
            return
        self.salvar(SO_MINHA_VOZ=v)

    def _cadastrar_voz(self):
        import orion_extras as X
        if not (J.PORTEIRO and J.PORTEIRO.modelo is not None):
            confirmar(self.top, "Ainda não dá", "O detector de voz offline ainda está carregando "
                      f"({J.PORTEIRO.status if J.PORTEIRO else 'desligado'}). Tente daqui a pouco.",
                      so_ok=True, acento=self.acento)
            return
        frases = ["Ei, Mintaka, como está o clima hoje?", "Abre o VS Code e toca uma música.",
                  "Quero ouvir as notícias de tecnologia."]
        d = tk.Toplevel(self.top)
        d.title("Mintaka")
        d.configure(bg=CARTAO)
        d.resizable(False, False)
        d.transient(self.top)
        BarraTitulo(d, bg=CARTAO, titulo="Mintaka", minimizar=False, maximizar=False)
        d.grab_set()
        tk.Label(d, text="Cadastrar sua voz", bg=CARTAO, fg=TEXTO, font=UI.fonte(14, "bold"), anchor="w").pack(
            fill="x", padx=24, pady=(22, 8))
        info = tk.Label(d, text="Preparando…", bg=CARTAO, fg=TEXTO2, font=UI.fonte(10), justify="left", anchor="w",
                        wraplength=420)
        info.pack(fill="x", padx=24)
        frase = tk.Label(d, text="", bg=CARTAO, fg=self.acento, font=UI.fonte(13, "bold"), wraplength=420,
                         justify="left", anchor="w")
        frase.pack(fill="x", padx=24, pady=(12, 22))
        d.geometry(f"460x220+{self.top.winfo_rootx() + 120}+{self.top.winfo_rooty() + 140}")

        def mostrar(txt_info, txt_frase=""):
            def aplicar():
                if d.winfo_exists():
                    info.configure(text=txt_info)
                    frase.configure(text=txt_frase)
            try:
                d.after(0, aplicar)
            except (tk.TclError, RuntimeError):
                pass

        def gravar():
            import sounddevice as sd
            pausado_antes = self.E.pausado
            self.E.pausado = True                         # o Orion não reage enquanto você lê as frases
            amostras = []
            try:
                mostrar("Preparando o reconhecimento de voz (na primeira vez baixa 13 MB)…")
                X._modelo_spk()
                for i, f in enumerate(frases):
                    for n in (3, 2, 1):
                        mostrar(f"Frase {i + 1} de 3: leia em voz alta quando aparecer “Fale agora”. {n}…", f)
                        time.sleep(0.7)
                    mostrar(f"Frase {i + 1} de 3  ·  🎙  Fale agora", f)
                    # grava cru (sem NumPy), do mesmo jeito que o ouvido do Orion
                    blocos = []
                    with sd.RawInputStream(samplerate=16000, channels=1, dtype="int16", blocksize=1600) as fluxo:
                        for _ in range(45):                       # 45 x 0,1 s = 4,5 s
                            dados, _ = fluxo.read(1600)
                            blocos.append(bytes(dados))
                    buf = io.BytesIO()
                    with wave.open(buf, "wb") as w:
                        w.setnchannels(1)
                        w.setsampwidth(2)
                        w.setframerate(16000)
                        w.writeframes(b"".join(blocos))
                    amostras.append(buf.getvalue())
                mostrar("Analisando…")
                ok, msg = X.cadastrar_voz(amostras)
            except Exception as e:
                ok, msg = False, f"Não deu certo: {e}"
            finally:
                self.E.pausado = pausado_antes
            mostrar(("✓  " if ok else "") + msg + ("  Agora dá para ligar \"Só obedecer a minha voz\"." if ok else ""))

            def fechar():
                if d.winfo_exists():
                    d.destroy()
                self.mostrar(self.atual if str(self.atual).startswith("integracoes") else "integracoes/locutor")
            try:
                d.after(3500 if ok else 6000, fechar)
            except (tk.TclError, RuntimeError):
                pass
        threading.Thread(target=gravar, daemon=True).start()

    # ---------- barra de tarefas do Orion ----------
    def _barra(self, **valores):
        import orion_barra as BARRA
        BARRA.salvar(**valores)
        self._guardar_mtimes()
        self.salvo("Salvo e aplicado à barra")

    def _barra_dock(self, **valores):
        """Opção do Dock que também aparece em "Layout e tamanho": aquela página é refeita quando abrir."""
        self._barra(**valores)
        velha = self._cache.pop("barra/layout", None)
        if velha:
            velha[0].destroy()

    def _amostras(self, pai, cores, atual, ao_mudar):
        """Bolinhas de cor para escolher (a escolhida fica com um anel)."""
        c = tk.Canvas(pai, height=30, width=len(cores) * 30 + 4, bg=pai["bg"], highlightthickness=0, cursor="hand2")

        def desenhar(sel):
            c.delete("all")
            for i, cor in enumerate(cores):
                x = 4 + i * 30 + 13
                if cor.lower() == (sel or "").lower():
                    bola(c, x, 15, 12, pai["bg"], TEXTO)
                bola(c, x, 15, 9, cor, CONTROLE_BORDA)

        def clique(e):
            i = (e.x - 4) // 30
            if 0 <= i < len(cores):
                desenhar(cores[i])
                ao_mudar(cores[i])
        c.bind("<Button-1>", clique)
        desenhar(atual)
        return c

    def _secao_mac(self, b):
        """Opções do estilo Dock (aparecem só com ele ligado; a busca sempre encontra)."""
        self.secao("Estilo Dock")
        self.linha("tamanho", "Lado do dock", "Em que beirada da tela o dock fica.",
                   lambda p: Seletor(p, [("Embaixo", "baixo"), ("Esquerda", "esquerda"), ("Direita", "direita")],
                                     b["dock_lado"], lambda v: self._barra(dock_lado=v), self.acento).pack())
        self.linha("tamanho", "Cobrir a tela toda", "O fundo do dock vai de uma ponta à outra da tela (os ícones "
                   "continuam no meio).",
                   lambda p: Alternador(p, b["dock_tela_toda"], lambda v: self._barra(dock_tela_toda=v),
                                        self.acento).pack())
        self.linha("tamanho", "Cantos do dock", None,
                   lambda p: self.escala(p, [("Quadrados", 0), ("Leves", 8), ("Redondos", 18)], b["cantos_barra"],
                                         lambda v: self._barra_dock(cantos_barra=int(v)), 0, 24, 1,
                                         lambda v: f"{int(v)}").pack())
        self.linha("tamanho", "Distância da beirada", "Colado e com cantos quadrados, o dock vira uma barra encostada.",
                   lambda p: self.escala(p, [("Colado", 0), ("Normal", 8), ("Afastado", 16)], b["margem"],
                                         lambda v: self._barra_dock(margem=int(v)), 0, 24, 1,
                                         lambda v: f"{int(v)} px").pack())
        self.linha("aparencia", "Ampliar ícones", "Os ícones do dock crescem ao passar o mouse.",
                   lambda p: Alternador(p, b["mac_ampliar"], lambda v: self._barra(mac_ampliar=v), self.acento).pack())
        self.linha("tamanho", "Intensidade da ampliação", None,
                   lambda p: self.escala(p, [("Sutil", 1.3), ("Média", 1.6), ("Forte", 2.0)],
                                         round(float(b["mac_ampliacao"]), 1),
                                         lambda v: self._barra(mac_ampliacao=round(float(v), 2)), 1.1, 2.2, 0.1,
                                         lambda v: f"{float(v):.1f}x").pack())
        self.linha("tamanho", "Tamanho do dock", None,
                   lambda p: self.escala(p, [("Pequeno", 32), ("Médio", 40), ("Grande", 48)],
                                         b["tamanho_icone"],
                                         lambda v: self._barra_dock(tamanho_icone=int(v), altura=int(v) + 18), 24, 48, 2,
                                         lambda v: f"{int(v)} px").pack())
        self.linha("olho", "Ocultar o dock automaticamente", "O dock some e volta quando o mouse encosta na "
                   "beirada da tela. As janelas maximizadas passam a usar a tela inteira.",
                   lambda p: Alternador(p, b["dock_ocultar"], lambda v: self._barra(dock_ocultar=v), self.acento).pack())
        if b.get("estilo") == "minimal":            # o Minimal não tem barra de cima
            return
        self.linha("olho", "Desativar a barra de cima", "Fica só o dock, sem a barra com menu, relógio e bandeja no topo.",
                   lambda p: Alternador(p, b["dock_sem_topo"], lambda v: self._barra(dock_sem_topo=v),
                                        self.acento).pack())
        self.linha("tamanho", "Altura da barra superior", None,
                   lambda p: Seletor(p, [("Compacta", 24), ("Média", 28), ("Grande", 34)], b["topo_altura"],
                                     lambda v: self._barra(topo_altura=int(v)), self.acento).pack())
        self.linha("legenda", "Mostrar o app em foco", "Exibe o nome do aplicativo ativo na barra superior.",
                   lambda p: Alternador(p, b["topo_mostrar_app"], lambda v: self._barra(topo_mostrar_app=v),
                                        self.acento).pack())

    def _secao_menu(self, b):
        """Menu Iniciar (fica na subpágina Estilo, logo abaixo do estilo da barra)."""
        self.secao("Menu Iniciar")
        self.linha("windows", "Usar o menu Iniciar do Mintaka", "Apps fixados, lista completa e pesquisa. Desativado, abre o Iniciar do Windows.",
                   lambda p: Alternador(p, b["menu_ativo"], lambda v: self._barra(menu_ativo=v), self.acento).pack())
        self.linha("teclado", "Abrir com a tecla Windows", "Atalhos como Win+E e Win+D continuam funcionando.",
                   lambda p: Alternador(p, b["menu_tecla_windows"], lambda v: self._barra(menu_tecla_windows=v),
                                        self.acento).pack())
        self.linha("windows", "Estilo do menu Iniciar", "Windows 11: fixados e lista. Windows 10: lista de apps e blocos. "
                   "Só pesquisa: uma barra no meio da tela, estilo Spotlight. GNOME: grade de apps em tela cheia. "
                   "KDE: categorias à esquerda.",
                   lambda p: self._galeria(p, "menu", b.get("menu_formato", "win11"),
                                           lambda v: self._barra(menu_formato=v)), cheio=True)
        self.linha("tamanho", "Posição", None, lambda p: Lista(p, [("barra", "Acima do botão"), ("centro", "Centralizado")],
                                                                b["menu_posicao"], lambda v: self._barra(menu_posicao=v)).pack())
        self.linha("tamanho", "Tamanho do menu", None, self._tamanho_menu)
        self.linha("tamanho", "Apps fixados por linha", None,
                   lambda p: Seletor(p, [(str(n), n) for n in range(4, 9)], b["menu_colunas"],
                                     lambda v: self._barra(menu_colunas=int(v)), self.acento).pack())
        self.linha("pasta", "Mostrar \"Todos os apps\"", None,
                   lambda p: Alternador(p, b["menu_mostrar_todos"], lambda v: self._barra(menu_mostrar_todos=v),
                                        self.acento).pack())
        self.linha("pasta", "Mostrar apps recentes", "Os últimos apps abertos pelo menu Iniciar. Desligado, nada é guardado.",
                   lambda p: Alternador(p, b.get("menu_mostrar_recentes", False),
                                        lambda v: self._barra(menu_mostrar_recentes=v, **({} if v else {"menu_recentes": []})),
                                        self.acento).pack())
        self.linha("tamanho", "Cantos do menu", "Os estilos Windows 10 e GNOME são sempre retos.",
                   lambda p: self.escala(p, [("Retos", 0), ("Suaves", 10), ("Redondos", 20)], b["menu_cantos"],
                                         lambda v: self._barra(menu_cantos=int(v)), 0, 24, 1,
                                         lambda v: f"{int(v)}").pack())
        self.linha("olho", "Opacidade do menu", None,
                   lambda p: self.escala(p, [("Sólida", 100), ("Translúcida", 90), ("Transparente", 75)],
                                         round(b["menu_opacidade"] / 2.55),
                                         lambda v: self._barra(menu_opacidade=round(v * 2.55)),
                                         60, 100, 5, lambda v: f"{int(v)}%").pack())

    PASTAS_BUSCA = {"shell:Desktop": "Área de trabalho", "shell:Personal": "Documentos", "shell:Downloads": "Downloads",
                    "shell:My Pictures": "Imagens", "shell:My Music": "Músicas", "shell:My Video": "Vídeos"}

    def _secao_pesquisa(self, b):
        """O que a pesquisa do Iniciar acha e em que pastas ela procura."""
        import orion_barra as BARRA
        self.secao("Pesquisa do Iniciar")
        self.linha("pasta", "Achar arquivos e pastas", "Procura por qualquer parte do nome, sem ligar para acento, ordem das palavras "
                   "ou pequenos erros. A lista fica só na memória deste PC.",
                   lambda p: Alternador(p, b["busca_arquivos"], lambda v: self._barra(busca_arquivos=v), self.acento).pack())
        self.linha("pasta", "Entrar nas subpastas", "Desativado, procura só nos arquivos soltos de cada pasta.",
                   lambda p: Alternador(p, b["busca_subpastas"], lambda v: self._barra(busca_subpastas=v), self.acento).pack())
        self.linha("tamanho", "Níveis de subpasta", "Até onde entrar: 1 olha só as subpastas diretas; 3 vai mais fundo.",
                   lambda p: Seletor(p, [(str(n), n) for n in (1, 2, 3)], b["busca_niveis"],
                                     lambda v: self._barra(busca_niveis=int(v)), self.acento).pack())
        self.linha("olho", "Mostrar primeiro o que eu mais abro", "Conta o que você abre pelo Iniciar, só neste PC. "
                   "Desativado, a contagem é apagada.",
                   lambda p: Alternador(p, b["busca_aprender"], lambda v: self._barra(busca_aprender=v), self.acento).pack())
        self.linha("conversa", "Sugerir pesquisa na web", "Exibe a opção ao final dos resultados da pesquisa.",
                   lambda p: Alternador(p, b["menu_pesquisa_web"], lambda v: self._barra(menu_pesquisa_web=v),
                                        self.acento).pack())
        self.linha("conversa", "Buscador da pesquisa na web", "Onde a pesquisa abre quando você escolhe \"Pesquisar no...\".",
                   lambda p: Lista(p, [("google", "Google"), ("bing", "Bing"), ("duckduckgo", "DuckDuckGo"),
                                       ("brave", "Brave"), ("ecosia", "Ecosia"), ("youtube", "YouTube")],
                                   b.get("menu_buscador", "google"), lambda v: self._barra(menu_buscador=v)).pack())
        self.linha("windows", "Achar configurações na pesquisa", "Mostra configurações do Windows (Wi-Fi, som, tela...) "
                   "e do Mintaka nos resultados.",
                   lambda p: Alternador(p, b.get("menu_pesquisa_config", True),
                                        lambda v: self._barra(menu_pesquisa_config=v), self.acento).pack())
        self.secao("Pastas da pesquisa", largo=True)
        for pasta in b["busca_pastas"]:
            nome = self.PASTAS_BUSCA.get(pasta)
            self.linha("pasta", nome or Path(pasta).name or pasta, "Pasta do Windows" if nome else pasta,
                       lambda p, x=pasta: Botao(p, "Remover", lambda: self._mudar_pastas_busca(
                           [k for k in BARRA.ler()["busca_pastas"] if k != x], "Pasta removida da pesquisa")).pack())
        self.linha("pasta", "Adicionar pasta", "Os programas, arquivos e pastas dela aparecem na pesquisa do Iniciar.",
                   lambda p: Botao(p, "Adicionar pasta", self._adicionar_pasta_busca, acento=self.acento, icone="\ue710").pack())
        if any(p not in b["busca_pastas"] for p in self.PASTAS_BUSCA):
            self.linha("pasta", "Pastas do Windows", "Coloca de volta as que foram removidas. As que você adicionou continuam.",
                       lambda p: Botao(p, "Restaurar", lambda: self._mudar_pastas_busca(
                           list(self.PASTAS_BUSCA) + [k for k in BARRA.ler()["busca_pastas"] if k not in self.PASTAS_BUSCA],
                           "Pastas do Windows de volta")).pack())

    def _mudar_pastas_busca(self, pastas, aviso):
        self._barra(busca_pastas=pastas)
        self.salvo(aviso)
        self._esquecer("barra")
        self.mostrar("barra/pesquisa")

    def _adicionar_pasta_busca(self):
        import orion_barra as BARRA
        caminho = filedialog.askdirectory(parent=self.top, title="Escolha a pasta para a pesquisa do Iniciar")
        if not caminho:
            return
        pasta = str(Path(caminho))
        atuais = BARRA.ler()["busca_pastas"]
        if pasta.lower() in (p.lower() for p in atuais):
            self.salvo("Essa pasta já está na pesquisa")
            return
        self._mudar_pastas_busca(atuais + [pasta], "Pasta adicionada à pesquisa")

    def pagina_barra(self):
        import orion_barra as BARRA
        b = BARRA.ler()
        self.secao("Geral")

        def ligar(v):
            config.salvar(BARRA_ATIVA=v)
            msg = BARRA.iniciar() if v else BARRA.parar()
            self.salvo(msg)
        self.linha("windows", "Usar a barra de tarefas do Mintaka", "Substitui a barra do Windows enquanto estiver ativa. "
                   "Ao desativar, a barra do Windows é restaurada imediatamente.",
                   lambda p: Alternador(p, getattr(config, "BARRA_ATIVA", False), ligar, self.acento).pack())

        estilo_barra = BARRA.estilo_barra_atual(b)

        def so_barra(nome):
            BARRA.aplicar_estilo_barra(nome)
            self.salvo("Barra trocada (o menu Iniciar continua o mesmo)")
            # tamanhos e cores das outras subpáginas mudaram junto: elas são remontadas quando abrir
            for k in [k for k in self._cache if (k == "barra" or k.startswith("barra/")) and k != self.atual]:
                self._cache.pop(k)[0].destroy()
            self.mostrar(self.atual)
        self.linha("barra", "Estilo da barra", "Só a barra de tarefas. O menu Iniciar você escolhe logo abaixo e "
                   "combina com qualquer estilo.",
                   lambda p: self._galeria(p, "barra", estilo_barra, so_barra), cheio=True)
        if b.get("estilo") in BARRA.ESTILOS_DOCK or getattr(self, "_coleta", None) is not None:
            self._secao_mac(b)
        self._secao_menu(b)
        self._secao_pesquisa(b)
        self.secao("Layout")
        self.linha("tamanho", "Posição", None, lambda p: Lista(p, [("baixo", "Embaixo"), ("cima", "Em cima")],
                                                                b["posicao"], lambda v: self._barra(posicao=v)).pack())
        self.linha("tamanho", "Alinhamento dos ícones", None,
                   lambda p: Lista(p, [("esquerda", "À esquerda"), ("centro", "Centralizado")], b["alinhamento"],
                                   lambda v: self._barra(alinhamento=v)).pack())
        self.linha("legenda", "Mostrar rótulos das janelas", "Botões largos com o título de cada janela.",
                   lambda p: Alternador(p, b["mostrar_rotulos"], lambda v: self._barra(mostrar_rotulos=v),
                                        self.acento).pack())
        self.linha("tamanho", "Altura da barra", None,
                   lambda p: self.escala(p, [("Compacta", 32), ("Média", 40), ("Grande", 48)], b["altura"],
                                         lambda v: self._barra(altura=int(v)), 30, 64, 2, lambda v: f"{int(v)} px").pack())
        self.linha("tamanho", "Tamanho dos ícones", None,
                   lambda p: self.escala(p, [("Pequenos", 18), ("Médios", 20), ("Grandes", 24)], b["tamanho_icone"],
                                         lambda v: self._barra(tamanho_icone=int(v)), 16, 36, 2,
                                         lambda v: f"{int(v)} px").pack())
        self.linha("tamanho", "Cantos dos botões", None,
                   lambda p: self.escala(p, [("Retos", 0), ("Suaves", 4), ("Redondos", 8)], b["cantos"],
                                         lambda v: self._barra(cantos=int(v)), 0, 12, 1, lambda v: f"{int(v)}").pack())
        self.linha("tamanho", "Barra flutuante", "Afastada das bordas da tela, com cantos arredondados.",
                   lambda p: Alternador(p, b["flutuante"], lambda v: self._barra(flutuante=v), self.acento).pack())
        self.linha("tamanho", "Distância da borda", "Usada no modo flutuante.",
                   lambda p: self.escala(p, [("Pequena", 4), ("Média", 8), ("Grande", 14)], b["margem"],
                                         lambda v: self._barra(margem=int(v)), 0, 24, 1, lambda v: f"{int(v)} px").pack())
        self.linha("tamanho", "Cantos da barra", "Usados no modo flutuante.",
                   lambda p: self.escala(p, [("Retos", 0), ("Suaves", 10), ("Redondos", 18)], b["cantos_barra"],
                                         lambda v: self._barra(cantos_barra=int(v)), 0, 24, 1,
                                         lambda v: f"{int(v)}").pack())
        self.linha("tamanho", "Indicador de apps abertos", None,
                   lambda p: Lista(p, [("linha", "Linha"), ("ponto", "Ponto")], b["indicador"],
                                   lambda v: self._barra(indicador=v)).pack())
        self.linha("tamanho", "Contorno", "Linha discreta ao redor da barra.",
                   lambda p: Alternador(p, b["linha_topo"], lambda v: self._barra(linha_topo=v), self.acento).pack())
        self.secao("Cores")
        self.linha("windows", "Usar a cor de destaque do Windows", "Acompanha a cor definida em Personalização > Cores.",
                   lambda p: Alternador(p, b["usar_destaque_windows"], lambda v: self._barra(usar_destaque_windows=v),
                                        self.acento).pack())
        self.linha("aparencia", "Cor de destaque", "Usada no orb e no indicador de apps abertos.",
                   lambda p: self._amostras(p, ["#60cdff", self.acento, "#ffb454", "#ff6b81", "#7ee787", "#c792ea",
                                                "#ffffff"], b["cor_destaque"],
                                            lambda v: self._barra(cor_destaque=v)).pack())
        self.linha("aparencia", "Cor de fundo", None,
                   lambda p: self._amostras(p, ["#101010", "#1c1c1c", "#202020", "#0b1220", "#14101f", "#0f1a14"],
                                            b["cor_fundo"], lambda v: self._barra(cor_fundo=v)).pack())
        self.linha("aparencia", "Cor ao passar o mouse", None,
                   lambda p: self._amostras(p, ["#2b2b2b", "#2d2d2d", "#383838", "#1f2a3a", "#2a1f3a", "#1f3a2a"],
                                            b["cor_botao_hover"], lambda v: self._barra(cor_botao_hover=v)).pack())
        self.linha("aparencia", "Cor do app ativo", None,
                   lambda p: self._amostras(p, ["#333333", "#2d2d2d", "#3d3d3d", "#24344a", "#34244a", "#244a34"],
                                            b["cor_botao_ativo"], lambda v: self._barra(cor_botao_ativo=v)).pack())
        self.linha("olho", "Opacidade do fundo", "Afeta apenas o fundo; ícones e textos permanecem opacos.",
                   lambda p: self.escala(p, [("Sólida", 100), ("Translúcida", 85), ("Transparente", 60)],
                                         round(b["opacidade"] / 2.55), lambda v: self._barra(opacidade=round(v * 2.55)),
                                         40, 100, 5, lambda v: f"{int(v)}%").pack())
        self.linha("legenda", "Fonte da barra", "Usada no relógio e nos nomes. Se não estiver instalada, a barra usa "
                   "Segoe UI.",
                   lambda p: Lista(p, [(f, f) for f in self._fontes_barra(b["fonte"])],
                                   b["fonte"], lambda v: self._barra(fonte=v)).pack())
        self.linha("olho", "Efeito vidro", "Desfoca o conteúdo atrás da barra. Recomendado com opacidade abaixo de 80%.",
                   lambda p: Alternador(p, b["efeito_vidro"], lambda v: self._barra(efeito_vidro=v), self.acento).pack())
        self.secao("Monitores")
        self.linha("barra", "Barra / dock", "Aparece só no monitor principal ou em todos (vale para todos os "
                   "estilos).",
                   lambda p: Seletor(p, [("Só no principal", "principal"), ("Em todos", "todos")], b["monitores"],
                                     lambda v: self._barra(monitores=v), self.acento).pack())
        self.linha("barra", "Cada monitor com os seus apps", "Com a barra em todos os monitores, cada uma "
                   "mostra só os apps abertos nela. Desligado: todas mostram todos os apps.",
                   lambda p: Alternador(p, b["apps_por_monitor"], lambda v: self._barra(apps_por_monitor=v),
                                        self.acento).pack())
        self.linha("barra", "Barra de cima (estilo Dock)", "A barra com menu, relógio e bandeja no topo da tela.",
                   lambda p: Seletor(p, [("Só no principal", "principal"), ("Em todos", "todos"),
                                         ("Esconder", "nenhum")], b["topo_monitores"],
                                     lambda v: self._barra(topo_monitores=v), self.acento).pack())
        self.secao("Animações e orb")
        self.linha("aparencia", "Animações", "Transições ao passar o mouse, abrir e reorganizar apps.",
                   lambda p: Alternador(p, b["animacoes"], lambda v: self._barra(animacoes=v), self.acento).pack())
        self.linha("velocidade", "Velocidade das animações", None,
                   lambda p: Seletor(p, [("Lenta", 0.7), ("Normal", 1.0), ("Rápida", 1.5)],
                                     round(float(b["velocidade_animacao"]), 1),
                                     lambda v: self._barra(velocidade_animacao=float(v)), self.acento).pack())
        self.linha("robo", "Tamanho do orb", None,
                   lambda p: self.escala(p, [("Pequeno", 24), ("Médio", 30), ("Grande", 36)], b["orb_tamanho"],
                                         lambda v: self._barra(orb_tamanho=int(v)), 20, 44, 2,
                                         lambda v: f"{int(v)} px").pack())
        self.linha("robo", "Orb animado em repouso", "Mantém uma animação suave mesmo quando o assistente está inativo.",
                   lambda p: Alternador(p, b["orb_respirar"], lambda v: self._barra(orb_respirar=v), self.acento).pack())
        self.secao("Itens exibidos")
        for chave, icone, titulo in (("botao_iniciar", "windows", "Botão Iniciar"),
                                     ("orion_na_barra", "robo", "Orb do assistente"),
                                     ("mostrar_relogio", "conversa", "Relógio"), ("mostrar_data", "conversa", "Data"),
                                     ("mostrar_segundos", "conversa", "Segundos no relógio"),
                                     ("mostrar_bandeja", "som", "Rede, volume e bateria"),
                                     ("mostrar_setinha", "sino", "Ícones ocultos da bandeja"),
                                     ("mostrar_area_de_trabalho", "tamanho", "Botão Mostrar área de trabalho"),
                                     ("substituir_barra_windows", "windows", "Ocultar a barra do Windows")):
            self.linha(icone, titulo, None, lambda p, k=chave: Alternador(p, b[k], lambda v, kk=k: self._barra(**{kk: v}),
                                                                          self.acento).pack())
        self.linha("pasta", "Apps fixados", "Clique com o botão direito em um app para fixar ou desafixar. Arraste para reordenar.", lambda p: None)
        self.linha("tamanho", "Clique no monitor do sistema", "O que abre ao clicar em CPU / Memória / GPU / Disco. "
                   "O painel mostra gráficos e, com o MSI Afterburner aberto, as temperaturas.",
                   lambda p: Seletor(p, [("Painel com gráficos", True), ("Menu simples", False)], b["monitor_painel"],
                                     lambda v: self._barra(monitor_painel=bool(v)), self.acento).pack())
        self.secao("Relógio")
        self.linha("conversa", "Formato de 12 horas", "Exibe 3:45 PM em vez de 15:45.",
                   lambda p: Alternador(p, b["relogio_12h"], lambda v: self._barra(relogio_12h=v), self.acento).pack())
        self.linha("conversa", "Dia da semana na data", "Exemplo: ter. 08/12/2026.",
                   lambda p: Alternador(p, b["mostrar_dia_semana"], lambda v: self._barra(mostrar_dia_semana=v),
                                        self.acento).pack())
        self.linha("conversa", "Calendário", "Clique no relógio para ver o calendário com agenda e lembretes. "
                   "Use a roda do mouse ou as setas para trocar o mês.", lambda p: None)
        self.secao("Notificações da barra")
        self.linha("sino", "Sino de notificações", "Mostra quantas notificações há e abre o menu com todas, separadas por app. "
                   "O conteúdo fica só na memória deste PC.",
                   lambda p: Alternador(p, b["mostrar_notificacoes"], lambda v: self._barra(mostrar_notificacoes=v),
                                        self.acento).pack())
        self.linha("aparencia", "Avisos no estilo do Mintaka", "Os avisos novos saem junto do sino, no tema da barra, e os do "
                   "Windows param de aparecer. Muda a opção de faixas de cada app no Windows; volta ao normal ao desativar "
                   "ou quando a barra fecha. Precisa do sino ativado.",
                   lambda p: Alternador(p, b["notif_avisos"], lambda v: self._barra(notif_avisos=v), self.acento).pack())
        self.linha("som", "Som dos avisos", "Toca o som de notificação do Windows quando sai um aviso no estilo do Mintaka.",
                   lambda p: Alternador(p, b["notif_som"], lambda v: self._barra(notif_som=v), self.acento).pack())
        self.secao("Comportamento")
        self.linha("tamanho", "Ocultar em tela cheia", "Oculta a barra durante vídeos, jogos e apresentações em tela cheia.",
                   lambda p: Alternador(p, b["ocultar_tela_cheia"], lambda v: self._barra(ocultar_tela_cheia=v),
                                        self.acento).pack())
        self.linha("tamanho", "Fechar com o botão do meio", "Clicar com o botão do meio em um app fecha a janela.",
                   lambda p: Alternador(p, b["clique_meio_fecha"], lambda v: self._barra(clique_meio_fecha=v),
                                        self.acento).pack())
        self.linha("tamanho", "Alternar janelas com a roda do mouse", "Gire a roda sobre os apps para ir à janela seguinte ou anterior.",
                   lambda p: Alternador(p, b["rodinha_troca_janela"], lambda v: self._barra(rodinha_troca_janela=v),
                                        self.acento).pack())
        self.linha("tamanho", "Agrupar janelas do mesmo app", "Um botão por app. Com várias janelas, o clique mostra as "
                   "miniaturas. Não vale com o nome das janelas à mostra.",
                   lambda p: Alternador(p, b["agrupar"], lambda v: self._barra(agrupar=v), self.acento).pack())
        self.linha("tamanho", "Alt + Tab do Mintaka", "Troca de janela com miniaturas, no tema da barra.",
                   lambda p: Alternador(p, b["alt_tab"], lambda v: self._barra(alt_tab=v), self.acento).pack())
        self.linha("tamanho", "Win + Tab do Mintaka", "Mostra todas as janelas; digite para achar uma. Desative para usar as "
                   "áreas de trabalho virtuais do Windows.",
                   lambda p: Alternador(p, b["win_tab"], lambda v: self._barra(win_tab=v), self.acento).pack())
        self.linha("robo", "Reiniciar o Mintaka", "Encerra e abre o assistente novamente. Por voz: \"Ei, Mintaka, reinicia o Mintaka\".",
                   lambda p: Botao(p, "Reiniciar", self._reiniciar_orion, acento=self.acento).pack())

    def _galeria(self, p, tipo, atual, ao_escolher):
        """Miniaturas para escolher o formato do Iniciar (`tipo` = "menu") ou o estilo da barra ("barra")."""
        import orion_previas as PV
        tabela = PV.MENUS if tipo == "menu" else PV.BARRAS
        ops = [(k, nome, PV.previa(tipo, k, self.acento)) for k, (nome, _f) in tabela.items()]
        GradeImagens(p, ops, atual, self.acento, ao_escolher).pack(fill="x")

    def _tamanho_menu(self, p):
        """Largura e altura do Iniciar juntas: Compacto/Padrão/Grande; Personalizado mostra os dois ajustes."""
        import orion_barra as BARRA
        b = BARRA.ler()
        tam = {"l": int(b["menu_largura"]), "a": int(b["menu_altura"])}

        def fino(pai, _v, mudou):
            for chave, rot, minimo, maximo in (("l", "Largura", 460, 900), ("a", "Altura", 440, 900)):
                f = tk.Frame(pai, bg=pai["bg"])
                f.pack(anchor="e", pady=1)
                tk.Label(f, text=rot, bg=pai["bg"], fg=TEXTO3, font=UI.fonte(9)).pack(side="left", padx=(0, 6))

                def mudar(v, k=chave):
                    tam[k] = int(v)
                    mudou((tam["l"], tam["a"]))
                Deslizador(f, minimo, maximo, tam[chave], 20, lambda v: f"{int(v)} px", mudar, self.acento,
                           largura=160).pack(side="left")

        Seletor(p, [("Compacto", (560, 600)), ("Padrão", (640, 700)), ("Grande", (760, 820))],
                (tam["l"], tam["a"]),
                lambda v: self._barra(menu_largura=int(v[0]), menu_altura=int(v[1])), self.acento,
                personalizado=fino).pack()

    def _reiniciar_orion(self):
        try:
            import __main__
            if hasattr(__main__, "reiniciar_orion"):
                __main__.reiniciar_orion()
                return
        except Exception:
            pass
        self.salvo("Não foi possível reiniciar por aqui. Use o ícone do Mintaka na bandeja.")

    def pagina_chaves(self):
        self.secao("Provedores de IA", largo=True)
        for arquivo, titulo, link, desc in (
                ("chave.txt", "Groq", "https://console.groq.com/keys", "Provedor principal. Também transcreve a sua voz."),
                ("chave_gemini.txt", "Google Gemini", "https://aistudio.google.com/apikey",
                 "Provedor reserva, usado quando o limite gratuito do Groq é atingido.")):
            atual = J._ler_chave(arquivo)

            def ctrl(p, arq=arquivo, val=atual, u=link):
                campo = Campo(p, val, lambda v, a=arq: self._salvar_chave(a, v), self.acento, largura=22, oculto=True)
                campo.pack(side="left")
                olho = tk.Label(p, text=ICONES["olho"], bg=CARTAO, fg=TEXTO3, font=UI.icone(12), cursor="hand2")
                olho.pack(side="left", padx=(8, 8))
                olho.bind("<Button-1>", lambda e: campo.e.configure(show="" if campo.e.cget("show") else "•"))
                Botao(p, "Obter chave", lambda: webbrowser.open(u)).pack(side="left")
            status = "configurada" if atual else "não configurada"
            self.linha("chaves", f"{titulo}: {status}", desc, ctrl)

    @staticmethod
    def _fontes_barra(atual):
        """Fontes do seletor: as do Windows/Orion, as que os temas instalados trazem e a que está em uso."""
        import orion_plugins as PL
        fontes = ["JetBrains Mono", "Segoe UI", "Cascadia Code", "Bahnschrift"]
        for f in [t.get("fonte") for _, t in PL.temas_barra()] + [atual]:
            if isinstance(f, str) and f and f not in fontes:
                fontes.append(f)
        return fontes

    def pagina_temas(self):
        import orion_plugins as PL
        temas = [t for _, t in PL.temas_barra()]
        if getattr(self, "_coleta", None) is not None:          # índice da busca
            self._coleta += [(f"Tema {t['nome']}", f"Tema da barra {t.get('estilo', '')}".strip()) for t in temas]
            return
        self.titulo_secao(f"{len(temas)} temas")
        self.bloco(GradeTemas(self.conteudo, temas, self.acento, self._aplicar_tema))

    def pagina_plugins(self):
        import orion_plugins as PL
        if getattr(self, "_coleta", None) is not None:          # só a busca das Configurações
            for p in PL.loja():
                self._coleta.append((p.get("nome", p["id"]), p.get("descricao", "")))
            for _, t in PL.temas_barra():
                self._coleta.append((f"Tema {t['nome']}", "Tema da barra (serve em qualquer estilo)"))
            self._coleta.append(("Instalar plugin de um arquivo", "Plugin de terceiros (.zip) que não veio da loja."))
            return
        aba = getattr(self, "_aba_plugins", "instalados")
        # a lista da loja é baixada de novo cada vez que a página abre (no máximo a cada 30 s): mostra
        # os plugins novos na Loja e o botão "Atualizar" nos instalados; só remonta a página se algo mudou
        if not getattr(self, "_loja_baixando", False) \
                and time.monotonic() - getattr(self, "_loja_quando", -1e9) > 30:
            self._loja_baixando = True
            self._loja_quando = time.monotonic()
            antes = PL.catalogo()

            def baixou(ok):
                self._loja_baixando = False
                if ok:
                    if PL.catalogo() != antes:
                        self._refazer_plugins()
                elif getattr(self, "_aba_plugins", "instalados") == "loja":
                    self.salvo("Não foi possível falar com a loja. Mostrando a última lista baixada.")
            self._em_fundo(PL.atualizar_catalogo, baixou)

        # abas e busca na mesma linha (a busca vale nas duas abas)
        topo = self.bloco(tk.Frame(self.conteudo, bg=FUNDO))

        def trocar(v):
            if v != getattr(self, "_aba_plugins", "instalados"):
                self._aba_plugins = v
                self.mostrar("plugins")
        abas = [("Instalados", "instalados"), ("Loja", "loja")]
        cfg = next((p for p in PL.listar() if aba == f"cfg:{p['id']}" and PL.ativo(p) and PL.configuracoes(p)), None)
        if aba.startswith("cfg:") and cfg is None:            # plugin desligado/removido: volta para a lista
            aba = self._aba_plugins = "instalados"
        if cfg is not None:
            abas.append((str(cfg.get("nome", cfg["id"])), aba))
        Seletor(topo, abas, aba, trocar, self.acento).pack(side="left")
        if cfg is not None:
            self._pagina_config_plugin(cfg)
            return
        caixa = Caixa(topo, largura=232)
        caixa.pack(side="right")
        miolo = caixa.dentro
        tk.Label(miolo, text="", bg=CAMPO, fg=TEXTO3, font=UI.icone(10)).pack(side="left", padx=(10, 0))
        var = tk.StringVar(value=getattr(self, "_busca_plugins", ""))
        entrada = tk.Entry(miolo, textvariable=var, bg=CAMPO, fg=TEXTO, insertbackground=TEXTO, relief="flat", bd=0,
                           highlightthickness=0, font=UI.fonte(10), width=24)
        entrada.pack(side="left", padx=8, pady=3)
        entrada.bind("<FocusIn>", lambda e: caixa.acender(self.acento))
        entrada.bind("<FocusOut>", lambda e: caixa.acender())
        dica = tk.Label(miolo, text="Buscar plugin", bg=CAMPO, fg=TEXTO3, font=UI.fonte(10), cursor="xterm")
        dica.bind("<Button-1>", lambda e: entrada.focus_set())

        def mostrar_dica(*_):
            if var.get():
                dica.place_forget()
            else:
                dica.place(in_=entrada, x=0, rely=0.5, anchor="w")
        var.trace_add("write", mostrar_dica)
        mostrar_dica()

        itens = PL.loja()
        mostrar = [p for p in itens if p["instalado"]] if aba == "instalados" else itens
        self.titulo_secao("Plugins instalados" if aba == "instalados" else "Loja de plugins")
        lista = self.bloco(tk.Frame(self.conteudo, bg=FUNDO))   # a lista ou o aviso de "nada aqui", no mesmo lugar
        painel = PainelPlugins(lista, self.acento, self._detalhes_plugin)
        for p in mostrar:
            painel.adicionar(p, lambda par, pl=p: self._controles_plugin(par, pl))
        vazio = tk.Label(lista, bg=FUNDO, fg=TEXTO3, font=UI.fonte(10), anchor="w")

        def filtrar(*_):
            self._busca_plugins = var.get()
            n = painel.filtrar(var.get()) if mostrar else 0
            if n:
                vazio.pack_forget()
                painel.pack(fill="x")
            else:
                painel.pack_forget()          # sem o cartão vazio (virava uma faixa fininha)
                vazio.configure(text="Nenhum plugin encontrado." if mostrar else
                                ("Buscando plugins…" if getattr(self, "_loja_baixando", False) else
                                 "Nenhum plugin aqui ainda." if aba == "instalados" else "A loja está vazia."))
                vazio.pack(fill="x", padx=4, pady=(4, 0))
        var.trace_add("write", filtrar)
        filtrar()

        if aba == "instalados":
            self.secao("Plugins de fora da loja", largo=True)
            self.linha("pasta", "Instalar plugin de um arquivo",
                       "Um .zip com o plugin.json dentro. Plugins que não vêm da loja do Mintaka não são verificados.",
                       lambda par: (Botao(par, "Escolher arquivo", self._instalar_arquivo).pack(side="left", padx=(0, 8)),
                                    Botao(par, "Abrir pasta", lambda: (PL.PASTA.mkdir(exist_ok=True),
                                                                       os.startfile(str(PL.PASTA)))).pack(side="left")))

    def _pagina_config_plugin(self, p):
        """Aba com as opções de um plugin (botão "Configurar" na lista)."""
        import orion_barra as BARRA
        import orion_plugins as PL
        b = BARRA.ler()
        self.secao(f"Configurações de {p.get('nome', p['id'])}", icone=icone_plugin(p),
                   sub=p.get("descricao", ""), largo=True)
        if p.get("precisa_estilo") and b.get("estilo") != p["precisa_estilo"]:
            self.linha("aparencia", "Estas opções valem no estilo Dock",
                       "A barra não está no estilo Dock agora. Ligue para ver as mudanças.",
                       lambda par: Botao(par, "Usar estilo Dock", lambda: (BARRA.aplicar_estilo_barra(p["precisa_estilo"]),
                                                                          self.salvo("Estilo Dock aplicado"),
                                                                          self._refazer_plugins()),
                                         acento=self.acento).pack())
        for c in PL.configuracoes(p):
            k = c["chave"]
            if c.get("opcoes"):
                ctrl = (lambda par, c=c, k=k: Seletor(par, [(str(r), v) for r, v in c["opcoes"]], b.get(k),
                                                      lambda v, k=k: self._barra(**{k: v}), self.acento).pack())
            else:
                ctrl = (lambda par, k=k: Alternador(par, bool(b.get(k)), lambda v, k=k: self._barra(**{k: v}),
                                                    self.acento).pack())
            self.linha(c.get("icone", "aparencia"), c["nome"], c.get("descricao", ""), ctrl)

    def _controles_plugin(self, par, p):
        """Instalar (ou Desinstalar) e, se instalado, o interruptor embaixo."""
        import orion_plugins as PL
        if p["instalado"]:
            if p["ligado"] and PL.configuracoes(p):
                def abrir_cfg(i=p["id"]):
                    self._aba_plugins = f"cfg:{i}"
                    self.mostrar("plugins")
                Botao(par, "Configurar", abrir_cfg, largura=12).pack(anchor="e", pady=(0, 6))
            if p.get("atualizacao"):
                Botao(par, f"Atualizar ({p.get('versao_loja')})", lambda: self._atualizar_plugin(p),
                      acento=self.acento, largura=12).pack(anchor="e", pady=(0, 6))
            Botao(par, "Desinstalar", lambda: self._desinstalar_plugin(p), largura=12).pack(anchor="e")

            def mudar(v):
                PL.definir(p["id"], v)
                self.salvo("Plugin ligado" if v else "Plugin desligado")
                if p.get("temas_barra"):
                    self._refazer_plugins()
            Alternador(par, p["ligado"], mudar, self.acento).pack(anchor="e", pady=(6, 0))
        elif p.get("na_loja"):
            Botao(par, "Instalar", lambda: self._instalar_plugin(p), acento=self.acento, largura=12).pack(anchor="e")

    def _refazer_plugins(self):
        """Monta a página de novo (já; ou quando você voltar para ela)."""
        if self.atual == "plugins":
            self.mostrar("plugins")
        else:
            velho = self._cache.pop("plugins", None)
            if velho:
                velho[0].destroy()

    def _instalar_plugin(self, p):
        import orion_plugins as PL
        if getattr(self, "_instalando", None):
            return
        self._instalando = p["id"]
        self.salvo(f"Baixando {p.get('nome', p['id'])}…")

        def fim(erro):
            self._instalando = None
            self.salvo(erro or f"{p.get('nome', p['id'])} instalado"
                       + (". Ligue ele para usar." if p.get("python") else "."))
            self._refazer_plugins()
        self._em_fundo(lambda: PL.instalar(p["id"]), fim)

    def _atualizar_plugin(self, p):
        import orion_plugins as PL
        if getattr(self, "_instalando", None):
            return
        self._instalando = p["id"]
        nome = p.get("nome", p["id"])
        self.salvo(f"Atualizando {nome}…")

        def fim(erro):
            self._instalando = None
            self.salvo(erro or f"{nome} atualizado para a versão {p.get('versao_loja')}.")
            self._esquecer("barra")
            self._refazer_plugins()
        self._em_fundo(lambda: PL.atualizar(p["id"]), fim)

    def _desinstalar_plugin(self, p):
        import orion_plugins as PL
        nome = p.get("nome", p["id"])
        volta = " Você pode instalar de novo pela loja." if p.get("na_loja") else \
            " Ele não está na loja: para ter de novo, vai precisar do arquivo dele."
        if not confirmar(self.top, f"Desinstalar {nome}?", "A pasta do plugin será apagada." + volta,
                         acento=self.acento, sim="Desinstalar"):
            return
        erro = PL.desinstalar(p["id"])
        self.salvo(erro or f"{nome} desinstalado.")
        self._esquecer("barra")
        self._refazer_plugins()

    def _instalar_arquivo(self):
        import orion_plugins as PL
        arq = filedialog.askopenfilename(parent=self.top, title="Escolha o plugin (.zip)",
                                         filetypes=[("Plugin do Mintaka", "*.zip")])
        if not arq:
            return
        p, dados, ok, erro = PL.ler_zip(arq)
        if erro:
            confirmar(self.top, "Não dá para instalar", erro, so_ok=True, acento=self.acento)
            return
        nome = p.get("nome", p["id"])
        if not ok:
            aviso = (f"\"{nome}\" (por {p.get('autor') or 'autor desconhecido'}) não veio da loja do Mintaka e não foi "
                     "verificado. Plugins de terceiros podem deixar o Mintaka instável, mudar suas configurações ou, "
                     "se tiverem código, fazer qualquer coisa no seu PC. Só instale se você confia em quem fez.")
            if p.get("python") or p.get("app"):
                aviso += "\n\nEste plugin TEM CÓDIGO (programa ou Python). Ele vai ficar desligado até você ligar."
            if not confirmar(self.top, "Plugin de terceiro", aviso, acento="#f0b86e", sim="Instalar mesmo assim"):
                return
        erro = PL.instalar_zip(p, dados, ok)
        self.salvo(erro or f"{nome} instalado.")
        self._refazer_plugins()

    def _detalhes_plugin(self, p):
        """Janelinha com as informações do plugin (como a página de uma extensão)."""
        import orion_plugins as PL
        velho = getattr(self, "_janela_plugin", None)
        if velho is not None and velho.winfo_exists():
            velho.destroy()
        d = self._janela_plugin = tk.Toplevel(self.top)
        d.title(p.get("nome", p["id"]))
        d.configure(bg=CARTAO)
        d.resizable(False, False)
        d.transient(self.top)
        d.bind("<Escape>", lambda e: d.destroy())
        BarraTitulo(d, bg=CARTAO, titulo=p.get("nome", p["id"]), minimizar=False, maximizar=False)
        cab = tk.Canvas(d, width=520, height=104, bg=CARTAO, highlightthickness=0)
        cab.pack(fill="x")
        ret_arredondado(cab, 24, 22, 84, 82, 10, fill=CONTROLE, outline=CONTROLE_BORDA)
        cab.create_text(54, 52, text=icone_plugin(p), font=UI.icone(26), fill=self.acento)
        cab.create_text(102, 26, text=p.get("nome", p["id"]), anchor="nw", font=UI.titulo(16), fill=TEXTO)
        info = "  ·  ".join(x for x in (f"por {p['autor']}" if p.get("autor") else "",
                                         f"versão {p['versao']}" if p.get("versao") else "", p["id"]) if x)
        cab.create_text(102, 58, text=info, anchor="nw", font=UI.fonte(9), fill=TEXTO3)
        ok = p.get("verificado")
        cab.create_text(102, 78, anchor="nw", font=UI.fonte(9), fill=self.acento if ok else "#f0b86e",
                        text="  Verificado pelo Mintaka" if ok else "  De terceiro: não verificado pelo Mintaka")
        corpo = []
        if p.get("descricao"):
            corpo.append(p["descricao"])
        if p.get("detalhes"):
            corpo.append(p["detalhes"])
        o_que = []
        if p.get("temas_barra"):
            o_que.append(f"{len(p['temas_barra'])} temas da barra")
        if p.get("barra"):
            o_que.append("opções da barra de tarefas")
        if p.get("python"):
            o_que.append("comandos de voz (tem código Python)")
        if p.get("app"):
            o_que.append(f"um programa ({p['app']})")
        if o_que:
            corpo.append("O que ele traz: " + ", ".join(o_que) + ".")
        corpo.append("Situação: " + ("instalado e " + ("ligado" if p.get("ligado") else "desligado")
                                     if p.get("instalado") else "não instalado") + ".")
        tk.Label(d, text="\n\n".join(corpo), bg=CARTAO, fg=TEXTO2, font=UI.fonte(10), justify="left", anchor="w",
                 wraplength=472).pack(fill="x", padx=24, pady=(4, 20))
        temas = [t for t in p.get("temas_barra") or [] if isinstance(t, dict) and t.get("nome")]
        if temas:                                   # prévia (aplica só se o plugin estiver instalado e ligado)
            def escolher(t):
                if p.get("ligado"):
                    self._aplicar_tema(t)
                else:
                    self.salvo("Instale o plugin para usar este tema.")
            GradeTemas(d, temas, self.acento, escolher).pack(fill="x", padx=24, pady=(0, 20))
        rodape = tk.Frame(d, bg=FUNDO)
        rodape.pack(fill="x")

        def e_fecha(acao):
            d.destroy()
            acao()
        Botao(rodape, "Fechar", d.destroy, largura=10).pack(side="right", padx=(8, 24), pady=16)
        if p.get("instalado") and p.get("app") and p.get("ligado"):
            Botao(rodape, "Abrir", lambda: e_fecha(lambda: self.salvo(PL.abrir_app(p["id"]) or f"Abrindo {p.get('nome')}…")),
                  acento=self.acento).pack(side="right", padx=(0, 8), pady=16)
        if p.get("instalado"):
            Botao(rodape, "Desinstalar", lambda: e_fecha(lambda: self._desinstalar_plugin(p))).pack(side="right", pady=16)
            pasta = p.get("_pasta") or PL.PASTA / p["id"]
            Botao(rodape, "Abrir pasta", lambda: os.startfile(str(pasta))).pack(side="right", padx=(0, 8), pady=16)
        elif p.get("na_loja"):
            Botao(rodape, "Instalar", lambda: e_fecha(lambda: self._instalar_plugin(p)),
                  acento=self.acento).pack(side="right", pady=16)
        d.update_idletasks()
        x = self.top.winfo_rootx() + (self.top.winfo_width() - d.winfo_width()) // 2
        y = self.top.winfo_rooty() + (self.top.winfo_height() - d.winfo_height()) // 3
        d.geometry(f"+{max(0, x)}+{max(0, y)}")
        d.focus_force()

    def _em_fundo(self, tarefa, fim):
        """Roda `tarefa` numa thread e chama `fim(resultado)` na thread da interface."""
        res = []
        threading.Thread(target=lambda: res.append(tarefa()), daemon=True).start()

        def olhar():
            if not self.top.winfo_exists():
                return
            if res:
                fim(res[0])
            else:
                self.top.after(100, olhar)
        self.top.after(100, olhar)

    def _aplicar_tema(self, tema):
        import orion_plugins as PL
        msg = PL.aplicar_tema_barra(tema)
        self._guardar_mtimes()
        self._esquecer("barra")          # a página da barra mostra as cores novas
        self.salvo(msg)

    def pagina_sobre(self):
        cv = self.bloco(tk.Canvas(self.conteudo, height=150, bg=FUNDO, highlightthickness=0))

        def desenhar(_=None):
            W = cv.winfo_width()
            cv.delete("all")
            ret_arredondado(cv, 0, 0, W - 1, 149, 12, fill=CARTAO, outline=BORDA)
            cv.create_image(85, 75, image=orb_imagem(self._tema(), 54))
            cv.create_text(162, 58, text=config.NOME_ASSISTENTE, anchor="w", fill=TEXTO, font=UI.titulo(24))
            cv.create_text(163, 94, text=config.SIGNIFICADO_NOME, anchor="w", fill=TEXTO2, font=UI.fonte(10),
                           width=max(200, W - 190))
        cv.bind("<Configure>", desenhar)

        self.secao("Versão e atualizações", largo=True)
        self.linha("windows", "Versão do Windows", versao_do_windows(), lambda p: None)
        self.linha("info", "Versão do Mintaka", J.CAMINHOS.VERSAO, lambda p: None)
        self._linha_atualizacao()
        self.secao("Código aberto")
        self.linha("windows", "Repositório no GitHub", J.CAMINHOS.REPOSITORIO.replace("https://", ""),
                   lambda p: Botao(p, "Abrir", lambda: webbrowser.open(J.CAMINHOS.REPOSITORIO), acento=self.acento).pack())
        self.secao("Diagnóstico")
        self.linha("log", "Registro de atividade", "Tudo o que foi ouvido, ignorado e executado. Útil para diagnosticar problemas.",
                   lambda p: Botao(p, "Abrir registro", lambda: os.startfile(str(J.ARQ_LOG))).pack())
        self.linha("pasta", "Pasta de instalação", str(J.RAIZ),
                   lambda p: Botao(p, "Abrir pasta", lambda: os.startfile(str(J.RAIZ))).pack())
        self.secao("Comandos de voz", largo=True)
        for frase, o_que in (
                ("Ei, Mintaka, abre o Discord", "Abre ou traz o app para a frente"),
                ("Dispensado", "Oculta o orb (configurável em Escuta e ativação)"),
                ("Ei, Mintaka, minimiza o YouTube", "Controla janelas"),
                ("Ei, Mintaka, lembra que…", "Salva uma informação na memória"),
                ("Ei, Mintaka, libera a pasta Imagens", "Autoriza uma pasta, com confirmação"),
                ("Ei, Mintaka, desliga", "Encerra o assistente")):
            self.linha("mic", frase, o_que, lambda p: None)

    def _linha_atualizacao(self):
        """Linha "Atualizações": procura ao abrir a página e no botão; com versão nova, o botão instala."""
        import orion_extras as X
        botao = []
        ctrl = self.linha("info", "Atualizações", "Procura e instala versões novas do Mintaka.",
                          lambda p: botao.append(Botao(p, "Procurar atualizações", lambda: clicar(), acento=self.acento)))
        if ctrl is None:                         # montando o índice da busca
            return
        botao = botao[0]
        botao.pack()
        painel, linha = self._linhas["Atualizações"]
        estado = {"ocupado": False, "nova": None}

        def mostrar(texto, rotulo="Procurar atualizações"):
            estado["ocupado"] = False
            if painel.winfo_exists():            # a página pode ter sido refeita enquanto isso
                painel.itemconfigure(linha["d"], text=texto)
                botao.configure(text=rotulo)
                painel._agendar()

        def resultado(nova):
            estado["nova"] = nova
            if nova:
                v = nova["tag_name"].lstrip("v")
                mostrar(f"A versão {v} está disponível.", f"Atualizar para a {v}")
            else:
                hora = time.strftime("%H:%M", time.localtime(X._CONFERIDA["quando"]))
                mostrar(f"O Mintaka está atualizado. Última verificação às {hora}.")

        def tarefa():
            try:
                return True, X.procurar_versao_nova()
            except Exception as e:
                J.log(f"procurar atualização: {e!r}")
                return False, None

        def procurar():
            mostrar("Procurando atualizações…")
            estado["ocupado"] = True
            self._em_fundo(tarefa, lambda r: resultado(r[1]) if r[0] else
                           mostrar("Não foi possível procurar agora. Verifique a internet e tente de novo."))

        def instalar(nova):
            v = nova["tag_name"].lstrip("v")
            if not confirmar(self.top, f"Atualizar para a versão {v}?",
                             "O Mintaka baixa o instalador e abre para você. Suas chaves, memória e configurações "
                             "continuam.", acento=self.acento, sim="Atualizar"):
                return
            mostrar(f"Baixando a versão {v}…", "Baixando…")
            estado["ocupado"] = True

            def baixar():
                try:
                    return X._instalar_atualizacao(nova)
                except Exception as e:
                    J.log(f"instalar atualização: {e!r}")
                    return "Não foi possível abrir o instalador. Tente de novo."
            self._em_fundo(baixar, lambda msg: mostrar(msg, f"Atualizar para a {v}"))

        def clicar():
            if not estado["ocupado"]:
                instalar(estado["nova"]) if estado["nova"] else procurar()

        if time.time() - X._CONFERIDA["quando"] < 600:      # acabou de conferir: não pergunta ao GitHub de novo
            resultado(X._CONFERIDA["nova"])
        else:
            procurar()

    # ---------- ações ----------
    def _mudar_nome(self, v):
        if not v:
            return
        self.salvar(NOME_ASSISTENTE=v)
        if J.PORTEIRO:
            J.PORTEIRO.montar_gramatica()

    def _pausar(self, v):
        if self.E.pausado != v:
            self.E.pedir_pausa = True
        self.salvo("Escuta pausada" if v else "Escuta ligada")

    def _alternar_inicio(self, v):
        ok = definir_iniciar_com_windows(v)
        self.salvo(("Vai abrir com o Windows" if v else "Não abre mais com o Windows") if ok else "Não consegui mudar")

    def _testar_sons(self):
        import threading
        import orion_sons

        def tocar():
            orion_sons.tocar("abrir", esperar=True, forcar=True)
            time.sleep(0.25)
            orion_sons.tocar("fechar", esperar=True, forcar=True)
        threading.Thread(target=tocar, daemon=True).start()

    def _testar_voz(self):
        import threading
        nome = config.SEU_NOME or "senhor"
        threading.Thread(target=J.falar, args=(f"Olá, {nome}. Esta é a minha voz agora.",), daemon=True).start()

    def _mudar_tema(self, chave):
        if chave == config.TEMA:
            return
        self.salvar(TEMA=chave)
        self.app.reconstruir()
        aplicar_paleta(self._cor_acento())       # as cores de todas as janelas seguem o tema novo
        self.recriar("aparencia").salvo("Tema aplicado")
        self._previa()

    def _restaurar_padroes(self):
        """Volta as opções desta tela ao padrão do config.py (nome, cidade e chaves ficam)."""
        import json
        if not confirmar(self.top, "Restaurar os padrões?",
                         "Voz, escuta, aparência, alertas e personalidade voltam ao padrão. Seu nome, o nome do "
                         "assistente, a cidade, as chaves e a barra de tarefas não mudam.",
                         acento=self.acento, sim="Restaurar"):
            return
        manter = {"SEU_NOME", "NOME_ASSISTENTE", "CIDADE", "CONFIGURADO", "BARRA_ATIVA"}
        try:
            fonte = Path(config.__file__).read_text(encoding="utf-8")
            padroes = {}
            exec(fonte.split("#  Configurações feitas pela janela")[0], padroes)
            arq = config.ARQ_PERSONALIZADAS
            dados = json.loads(arq.read_text(encoding="utf-8")) if arq.exists() else {}
            for k in list(dados):
                if k not in manter and k in padroes:
                    del dados[k]
                    setattr(config, k, padroes[k])
            arq.write_text(json.dumps(dados, ensure_ascii=False, indent=2), encoding="utf-8")
        except Exception as e:
            J.log(f"erro ao restaurar padrões: {e!r}")
            self.salvo("Não consegui restaurar")
            return
        self.app.reconstruir()
        aplicar_paleta(self._cor_acento())
        self.recriar().salvo("Padrões restaurados")

    def _mudar_visual(self, escolha):
        self.salvar(VISUAL=escolha)
        self.app.gal_falhou = False
        self.app.reconstruir()
        self._previa()

    def _mudar_tamanho(self, v):
        self.salvar(TAMANHO_BOLINHA=round(v, 1))
        self.app.reconstruir()
        self._previa()

    def _previa(self):
        self.E.previa_ate = time.time() + 3

    def _remover_pasta(self, apelido):
        J.remover_pasta(apelido)
        self.salvo("Pasta removida")
        self.mostrar("pastas")

    def _adicionar_pasta(self):
        caminho = filedialog.askdirectory(parent=self.top, title="Escolha a pasta para liberar ao Mintaka")
        if not caminho:
            return
        p = Path(caminho).resolve()
        motivo = J._pasta_proibida(p)
        if motivo:
            confirmar(self.top, "Não dá para liberar", motivo, so_ok=True, acento=self.acento)
            return
        apelido = p.name.lower()
        if confirmar(self.top, "Liberar esta pasta?",
                     f"O Mintaka vai poder procurar, abrir, ler e editar arquivos em:\n\n{p}\n\nApelido: {apelido}",
                     acento=self.acento):
            extras = J.carregar_json(J.ARQ_PASTAS, {})
            extras[apelido] = str(p)
            J.salvar_json(J.ARQ_PASTAS, extras)
            J.log(f"pasta liberada pelas configurações: {p}")
            self.salvo("Pasta liberada")
            self.mostrar("pastas")

    def _salvar_chave(self, arquivo, valor):
        (J.DADOS / arquivo).write_text((valor or "cole_sua_chave_aqui") + "\n", encoding="utf-8")
        J.atualizar_chaves()
        self.salvo("Chave salva")
        self.mostrar("chaves")




# ============================================================
#  ABRIR COM O WINDOWS
# ============================================================
def _atalho_inicio(nome=J.CAMINHOS.NOME):
    return Path(os.environ.get("APPDATA", "")) / r"Microsoft\Windows\Start Menu\Programs\Startup" / f"{nome}.lnk"


def iniciar_com_windows_ativo():
    return _atalho_inicio().exists() or _atalho_inicio("Orion").exists()     # "Orion": criado até a 1.1


def definir_iniciar_com_windows(ligar):
    atalho = _atalho_inicio()
    try:
        if not ligar:
            atalho.unlink(missing_ok=True)
            _atalho_inicio("Orion").unlink(missing_ok=True)
            return True
        if J.CAMINHOS.EXE.exists():                       # o jeito novo: aponta para o Orion.exe
            alvo, args = J.CAMINHOS.EXE, ""
        else:
            exe = Path(sys.executable)
            pyw = exe.with_name("pythonw.exe")
            alvo, args = (pyw if pyw.exists() else exe), f'"{J.PASTA / "orion_app.pyw"}"'
        env = {**os.environ, "ORION_ATALHO": str(atalho), "ORION_ALVO": str(alvo),
               "ORION_ARGS": args, "ORION_PASTA": str(J.RAIZ)}
        cmd = ("$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:ORION_ATALHO); "
               "$s.TargetPath=$env:ORION_ALVO; $s.Arguments=$env:ORION_ARGS; "
               "$s.WorkingDirectory=$env:ORION_PASTA; $s.Description='Mintaka - assistente de voz'; $s.Save()")
        subprocess.run(["powershell", "-NoProfile", "-Command", cmd], env=env, timeout=20,
                       creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        if not atalho.exists():
            return False
        _atalho_inicio("Orion").unlink(missing_ok=True)      # os dois juntos abririam o app duas vezes
        return True
    except Exception as e:
        J.log(f"erro ao mudar 'abrir com o Windows': {e!r}")
        return False
