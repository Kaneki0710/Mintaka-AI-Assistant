"""Conexões HTTPS reaproveitadas: abrir uma conexão nova a cada pedido custava ~0,25 s por fala."""
import http.client
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

PARADA_MAX = 45          # segundos: conexão parada há mais tempo pode já ter sido fechada pelo servidor
_TRAVA = threading.Lock()
_LIVRES = {}             # host -> [(conexão, quando ficou livre)]


def _tem_proxy(host):
    return bool(urllib.request.getproxies().get("https")) and not urllib.request.proxy_bypass(host)


def _pegar(host):
    velhas, boa = [], None
    with _TRAVA:
        lista = _LIVRES.get(host, [])
        while lista and not boa:
            con, quando = lista.pop()
            if time.time() - quando < PARADA_MAX:
                boa = con
            else:
                velhas.append(con)
    for con in velhas:
        con.close()
    return boa


def _guardar(host, con):
    with _TRAVA:
        lista = _LIVRES.setdefault(host, [])
        if len(lista) < 2:
            lista.append((con, time.time()))
            return
    con.close()


def aquecer(url):
    """Deixa uma conexão pronta (chamado quando ele ouve "Orion", enquanto a pessoa ainda fala)."""
    host = urllib.parse.urlsplit(url).netloc
    try:
        if _tem_proxy(host):
            return
        con = _pegar(host)
        if con is None:
            con = http.client.HTTPSConnection(host, timeout=10)
            con.connect()
        _guardar(host, con)
    except Exception:
        pass                     # sem internet agora: o pedido de verdade avisa


def postar(url, corpo, cabecalhos, timeout):
    """POST que devolve os bytes da resposta. Erros saem iguais aos do urllib (HTTPError, TimeoutError, OSError)."""
    partes = urllib.parse.urlsplit(url)
    host = partes.netloc
    if partes.scheme != "https" or _tem_proxy(host):
        with urllib.request.urlopen(urllib.request.Request(url, data=corpo, headers=cabecalhos, method="POST"),
                                    timeout=timeout) as r:
            return r.read()
    caminho = partes.path + (f"?{partes.query}" if partes.query else "")
    con = _pegar(host)
    while True:
        usada = con is not None
        try:
            if con is None:
                con = http.client.HTTPSConnection(host, timeout=timeout)
                con.connect()
            con.sock.settimeout(timeout)
            con.request("POST", caminho, corpo, cabecalhos)
            r = con.getresponse()
            dados = r.read()
        except TimeoutError:
            con.close()
            raise
        except (http.client.HTTPException, OSError) as e:
            con.close()
            if usada:            # o servidor fechou a conexão parada: tenta uma vez com outra nova
                con = None
                continue
            raise e if isinstance(e, OSError) else ConnectionError(repr(e)) from e
        if r.will_close:
            con.close()
        else:
            _guardar(host, con)
        if r.status >= 300:
            import io
            raise urllib.error.HTTPError(url, r.status, r.reason, r.headers, io.BytesIO(dados))
        return dados
