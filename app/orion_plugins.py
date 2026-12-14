"""Plugins do Orion: pastas dentro de plugins/, cada uma com um plugin.json.

plugin.json:
  id, nome, descricao, versao, autor
  temas_barra: [ {nome, estilo (mac|win11|win10|classico), cores e opções da barra...} ]   (opcional, só dados)
  configuracoes: [ {chave (opção da barra), nome, descricao, opcoes: [[rótulo, valor], ...]} ]   (opcional; sem
                 "opcoes" é um liga/desliga). Aparecem na aba do plugin. As marcadas com "proprio": true (opções que só
                 o plugin oferece) voltam ao padrão quando ele é desligado/removido; as outras são atalhos e ficam.
  python: "main.py"   (opcional) — módulo com FUNCOES, FERRAMENTAS, GRUPOS e SIMPLES, igual aos recursos do Orion.
                       Roda com o mesmo acesso do Orion: só instale plugins em que você confia.
Quais estão ligados fica em dados/plugins.json (por padrão todos ligados, menos os que têm código Python)."""
import importlib.util
import json
import traceback

import orion_caminhos as CAMINHOS

PASTA = CAMINHOS.RAIZ / "plugins"
ARQ = CAMINHOS.DADOS / "plugins.json"
LOG = CAMINHOS.DADOS / "plugins_erros.log"
TEMAS_ORION = CAMINHOS.RAIZ / "barra" / "temas" / "temas.json"     # temas que vêm com o Orion (fontes ao lado, em fontes/)
# plugins que viraram parte do Orion: quem ainda tem a pasta deles não vê duplicado, e a loja não oferece mais
EMBUTIDOS = {"dock_tools", "temas_barra", "tema_catppuccin", "tema_dracula", "tema_github", "tema_hyperglass", "tema_nord",
             "tema_solarized", "tema_spotify", "tema_tokyo_night"}
# opções da barra que eram do Dock Tools: agora são do Orion e nenhum plugin desligado ou removido volta elas ao padrão
NATIVAS = {"dock_lado", "dock_tela_toda", "dock_sem_topo"}


def listar():
    """Todos os plugins instalados (com a pasta em "_pasta"), em ordem de nome, menos os que já vêm no Orion."""
    achados = []
    if not PASTA.exists():
        return achados
    for arq in sorted(PASTA.glob("*/plugin.json")):
        try:
            p = json.loads(arq.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if not isinstance(p, dict):
            continue
        p.setdefault("id", arq.parent.name)
        p.setdefault("nome", p["id"])
        p["_pasta"] = arq.parent
        if p["id"] in EMBUTIDOS and verificado(p):     # um plugin de terceiro com o mesmo id continua aparecendo
            continue
        achados.append(p)
    return sorted(achados, key=lambda p: str(p["nome"]).lower())


def _estado():
    try:
        d = json.loads(ARQ.read_text(encoding="utf-8"))
        return d if isinstance(d, dict) else {}
    except (OSError, ValueError):
        return {}


def ativo(p):
    # código Python (ou programa de terceiro) só roda se você ligar de propósito
    perigoso = p.get("python") or (p.get("app") and not verificado(p))
    return bool(_estado().get(p["id"], not perigoso))


def apps():
    """Programas dos plugins ligados ("app" no plugin.json): [(plugin, caminho do .exe)]."""
    achados = []
    for p in listar():
        arq = p.get("app")
        if not arq or not ativo(p):
            continue
        exe = (p["_pasta"] / arq).resolve()
        if p["_pasta"].resolve() in exe.parents and exe.suffix.lower() == ".exe" and exe.is_file():
            achados.append((p, exe))
    return achados


def abrir_app(id_plugin, arquivo=None):
    """Abre o programa de um plugin ligado (com um arquivo, se vier). Devolve o erro ou None."""
    import subprocess
    exe = next((e for p, e in apps() if p["id"] == id_plugin), None)
    if exe is None:
        return "Esse plugin não está instalado e ligado."
    args = [str(exe)] + ([str(arquivo)] if arquivo else [])
    try:
        subprocess.Popen(args, cwd=str(exe.parent), creationflags=getattr(subprocess, "DETACHED_PROCESS", 0))
    except OSError:
        return "Não foi possível abrir o programa do plugin."
    return None


def definir(id_plugin, ligado):
    d = _estado()
    d[id_plugin] = bool(ligado)
    CAMINHOS.DADOS.mkdir(exist_ok=True)
    ARQ.write_text(json.dumps(d, ensure_ascii=False, indent=2), encoding="utf-8")
    sincronizar_barra()
    sincronizar_abrir_com()


_ESTADO_ABRIR_COM = CAMINHOS.DADOS / "plugins_abrir_com.txt"   # plugins registrados no "Abrir com" do Windows


def _registrados():
    try:
        return set(_ESTADO_ABRIR_COM.read_text(encoding="utf-8").split())
    except OSError:
        return set()


def _rodar_registro(exe, arg):
    import subprocess
    try:
        subprocess.run([str(exe), arg], cwd=str(exe.parent), timeout=20, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        return True
    except (OSError, subprocess.SubprocessError):
        return False


def sincronizar_abrir_com(remover=None):
    """Plugins com "abrir_com": true aparecem no "Abrir com" do Windows enquanto estão ligados
    (o próprio programa se registra com --registrar e sai com --remover). `remover`: id que vai ser apagado."""
    registrados = _registrados()
    quer = {p["id"]: exe for p, exe in apps() if p.get("abrir_com") and p["id"] != remover}
    for i, exe in quer.items():
        if i not in registrados and _rodar_registro(exe, "--registrar"):
            registrados.add(i)
    for i in list(registrados - set(quer)):
        p = next((p for p in listar() if p["id"] == i), None)
        exe = (p["_pasta"] / p["app"]).resolve() if p and p.get("app") else None
        if exe is None or not exe.is_file() or _rodar_registro(exe, "--remover"):
            registrados.discard(i)
    try:
        CAMINHOS.DADOS.mkdir(exist_ok=True)
        _ESTADO_ABRIR_COM.write_text(" ".join(sorted(registrados)), encoding="utf-8")
    except OSError:
        pass


def configuracoes(p):
    """Opções que o plugin deixa você mudar (só opções que a barra conhece)."""
    import orion_barra as BARRA
    return [c for c in p.get("configuracoes") or [] if isinstance(c, dict) and c.get("chave") in BARRA.PADRAO
            and c["chave"] != "estilo" and c.get("nome")]


def sincronizar_barra():
    """Opções da barra que vêm de plugins ("barra" no plugin.json): valem enquanto o plugin está ligado;
    desligado (ou removido), a opção volta ao padrão. Só grava o barra.json se algo mudou."""
    import orion_barra as BARRA
    desejado = {}
    for p in listar():
        valores = p.get("barra")
        if isinstance(valores, dict):
            for k, v in valores.items():
                if k in BARRA.PADRAO and k != "estilo":
                    desejado.setdefault(k, BARRA.PADRAO[k])
                    if ativo(p):
                        desejado[k] = v
    # opções que você escolhe na aba do plugin: valem enquanto ele está ligado; desligado, voltam ao padrão
    vivas = set()
    for p in listar():
        for c in configuracoes(p):
            if not c.get("proprio") or c["chave"] in NATIVAS:
                continue
            if ativo(p):
                vivas.add(c["chave"])
            else:
                desejado.setdefault(c["chave"], BARRA.PADRAO[c["chave"]])
    # opção de plugin que já não existe (plugin apagado) também volta ao padrão
    for k in _ESTADO_BARRA.read_text(encoding="utf-8").split() if _ESTADO_BARRA.exists() else []:
        if k in BARRA.PADRAO and k not in vivas and k not in NATIVAS:
            desejado.setdefault(k, BARRA.PADRAO[k])
    atual = BARRA.ler()
    mudou = {k: v for k, v in desejado.items() if atual.get(k) != v}
    if mudou:
        BARRA.salvar(**mudou)
    try:
        CAMINHOS.DADOS.mkdir(exist_ok=True)
        chaves = {k for p in listar() for k in (p.get("barra") or {})} | {c["chave"] for p in listar() for c in configuracoes(p)
                                                                        if c.get("proprio") and c["chave"] not in NATIVAS}
        _ESTADO_BARRA.write_text(" ".join(sorted(chaves)), encoding="utf-8")
    except OSError:
        pass


_ESTADO_BARRA = CAMINHOS.DADOS / "plugins_barra.txt"   # opções da barra que algum plugin controla


def temas_barra():
    """Temas da barra: os que vêm com o Orion e os dos plugins ligados, sem repetir nome: [(plugin, tema)]."""
    try:
        nativos = json.loads(TEMAS_ORION.read_text(encoding="utf-8"))["temas"]
    except (OSError, ValueError, KeyError):
        nativos = []
    orion = {"id": "orion", "nome": "Mintaka"}
    achados = [(orion, t) for t in nativos]
    achados += [(p, t) for p in listar() if ativo(p) for t in p.get("temas_barra", []) if isinstance(t, dict)]
    unicos = {}
    for p, t in achados:
        if t.get("nome"):
            unicos.setdefault(str(t["nome"]).lower(), (p, t))
    return list(unicos.values())


def aplicar_tema_barra(tema):
    """Aplica as cores, a fonte e o vidro do tema no estilo que você já usa (qualquer tema serve em qualquer
    estilo). O "estilo" do tema é só o jeito em que ele foi pensado e aparece na miniatura."""
    import orion_barra as BARRA
    valores = {k: v for k, v in tema.items() if k in BARRA.PADRAO and k != "estilo"}
    # o que o tema não define volta ao normal (senão o vidro de um tema anterior ficava ligado)
    valores.setdefault("efeito_vidro", False)
    valores.setdefault("menu_opacidade", 251)
    valores.setdefault("linha_topo", True)
    if "cor_destaque" in valores:
        valores["usar_destaque_windows"] = False      # senão a cor do Windows passa por cima da do tema
    if valores:
        BARRA.salvar(**valores)
    return f"Tema {tema['nome']} aplicado na barra."


# ---------- mini loja ----------
# O catálogo fica no GitHub: loja.json + um .zip por plugin (o repositório é gerado por ferramentas/gerar_loja.py).
LOJA_URL = "https://raw.githubusercontent.com/Kaneki0710/Mintaka-Plugins/main/"
LOJA_API = "https://api.github.com/repos/Kaneki0710/Mintaka-Plugins/commits/main"
CACHE_LOJA = CAMINHOS.DADOS / "loja_cache.json"
_MAX_ZIP = 20 * 1024 * 1024


def _baixar(url, limite):
    import urllib.request
    req = urllib.request.Request(url, headers={"User-Agent": "Orion"})
    with urllib.request.urlopen(req, timeout=15) as r:
        dados = r.read(limite + 1)
    if len(dados) > limite:
        raise ValueError("arquivo grande demais")
    return dados


def _id_valido(i):
    return isinstance(i, str) and i.replace("_", "").replace("-", "").isalnum()


def catalogo():
    """Último catálogo baixado (fica salvo, para a loja abrir na hora mesmo sem internet)."""
    try:
        d = json.loads(CACHE_LOJA.read_text(encoding="utf-8"))
        return [p for p in d.get("plugins", []) if isinstance(p, dict) and _id_valido(p.get("id")) and p["id"] not in EMBUTIDOS]
    except (OSError, ValueError, AttributeError):
        return []


def _base_loja():
    """De onde vêm os .zip: a mesma versão do repositório de onde veio a lista (senão o sha256 pode não bater)."""
    try:
        b = json.loads(CACHE_LOJA.read_text(encoding="utf-8")).get("_base", "")
    except (OSError, ValueError, AttributeError):
        b = ""
    return b if isinstance(b, str) and b.startswith(LOJA_URL.rsplit("/main/", 1)[0] + "/") else LOJA_URL


def atualizar_catalogo():
    """Baixa o loja.json (chame fora da thread da interface). Devolve True se deu certo."""
    try:
        # o endereço ".../main/" fica alguns minutos com uma cópia antiga no cache do GitHub: pergunta qual é a
        # versão (commit) mais nova e baixa exatamente ela (os .zip depois vêm da mesma versão)
        base = LOJA_URL
        try:
            import urllib.request
            req = urllib.request.Request(LOJA_API, headers={"User-Agent": "Orion", "Accept": "application/vnd.github.sha"})
            with urllib.request.urlopen(req, timeout=10) as r:
                sha = r.read(100).decode("ascii").strip()
            if len(sha) == 40 and all(c in "0123456789abcdef" for c in sha):
                base = LOJA_URL.replace("/main/", f"/{sha}/")
        except Exception:
            pass                                   # sem a API (limite de uso): usa o endereço normal
        d = json.loads(_baixar(base + "loja.json", 1024 * 1024).decode("utf-8"))
        if not isinstance(d, dict) or not isinstance(d.get("plugins"), list):
            return False
        d["_base"] = base
        CAMINHOS.DADOS.mkdir(exist_ok=True)
        CACHE_LOJA.write_text(json.dumps(d, ensure_ascii=False), encoding="utf-8")
        return True
    except Exception:
        return False


OFICIAIS = {"temas_barra", "monitor_sistema"}           # vêm junto com o Orion
ARQ_ORIGEM = CAMINHOS.DADOS / "plugins_origem.json"      # {id: "loja" | "terceiro"} de quem foi instalado por aqui


def _origens():
    try:
        d = json.loads(ARQ_ORIGEM.read_text(encoding="utf-8"))
        return d if isinstance(d, dict) else {}
    except (OSError, ValueError):
        return {}


def _marcar_origem(id_plugin, origem):
    d = _origens()
    if origem is None:
        d.pop(id_plugin, None)
    else:
        d[id_plugin] = origem
    CAMINHOS.DADOS.mkdir(exist_ok=True)
    ARQ_ORIGEM.write_text(json.dumps(d, ensure_ascii=False, indent=2), encoding="utf-8")


def verificado(p):
    """Veio da loja do Orion (conferido pelo sha256) ou junto com o Orion. Copiado à mão ou de um .zip qualquer: não."""
    o = _origens().get(p["id"])
    return o == "loja" or (o is None and p["id"] in OFICIAIS)


def loja():
    """Plugins do catálogo, cada um com "instalado", "ligado", "na_loja" e "verificado";
    os instalados que não estão no catálogo vêm junto."""
    instalados = {p["id"]: p for p in listar()}
    cat = {p["id"]: dict(p) for p in catalogo()}
    todos = dict(cat)
    for i, p in instalados.items():
        todos[i] = {**cat.get(i, {}), **p}
    for p in todos.values():
        p["instalado"] = p["id"] in instalados
        p["ligado"] = p["instalado"] and ativo(p)
        p["na_loja"] = p["id"] in cat
        p["verificado"] = verificado(p) if p["instalado"] else p["na_loja"]
        # atualização: só para plugins da loja (um plugin de terceiro com o mesmo id não é trocado por outro)
        p["atualizacao"] = (p["instalado"] and p["na_loja"] and p["verificado"]
                            and _versao(cat[p["id"]].get("versao")) > _versao(instalados[p["id"]].get("versao")))
        p["versao_loja"] = cat.get(p["id"], {}).get("versao")
    return sorted(todos.values(), key=lambda p: str(p.get("nome", p["id"])).lower())


def _extrair(dados, id_plugin):
    """Extrai o zip de um plugin em plugins/<id>/ sem deixar arquivo sair da pasta. Devolve o erro ou None."""
    import io
    import shutil
    import zipfile
    destino = PASTA / id_plugin
    if destino.exists():
        return "Já existe um plugin com esse nome instalado."
    temp = PASTA / f".{id_plugin}.baixando"
    try:
        shutil.rmtree(temp, ignore_errors=True)
        temp.mkdir(parents=True)
        raiz = temp.resolve()
        with zipfile.ZipFile(io.BytesIO(dados)) as z:
            if sum(i.file_size for i in z.infolist()) > 5 * _MAX_ZIP:
                return "Plugin grande demais."
            for nome in z.namelist():
                alvo = (temp / nome).resolve()
                if alvo != raiz and raiz not in alvo.parents:
                    return "Plugin com arquivos inválidos."
            z.extractall(temp)
        if not (temp / "plugin.json").is_file():
            return "Plugin sem plugin.json."
        temp.rename(destino)
        return None
    except (OSError, zipfile.BadZipFile):
        return "Não foi possível instalar."
    finally:
        shutil.rmtree(temp, ignore_errors=True)


def instalar(id_plugin):
    """Baixa o .zip do plugin, confere o sha256 do catálogo e extrai em plugins/<id>/ (chame fora da thread da
    interface). Plugin com Python fica desligado até você ligar. Devolve None se deu certo, ou o motivo do erro."""
    if (PASTA / id_plugin).exists():
        return None
    dados, erro = _baixar_da_loja(id_plugin)
    if erro is None:
        erro = _extrair(dados, id_plugin)
    if erro is None:
        _marcar_origem(id_plugin, "loja")
        sincronizar_barra()
        sincronizar_abrir_com()
    return erro


def _baixar_da_loja(id_plugin):
    """(bytes do .zip, erro): baixa da loja e confere o sha256 do catálogo."""
    import hashlib
    item = next((p for p in catalogo() if p["id"] == id_plugin), None)
    if item is None:
        return None, "Plugin não está na loja."
    try:
        dados = _baixar(_base_loja() + f"plugins/{id_plugin}.zip", _MAX_ZIP)
    except Exception:
        return None, "Sem conexão com a loja."
    if hashlib.sha256(dados).hexdigest() != str(item.get("sha256", "")).lower():
        return None, "O arquivo baixado não confere com a loja."
    return dados, None


def _versao(v):
    return tuple(int(x) if x.isdigit() else 0 for x in str(v or "0").split("."))


def atualizar(id_plugin):
    """Troca o plugin pela versão da loja (chame fora da thread da interface). Ligado/desligado continua igual.
    Se algo der errado no meio, a versão antiga volta. Devolve None ou o motivo do erro."""
    import shutil
    if not _id_valido(id_plugin) or not (PASTA / id_plugin).is_dir():
        return "Plugin não está instalado."
    dados, erro = _baixar_da_loja(id_plugin)
    if erro:
        return erro
    novo, velho, atual = f".{id_plugin}.novo", PASTA / f".{id_plugin}.velho", PASTA / id_plugin
    shutil.rmtree(PASTA / novo, ignore_errors=True)
    erro = _extrair(dados, novo)
    if erro:
        return erro
    shutil.rmtree(velho, ignore_errors=True)
    try:
        atual.rename(velho)
    except OSError:
        shutil.rmtree(PASTA / novo, ignore_errors=True)
        return "O plugin está aberto agora. Feche ele e tente de novo."
    try:
        (PASTA / novo).rename(atual)
    except OSError:
        velho.rename(atual)
        shutil.rmtree(PASTA / novo, ignore_errors=True)
        return "Não foi possível atualizar."
    shutil.rmtree(velho, ignore_errors=True)
    _marcar_origem(id_plugin, "loja")
    sincronizar_barra()
    sincronizar_abrir_com()
    return None


def ler_zip(caminho):
    """Lê um .zip de plugin de fora: (plugin.json, bytes, verificado, erro). Verificado = é igual ao da loja."""
    import hashlib
    import io
    import zipfile
    try:
        dados = open(caminho, "rb").read(_MAX_ZIP + 1)
        if len(dados) > _MAX_ZIP:
            return None, None, False, "Plugin grande demais."
        with zipfile.ZipFile(io.BytesIO(dados)) as z:
            p = json.loads(z.read("plugin.json").decode("utf-8"))
    except (OSError, KeyError, ValueError, zipfile.BadZipFile):
        return None, None, False, "Esse arquivo não é um plugin do Mintaka (falta o plugin.json)."
    if not isinstance(p, dict) or not _id_valido(p.get("id")):
        return None, None, False, "O plugin.json desse arquivo não tem um id válido."
    if p["id"] in EMBUTIDOS:
        return None, None, False, "Esse plugin agora já vem com o Mintaka: não precisa instalar."
    p.setdefault("nome", p["id"])
    sha = hashlib.sha256(dados).hexdigest()
    ok = any(c["id"] == p["id"] and str(c.get("sha256", "")).lower() == sha for c in catalogo())
    return p, dados, ok, None


def instalar_zip(p, dados, verificado_loja):
    """Instala um plugin lido por `ler_zip` (a interface já avisou se ele é de terceiros)."""
    erro = _extrair(dados, p["id"])
    if erro is None:
        _marcar_origem(p["id"], "loja" if verificado_loja else "terceiro")
        sincronizar_barra()
        sincronizar_abrir_com()
    return erro


def desinstalar(id_plugin):
    """Apaga plugins/<id>/ (devolve o erro ou None). As opções da barra que ele ligava voltam ao padrão."""
    import shutil
    if not _id_valido(id_plugin):
        return "Plugin inválido."
    pasta = (PASTA / id_plugin).resolve()
    if pasta.parent != PASTA.resolve() or not pasta.is_dir():
        return "Plugin não está instalado."
    sincronizar_abrir_com(remover=id_plugin)   # tira do "Abrir com" antes de apagar o programa
    try:
        shutil.rmtree(pasta)
    except OSError:
        return "Não foi possível apagar a pasta do plugin (ele está em uso?). Reinicie o Mintaka e tente de novo."
    d = _estado()
    if d.pop(id_plugin, None) is not None:
        ARQ.write_text(json.dumps(d, ensure_ascii=False, indent=2), encoding="utf-8")
    _marcar_origem(id_plugin, None)
    sincronizar_barra()
    return None


def carregar_python(funcoes, ferramentas, grupos, simples):
    """Junta as ferramentas de voz dos plugins Python ligados (um plugin com erro é pulado e anotado no log)."""
    for p in listar():
        arq = p.get("python")
        if not arq or not ativo(p):
            continue
        caminho = (p["_pasta"] / arq).resolve()
        if p["_pasta"].resolve() not in caminho.parents or not caminho.is_file():
            continue
        try:
            spec = importlib.util.spec_from_file_location(f"orion_plugin_{p['id']}", caminho)
            mod = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(mod)
            funcoes.update(getattr(mod, "FUNCOES", {}))
            ferramentas.extend(getattr(mod, "FERRAMENTAS", []))
            grupos.update(getattr(mod, "GRUPOS", {}))
            simples |= set(getattr(mod, "SIMPLES", set()))
        except Exception:
            try:
                with LOG.open("a", encoding="utf-8") as f:
                    f.write(f"--- {p['id']}\n{traceback.format_exc()}\n")
            except OSError:
                pass
