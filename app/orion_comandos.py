"""Comandos falados resolvidos no próprio PC, sem esperar a IA.

1. arrumar(): tira "por favor", "você pode...", "pra mim" e acerta o verbo. A transcrição troca muito o final dele
   ("abri", "abro", "abra", "abrir" = "abre"), e antes qualquer variação dessas ia para a IA.
2. local(): reconhece os pedidos mais comuns. Na dúvida devolve None e a IA decide.
"""
import re
import sys

import config
import orion_apps as APPS

NAO_FEITO = re.compile(r"Pergunte ao usuário exatamente: '(.+)' e espere", re.S)


def _J():
    return sys.modules.get("jarvis") or sys.modules["__main__"]


# ============================================================
#  ARRUMAR A FRASE
# ============================================================
# forma certa -> jeitos que aparecem na transcrição (só valem quando são a primeira palavra do pedido)
_FORMAS = {
    "abre": "abra abri abro abrir abriu abrem abram abrindo",
    "fecha": "feche fechar fecho fechei fechou",
    "inicia": "inicie iniciar inicio iniciou",
    "executa": "execute executar executo",
    "minimiza": "minimize minimizar minimizo",
    "maximiza": "maximize maximizar maximizo",
    "restaura": "restaure restaurar restauro",
    "foca": "foque focar foco",
    "aumenta": "aumente aumentar aumento aumentei",
    "sobe": "suba subir subo",
    "diminui": "diminua diminuir diminuo reduz reduza reduzir",
    "abaixa": "abaixe abaixar abaixo baixe baixar baixo baixa",
    "coloca": "coloque colocar coloco bota bote botar poe ponha por deixa deixe deixar",
    "liga": "ligue ligar ligo",
    "desliga": "desligue desligar desligo",
    "ativa": "ative ativar ativo habilita habilite habilitar",
    "desativa": "desative desativar desativo desabilita desabilite desabilitar",
    "reinicia": "reinicie reiniciar reinicio",
    "toca": "toque tocar toco",
    "pausa": "pause pausar pauso",
    "continua": "continue continuar continuo",
    "pula": "pule pular pulo",
    "para": "pare parar paro interrompe interrompa interromper encerra encerre encerrar finaliza finalize finalizar",
    "comeca": "comece comecar comeco",
    "muda": "mude mudar mudo troca troque trocar",
    "muta": "mute mutar muto silencia silencie silenciar",
    "desmuta": "desmute desmutar desmuto",
    "manda": "mande mandar mando",
    "move": "mova mover movo",
    "marca": "marque marcar marco",
    "adiciona": "adicione adicionar adiciono acrescenta acrescente inclui inclua incluir anota anote anotar",
    "tira": "tire tirar tiro remove remova remover",
    "mostra": "mostre mostrar mostro exibe exiba exibir",
    "esconde": "esconda esconder escondo oculta oculte ocultar",
    "bloqueia": "bloqueie bloquear bloqueio trava trave travar",
    "cria": "crie criar crio faz faca fazer",
    "atualiza": "atualize atualizar atualizo",
    "lembra": "lembre lembrar lembro",
    "avisa": "avise avisar aviso",
}
VERBOS = {f: certo for certo, formas in _FORMAS.items() for f in [certo, *formas.split()]}

_COMECO = re.compile(r"(?:e ai|ei|oi|entao|agora|ok|okay|certo|beleza|olha|pronto|orion|mintaka|cara|mano|por favor|ai)\s+")
_PEDIDO = re.compile(r"(?:sera que )?(?:(?:voce |vc |ce |tu )?(?:pode|poderia|podia|consegue|conseguiria) (?:me )?|da pra (?:voce )?|tem como (?:voce )?|"
                     r"(?:eu )?(?:quero|queria|gostaria|preciso) (?:que|de que) (?:voce |vc )?|(?:eu )?(?:quero|queria|gostaria de|preciso) )")
_FIM = re.compile(r"\s+(?:por favor|pra mim|para mim|por gentileza|pra gente|ai|agora|aqui|mano|cara|velho|orion|mintaka|obrigado|obrigada|"
                  r"valeu|ta|ta bom|viu|senhor|(?:no|do) meu (?:pc|computador)|(?:no|do) (?:pc|computador))$")


def arrumar(t):
    """t já normalizado (minúsculo, sem acento). Devolve o pedido direto: "você pode abrir o X pra mim" -> "abre o x"."""
    t = " ".join(t.split())
    t = re.sub(r"\b(por favor|por gentileza|pra mim|para mim)\b", " ", t)
    t = " ".join(t.split())
    while (m := _COMECO.match(t)) and m.end() < len(t):
        t = t[m.end():]
    m = _PEDIDO.match(t)
    if m and (t[m.end():].split() or [""])[0] in VERBOS:
        t = t[m.end():]
    primeira, _, resto = t.partition(" ")
    if primeira == "me" and resto.split(" ")[0] in VERBOS:              # "me avisa", "me abre o..."
        verbo, _, resto = resto.partition(" ")
        verbo = VERBOS[verbo]
        t = f"me {verbo} {resto}" if verbo in ("lembra", "avisa") else f"{verbo} {resto}"
    elif primeira in VERBOS and resto:
        t = f"{VERBOS[primeira]} {resto}"
    if not t.startswith("toca "):                                       # nome de música pode terminar com "agora"
        while (m := _FIM.search(t)) and m.start() > 0:
            t = t[:m.start()]
    return t.strip()


def quantos_pedidos(texto):
    """Quantas ações a frase pede ("abre o X e aumenta o volume" = 2)."""
    t = arrumar(_J()._normalizar(texto))
    primeira = t.split(" ")[0] if t else ""
    if primeira not in VERBOS:
        return 1
    return 1 + len([1 for m in re.finditer(r"(?:\be|\bdepois|\btambem) (?:depois |tambem |me )?(\w+)", t)
                    if m.group(1) in VERBOS or ("abre " in t and m.group(1) in ("o", "a"))])


def _trecho(original, pedaco):
    """O mesmo trecho com os acentos e maiúsculas de como veio ("leite e cafe" -> "leite e café")."""
    J = _J()
    palavras = [(p, J._normalizar(p).strip()) for p in original.split()]
    palavras = [(p, n) for p, n in palavras if n]
    alvo = pedaco.split()
    for i in range(len(palavras) - len(alvo) + 1):
        if [n for _, n in palavras[i:i + len(alvo)]] == alvo:
            return " ".join(p for p, _ in palavras[i:i + len(alvo)]).strip(" ,.!?")
    return pedaco


# ============================================================
#  NÚMEROS E DURAÇÕES
# ============================================================
_NUM = {"um": 1, "uma": 1, "dois": 2, "duas": 2, "tres": 3, "quatro": 4, "cinco": 5, "seis": 6, "sete": 7, "oito": 8,
        "nove": 9, "dez": 10, "onze": 11, "doze": 12, "quinze": 15, "vinte": 20, "trinta": 30, "quarenta": 40,
        "cinquenta": 50, "sessenta": 60, "setenta": 70, "oitenta": 80, "noventa": 90, "cem": 100}
_N = r"(?:\d+|" + "|".join(sorted(_NUM, key=len, reverse=True)) + r")"
_UNID = r"(?:segundos?|minutos?|minutinhos?|min|horas?)"
_DUR = rf"(?:meia hora|{_N} {_UNID}(?: e (?:meia|{_N} {_UNID}))?)"


def _numero(p):
    return int(p) if p.isdigit() else _NUM[p]


def duracao(t):
    """"uma hora e meia" -> 90.0 (minutos)."""
    if t == "meia hora":
        return 30.0
    total, ultimo = 0.0, 0.0
    for n, unidade in re.findall(rf"({_N}) ({_UNID})", t):
        ultimo = 1 / 60 if unidade.startswith("seg") else 60.0 if unidade.startswith("hora") else 1.0
        total += _numero(n) * ultimo
    return total + (ultimo / 2 if t.endswith("e meia") else 0)


def _conta(texto):
    """"Quanto é 7 mais 3?", "15% de 80", "12 vezes 8"."""
    t = texto.lower().strip(" ?.!").replace("÷", "/").replace("×", "x")
    t = re.sub(r"(\d)\.(?=\d{3}\b)", r"\1", t)                     # 1.000 -> 1000
    n = r"(\d+(?:,\d+)?)"
    m = re.fullmatch(rf"(?:quanto (?:é|e|dá|da|que é|que dá) |calcula )?{n} ?(%|por cento|mais|\+|menos|-|vezes|x|\*|dividido por|/)"
                     rf" ?(?:de )?{n}", t)
    if not m:
        return None
    a, b = (float(m.group(i).replace(",", ".")) for i in (1, 3))
    op = m.group(2)
    if op in ("%", "por cento"):
        if not re.search(r"(%|por cento) de ", t):
            return None
        r = a * b / 100
    elif op in ("mais", "+"):
        r = a + b
    elif op in ("menos", "-"):
        r = a - b
    elif op in ("vezes", "x", "*"):
        r = a * b
    elif b == 0:
        return "Não dá para dividir por zero."
    else:
        r = a / b
    return f"{round(r, 2):g}".replace(".", ",") + "." if abs(r) < 1e6 else None


# ============================================================
#  PEDIDOS
# ============================================================
SITES = {
    "youtube": "youtube.com", "youtube music": "music.youtube.com", "gmail": "mail.google.com", "google": "google.com",
    "netflix": "netflix.com", "twitch": "twitch.tv", "instagram": "instagram.com", "facebook": "facebook.com",
    "tiktok": "tiktok.com", "twitter": "x.com", "github": "github.com", "reddit": "reddit.com", "udemy": "udemy.com",
    "whatsapp": "web.whatsapp.com", "whatsapp web": "web.whatsapp.com", "zap": "web.whatsapp.com",
    "google drive": "drive.google.com", "drive": "drive.google.com", "google maps": "maps.google.com",
    "chat gpt": "chatgpt.com", "chatgpt": "chatgpt.com", "linkedin": "linkedin.com", "mercado livre": "mercadolivre.com.br",
    "amazon": "amazon.com.br", "prime video": "primevideo.com", "disney plus": "disneyplus.com", "spotify": "open.spotify.com",
    "pinterest": "pinterest.com", "google tradutor": "translate.google.com", "google agenda": "calendar.google.com",
}
_ATUAL = r"(?:isso|isto|essa|esta|essa janela|esta janela|a janela|janela|ela|ele|aqui|essa aqui)"
_PASTA = {"downloads": "downloads", "download": "downloads", "documentos": "documentos", "imagens": "imagens",
          "fotos": "imagens", "area de trabalho": "area de trabalho"}


def _abrir(alvo):
    """"o discord", "o discord e a calculadora", "o youtube". None = não tem certeza, a IA resolve."""
    J = _J()
    alvo = re.sub(r"^(o|a|os|as|um|uma) ", "", alvo).strip()
    if not alvo:
        return None
    pasta = re.fullmatch(r"(?:minha |meus |minhas )?(?:pasta )?(?:de |dos |das |do |da )?(.+)", alvo)
    if pasta and pasta.group(1) in _PASTA and _PASTA[pasta.group(1)] in J._raizes():
        return J.abrir_arquivo(_PASTA[pasta.group(1)])
    if re.fullmatch(r"(suas |as suas |minhas )?configurac(oes|ao) (do orion|do mintaka|suas)|suas configurac(oes|ao)", alvo):
        return J.abrir_configuracoes_do_orion()
    if re.fullmatch(r"configurac(oes|ao) do (windows|pc|computador|sistema)", alvo):
        return J.abrir_configuracao("inicio")
    certeza = APPS.EXATO if J.PODE_IGNORAR else APPS.CERTEZA
    nota, app = APPS.achar(alvo)
    if nota >= certeza:
        return J.abrir_ou_focar(app[1])
    site = re.sub(r"^(site|pagina) (do |da |de |o |a )?| no (navegador|chrome|edge|firefox)$", "", alvo)
    if site in SITES:
        return J.abrir_site(SITES[site])
    partes = [re.sub(r"^(abre )?(o |a |os |as )?", "", p).strip() for p in re.split(r", | e tambem | e ", alvo)]
    if 2 <= len(partes) <= 4 and all(partes):
        achados = [APPS.achar(p) for p in partes]
        if all(n >= certeza or p in SITES for (n, _), p in zip(achados, partes)):
            return " ".join(J.abrir_ou_focar(a[1]) if n >= certeza else J.abrir_site(SITES[p])
                            for (n, a), p in zip(achados, partes))
        return None
    # nome parecido: pergunta "quer que eu abra o X?". Só se a fala é com certeza com ele (senão "abre a porta" viraria pergunta)
    if not J.PODE_IGNORAR and app and nota >= APPS.PARECIDO and len(alvo.split()) <= 4:
        return J.abrir_ou_focar(alvo)
    # jogo ou programa solto numa pasta liberada (não está no Menu Iniciar): pergunta antes de abrir
    if not J.PODE_IGNORAR and len(alvo.split()) <= 3 and not re.match(r"(arquivo|pasta|documento|site)\b", alvo) \
            and J.INDICE.guardados:
        solto = J._programa_solto(alvo)
        if solto:
            return J.abrir_arquivo(str(solto))
    return None


def _janela(acao, alvo):
    J = _J()
    alvo = re.sub(r"^(?:o|a|os|as|janela do|janela da|a janela do|a janela da) ", "", alvo).strip()
    if re.fullmatch(_ATUAL, alvo):
        # mexer na janela que estiver na frente: só quando a fala é com certeza com ele
        return None if J.PODE_IGNORAR and acao == "fechar" else J.controlar_janela(acao, "atual")
    if len(alvo.split()) > 4 or not J._achar_janela(alvo, 0.82 if acao == "fechar" else 0.72):
        return None
    return J.controlar_janela(acao, alvo)


def _volume(t):
    J = _J()
    nome = r"(?:o |do )?(?:volume|som)(?: do (?:pc|computador|windows))?"
    if re.fullmatch(rf"(?:aumenta|sobe|coloca|muda|liga)?\s*{nome} (?:no|pro|ao|para o|pra o) (?:maximo|talo)", t):
        return J.controlar_volume("definir", nivel=100)
    if re.fullmatch(rf"(?:abaixa|diminui|coloca|muda)?\s*{nome} (?:no|pro|ao|para o|pra o) minimo", t):
        return J.controlar_volume("definir", nivel=5)
    if re.fullmatch(rf"(?:coloca|abaixa|diminui|muda)?\s*{nome} (?:na|pela|pra|para a) metade", t):
        return J.controlar_volume("definir", nivel=50)
    m = re.fullmatch(rf"(?:coloca |muda |aumenta |sobe |abaixa |diminui )?{nome} (?:em|para|pra|no|a|ate)? ?({_N})(?: por cento)?", t)
    if m and _numero(m.group(1)) <= 100:
        return J.controlar_volume("definir", nivel=_numero(m.group(1)))
    m = re.fullmatch(rf"(aumenta|sobe|abaixa|diminui) (?:um pouco |bem |mais |bastante |muito )?{nome}"
                     rf"( um pouco| um pouquinho| bastante| muito| mais| em {_N}(?: por cento)?)?", t)
    if m:
        extra = (m.group(2) or "").strip()
        passos = 5
        if extra.startswith("em "):
            passos = max(1, round(_numero(extra.split()[1]) / 2))
        elif re.search(r"\b(bastante|muito|bem)\b", t):
            passos = 12
        return J.controlar_volume("aumentar" if m.group(1) in ("aumenta", "sobe") else "diminuir", passos)
    if re.fullmatch(r"(?:muta|tira o som|desliga o som|fica sem som)(?: o pc| o som| o volume| tudo)?", t):
        return J.controlar_volume("mudo")
    if re.fullmatch(r"(?:desmuta|volta o som|liga o som|tira do mudo)(?: o pc| o som| o volume)?", t):
        return J.controlar_volume("desmutar")
    return None


def _brilho(t):
    J = _J()
    nome = r"(?:o )?brilho(?: (?:do|da|dos|das) (?:monitor|monitores|tela|telas|pc))?"
    m = re.fullmatch(rf"(?:coloca |muda |aumenta |sobe |abaixa |diminui )?{nome} (?:em|para|pra|no|a|ate) ({_N})(?: por cento)?", t)
    if m:
        return J.RECURSOS.brilho(str(_numero(m.group(1))))
    m = re.fullmatch(rf"(?:coloca |muda |aumenta |abaixa |diminui )?{nome} (?:no|pro|ao) (maximo|minimo)", t)
    if m:
        return J.RECURSOS.brilho("100" if m.group(1) == "maximo" else "0")
    if re.fullmatch(rf"(?:aumenta|sobe)(?: um pouco)? {nome}(?: um pouco)?", t):
        return J.RECURSOS.brilho("mais")
    if re.fullmatch(rf"(?:diminui|abaixa)(?: um pouco)? {nome}(?: um pouco)?", t):
        return J.RECURSOS.brilho("menos")
    return None


def _lembrete(t, original):
    J = _J()
    m = re.fullmatch(rf"(?:(?:coloca|cria|marca|liga|inicia|comeca|ativa|programa) )?(?:um |uma |o )?(?:timer|temporizador|contagem|alarme) "
                     rf"(?:de |para |pra |daqui a |com |em )?({_DUR})(?: (?:para|pra|de) (.+))?", t)
    if m:
        texto = _trecho(original, m.group(2)) if m.group(2) else f"o timer de {m.group(1)} acabou"
        return J.RECURSOS.criar_lembrete(texto, em_minutos=duracao(m.group(1)))
    m = re.fullmatch(rf"me (?:avisa|lembra|chama) (?:daqui a|daqui|em|dentro de) ({_DUR})(?: (?:para|pra|de|que|do|da) (.+))?", t)
    if m:
        texto = _trecho(original, m.group(2)) if m.group(2) else f"você pediu para avisar depois de {m.group(1)}"
        return J.RECURSOS.criar_lembrete(texto, em_minutos=duracao(m.group(1)))
    m = re.fullmatch(rf"me (?:avisa|lembra) (?:de |que |para |pra )?(.+?) (?:daqui a|daqui|dentro de|em) ({_DUR})", t)
    if m:
        return J.RECURSOS.criar_lembrete(_trecho(original, m.group(1)), em_minutos=duracao(m.group(2)))
    return None


def _listas(t, original):
    J = _J()
    nome = r"(?:na|a|da) (?:minha )?lista (?:de |do )(compras|mercado|tarefas|afazeres)"
    m = re.fullmatch(rf"(?:coloca|adiciona) (.+?) {nome}", t)
    if m:
        return J.EXTRAS.lista_adicionar(_trecho(original, m.group(1)), m.group(2))
    m = re.fullmatch(rf"tira (?:o |a |os |as )?(.+?) {nome}", t)
    if m:
        return J.EXTRAS.lista_remover(_trecho(original, m.group(1)), m.group(2))
    return None


_TECLAS = [
    (r"(abre|cria) (uma )?(nova aba|aba nova)|nova aba", "nova_aba"),
    (r"fecha (a |essa |esta )aba|fecha aba", "fechar_aba"),
    (r"(reabre|abre de novo) (a )?(ultima )?aba|reabrir (a )?aba", "reabrir_aba"),
    (r"(tira|cria) (um |uma )?(print|printscreen|captura)( (da|de) tela)?|print (da|de) tela", "print_de_tela"),
    (r"(atualiza|recarrega) (a |essa )?pagina", "atualizar_pagina"),
    (r"(coloca (em |na )?)?tela cheia", "tela_cheia"),
    (r"minimiza (tudo|todas as janelas|todas)|(mostra|vai para|vai pra) (a )?area de trabalho", "minimizar_tudo"),
]


def _criar_pasta(t, original):
    J = _J()
    m = re.fullmatch(r"cria (?:uma |a )?(?:nova )?pasta (?:nova )?(?:chamada |com (?:o )?nome (?:de )?|de nome )?(.{2,40}?) "
                     r"(?:na|no|em|nos|nas|dentro de|dentro da|dentro do) (?:minha |meus |pasta )?(.+)", t)
    lugar = _PASTA.get(m.group(2)) if m else None
    if not lugar or lugar not in J._raizes():
        return None
    return J.criar_pasta(f"{lugar}/{_trecho(original, m.group(1))}")


def local(t, original=""):
    """t já passou por arrumar(). Devolve a resposta pronta ou None (aí vai para a IA)."""
    J = _J()
    conta = _conta(original)
    if conta:
        return conta
    if re.fullmatch(r"(que horas?|quantas horas)( sao| e)?( agora)?|(me )?(fala|diz|mostra) (a hora|as horas|que horas sao)", t):
        import datetime
        return datetime.datetime.now().strftime("São %H:%M.")
    if re.search(r"\bnao\b(?! perturb| incomod)", t):              # "não abre isso": quem entende é a IA
        return None
    for padrao, acao in _TECLAS:
        if re.fullmatch(padrao, t):
            return J.atalho(acao)
    if re.fullmatch(r"(suas configuracoes|as suas configuracoes|configuracoes do (orion|mintaka))", t):
        return J.abrir_configuracoes_do_orion()
    resposta = _volume(t) or _brilho(t) or _lembrete(t, original) or _listas(t, original) \
        or _criar_pasta(t, original)
    if resposta:
        return resposta
    if re.fullmatch(r"(coloca|liga|ativa|muda)( o)?( no| em| pro| para o| pra o)? ?(windows no )?(tema|modo) (escuro|claro)", t):
        return J.tema_do_windows("escuro" if t.endswith("escuro") else "claro")
    m = re.fullmatch(r"(desliga|reinicia|suspende) (o |a |meu |o meu )?(pc|computador|maquina|windows)", t)
    if m:
        return J.desligar_pc({"desliga": "desligar", "reinicia": "reiniciar", "suspende": "suspender"}[m.group(1)])
    if config.CIDADE and re.fullmatch(
            r"(me (fala|diz) )?((qual|como) (e |esta |ta |vai (ser|estar|ficar) )?(o |a )?(clima|tempo|previsao( do tempo)?|temperatura)"
            r"|previsao do tempo|(sera que )?vai chover|(ta|esta) chovendo|(ta|esta) (frio|calor))"
            r"( (hoje|amanha|la fora|no momento|atual|agora|de hoje|de amanha|para hoje|pra hoje|para amanha|pra amanha))*", t):
        return J.RECURSOS.clima("")
    if re.fullmatch(r"(me )?(mostra|fala|diz|ve)? ?(qual (e )?)?(a )?(minha )?agenda (de |pra |para )?(hoje|amanha)", t):
        return J.EXTRAS.agenda_ver("amanha" if t.endswith("amanha") else "hoje")
    if re.fullmatch(r"(comeca|inicia|liga) (a |uma )?(gravar|gravacao)( (no|do|com o) obs)?", t):
        return J.EXTRAS.obs("gravar")
    if re.fullmatch(r"para (de gravar|a gravacao)( (no|do) obs)?", t):
        return J.EXTRAS.obs("parar_gravacao")
    m = re.fullmatch(r"(fecha|minimiza|maximiza|restaura) (.+)", t)
    if m:
        return _janela({"fecha": "fechar", "minimiza": "minimizar", "maximiza": "maximizar", "restaura": "restaurar"}[m.group(1)],
                       m.group(2))
    m = re.fullmatch(r"(?:traz|foca|coloca|vai para|vai pra|volta para|volta pra) (.+?)(?: (?:pra|para a|pra a|na) frente)?", t)
    if m and (t.endswith(" frente") or t.startswith("foca ")):
        return _janela("focar", m.group(1))
    m = re.fullmatch(r"(?:abre|inicia|executa) (.+)", t) or re.fullmatch(r"liga (?:o |a )?(.+)", t)
    if m and not (t.startswith("liga ") and APPS.achar(m.group(1))[0] < 0.95):
        return _abrir(m.group(1))
    return None


def pergunta_pronta(resultado):
    """Ferramenta que pede confirmação devolve a pergunta pronta: fala direto, sem outra ida à IA só para repeti-la."""
    m = NAO_FEITO.search(resultado or "")
    return m.group(1) if m else None
