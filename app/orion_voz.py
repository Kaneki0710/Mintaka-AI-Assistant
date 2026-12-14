"""Voz do Orion (edge-tts) começando mais rápido.

- A conexão com o servidor de voz fica aberta ANTES de ele precisar falar: o som sai em ~0,3 s em vez de 1 a 2 s.
- Frases curtas e fixas ("Pronto.", "Orion online.") ficam guardadas em dados/voz_cache e saem na hora, até sem internet.
Se o jeito rápido falhar (biblioteca mudou, conexão caiu), usa o edge-tts normal.
"""
import asyncio
import hashlib
import json
import re
import threading
import time

import orion_caminhos as CAMINHOS

CACHE = CAMINHOS.DADOS / "voz_cache"
CACHE_MAX = 150           # arquivos
RESERVA_MAX = 25          # segundos: depois disso o servidor costuma ter derrubado ou "esfriado" a conexão

_TRAVA = threading.Lock()
_LACO = [None]
_RESERVA = {"ws": None, "sessao": None, "quando": 0.0, "abrindo": None}


def _laco():
    """Uma thread só para a rede da voz (a conexão aberta precisa continuar no mesmo laço)."""
    with _TRAVA:
        if _LACO[0] is None:
            _LACO[0] = asyncio.new_event_loop()
            threading.Thread(target=_LACO[0].run_forever, daemon=True, name="voz").start()
        return _LACO[0]


# ---------- conexão reservada (só mexer dentro do laço) ----------
async def _conectar():
    import aiohttp
    from edge_tts import communicate as c
    sessao = aiohttp.ClientSession(trust_env=True, timeout=aiohttp.ClientTimeout(total=None, sock_connect=8))
    try:
        ws = await sessao.ws_connect(
            f"{c.WSS_URL}&ConnectionId={c.connect_id()}&Sec-MS-GEC={c.DRM.generate_sec_ms_gec()}"
            f"&Sec-MS-GEC-Version={c.SEC_MS_GEC_VERSION}",
            compress=15, headers=c.DRM.headers_with_muid(c.WSS_HEADERS), ssl=c.SSL_CTX)
    except BaseException:
        await sessao.close()
        raise
    return ws, sessao


async def _fechar(ws, sessao):
    try:
        await ws.close()
    finally:
        await sessao.close()


async def _reservar():
    r = _RESERVA
    if r["abrindo"] is not None:
        await asyncio.wait([r["abrindo"]])
        return
    if r["ws"] is not None and not r["ws"].closed and time.time() - r["quando"] < RESERVA_MAX * 0.6:
        return
    await _soltar()
    r["abrindo"] = asyncio.ensure_future(_conectar())
    try:
        r["ws"], r["sessao"] = await r["abrindo"]
        r["quando"] = time.time()
        asyncio.get_running_loop().call_later(RESERVA_MAX, lambda ws=r["ws"]: asyncio.ensure_future(_vencer(ws)))
    except Exception:
        pass                     # sem internet: a fala tenta de novo do jeito normal
    finally:
        r["abrindo"] = None


async def _soltar():
    ws, sessao = _RESERVA["ws"], _RESERVA["sessao"]
    _RESERVA.update(ws=None, sessao=None)
    if ws is not None:
        await _fechar(ws, sessao)


async def _vencer(ws):
    if _RESERVA["ws"] is ws:
        await _soltar()


async def _pela_reserva(texto, voz, ritmo):
    """Fala pela conexão que já está aberta. None se não tiver uma boa."""
    import aiohttp
    from edge_tts import communicate as c
    if _RESERVA["abrindo"] is not None:
        await asyncio.wait([_RESERVA["abrindo"]], timeout=3)
        await asyncio.sleep(0)
    ws, sessao = _RESERVA["ws"], _RESERVA["sessao"]
    if ws is None or ws.closed or time.time() - _RESERVA["quando"] > RESERVA_MAX:
        return None
    _RESERVA.update(ws=None, sessao=None)
    audio, palavras, terminou = bytearray(), [], False
    try:
        await ws.send_str(
            f"X-Timestamp:{c.date_to_string()}\r\nContent-Type:application/json; charset=utf-8\r\n"
            "Path:speech.config\r\n\r\n"
            '{"context":{"synthesis":{"audio":{"metadataoptions":{"sentenceBoundaryEnabled":"false",'
            '"wordBoundaryEnabled":"true"},"outputFormat":"audio-24khz-48kbitrate-mono-mp3"}}}}\r\n')
        limpo = c.escape(c.remove_incompatible_characters(texto))
        await ws.send_str(c.ssml_headers_plus_data(
            c.connect_id(), c.date_to_string(),
            c.mkssml(c.TTSConfig(voz, ritmo, "+0%", "+0Hz", "WordBoundary"), limpo)))
        while True:
            m = await ws.receive(timeout=6)
            if m.type == aiohttp.WSMsgType.TEXT:
                topo, _, corpo = m.data.partition("\r\n\r\n")
                if "Path:turn.end" in topo:
                    terminou = True
                    break
                if "Path:audio.metadata" in topo:
                    for meta in json.loads(corpo)["Metadata"]:
                        if meta["Type"] == "WordBoundary":
                            d = meta["Data"]
                            palavras.append((d["Offset"] / 1e7, d["Duration"] / 1e7, c.unescape(d["text"]["Text"])))
            elif m.type == aiohttp.WSMsgType.BINARY:
                tam = int.from_bytes(m.data[:2], "big")
                if b"Path:audio" in m.data[:tam + 2]:
                    audio += m.data[tam + 2:]
            else:
                break                                   # fechou no meio
    finally:
        asyncio.ensure_future(_fechar(ws, sessao))
    return (bytes(audio), palavras) if terminou and audio else None


async def _normal(texto, voz, ritmo):
    import edge_tts
    try:
        com = edge_tts.Communicate(texto, voz, rate=ritmo, boundary="WordBoundary")
    except TypeError:                                    # edge-tts antigo
        com = edge_tts.Communicate(texto, voz, rate=ritmo)
    audio, palavras = bytearray(), []
    async for parte in com.stream():
        if parte["type"] == "audio":
            audio += parte["data"]
        elif parte["type"] == "WordBoundary":
            palavras.append((parte["offset"] / 1e7, parte["duration"] / 1e7, parte.get("text", "")))
    return bytes(audio), palavras


async def _gerar(texto, voz, ritmo):
    pronto = None
    if len(texto.encode("utf-8")) < 3000:                # texto enorme: o edge-tts sabe dividir
        try:
            pronto = await _pela_reserva(texto, voz, ritmo)
        except Exception:
            pronto = None
    return pronto or await _normal(texto, voz, ritmo)


# ---------- frases guardadas ----------
def _arquivo_cache(texto, voz, ritmo):
    """Só frases curtas e sem número (hora, valores e respostas longas não se repetem)."""
    if len(texto) > 45 or re.search(r"\d", texto):
        return None
    return CACHE / (hashlib.sha1(f"{voz}|{ritmo}|{texto}".encode("utf-8")).hexdigest()[:20] + ".mp3")


def _ler_cache(arq):
    try:
        marcas = json.loads(arq.with_suffix(".json").read_text(encoding="utf-8"))
        audio = arq.read_bytes()
        return (audio, [tuple(m) for m in marcas]) if audio else None
    except (OSError, ValueError):
        return None


def _gravar_cache(arq, audio, palavras):
    try:
        CACHE.mkdir(parents=True, exist_ok=True)
        arq.write_bytes(audio)
        arq.with_suffix(".json").write_text(json.dumps(palavras, ensure_ascii=False), encoding="utf-8")
        antigos = sorted(CACHE.glob("*.mp3"), key=lambda p: p.stat().st_mtime)
        for p in antigos[:-CACHE_MAX]:
            p.unlink(missing_ok=True)
            p.with_suffix(".json").unlink(missing_ok=True)
    except OSError:
        pass


# ---------- usado pelo jarvis.py ----------
def aquecer():
    """Abre a conexão da voz agora, sem esperar (chamado assim que ele ouve "Orion")."""
    asyncio.run_coroutine_threadsafe(_reservar(), _laco())


def guardar(frases, voz, ritmo):
    """Deixa prontas as frases fixas que ele mais fala (roda em segundo plano; só gera as que faltam)."""
    for texto in frases:
        arq = _arquivo_cache(texto, voz, ritmo)
        if arq and not arq.exists():
            sintetizar(texto, voz, ritmo)
            time.sleep(1)


def sintetizar(texto, voz, ritmo):
    """(mp3, [(início, duração, palavra), ...])"""
    arq = _arquivo_cache(texto, voz, ritmo)
    pronto = _ler_cache(arq) if arq else None
    if pronto:
        return pronto
    audio, palavras = asyncio.run_coroutine_threadsafe(_gerar(texto, voz, ritmo), _laco()).result(timeout=40)
    if arq and audio:
        _gravar_cache(arq, audio, palavras)
    return audio, palavras
