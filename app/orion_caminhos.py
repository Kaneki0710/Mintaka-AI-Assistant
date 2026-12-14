"""
Onde fica cada coisa do Orion:

    Jarvis/
      Orion.exe            <- abre o Orion
      LEIA-ME.md
      app/                 <- código (não precisa mexer)
      dados/               <- suas coisas: chaves, memória, configurações, log
      ferramentas/         <- .bat extras (parar, modo terminal, reinstalar)
      _versao_antiga/      <- arquivos da versão anterior (pode apagar depois)

Na primeira vez que a versão nova roda, ela move sozinha os seus dados da
pasta principal para dados/ e guarda os arquivos velhos em _versao_antiga/.
"""
import shutil
from pathlib import Path

NOME = "Mintaka"   # nome do app que a pessoa vê (o Viewer e o instalador usam instalador/nomes.h)
VERSAO = "1.2.1"   # muda a cada lançamento (o instalador usa o mesmo número)
REPOSITORIO = "https://github.com/Kaneki0710/Mintaka-AI-Assistant"   # código aberto do Mintaka

APP = Path(__file__).resolve().parent
RAIZ = APP.parent
DADOS = RAIZ / "dados"
ANTIGA = RAIZ / "_versao_antiga"
EXE = RAIZ / "Orion.exe"

# seus dados (vão para dados/)
ARQUIVOS_DADOS = ["chave.txt", "chave_gemini.txt", "memoria.json", "historico.json", "configuracoes.json",
                  "pastas_extras.json", "orion_log.txt", "orion_log_antigo.txt"]
# arquivos da versão antiga que ficavam soltos na pasta principal
ARQUIVOS_VELHOS = ["jarvis.py", "config.py", "orion_app.pyw", "orion_config_ui.py", "orion_tema.py",
                   "requirements.txt", "iniciar.bat", "instalar.bat", "achar_python.bat", "Orion.bat",
                   "Parar Orion.bat", "Abrir com o Windows.bat", "Nao abrir com o Windows.bat", "orion.pid",
                   "__pycache__"]


def migrar():
    """Organiza a pasta (só faz alguma coisa na primeira vez). Devolve True se moveu algo."""
    DADOS.mkdir(exist_ok=True)
    moveu = False
    for nome in ARQUIVOS_DADOS:
        velho, novo = RAIZ / nome, DADOS / nome
        if velho.exists() and not novo.exists():
            try:
                shutil.move(str(velho), str(novo))
                moveu = True
            except Exception:
                pass
    for nome in ARQUIVOS_VELHOS:
        velho = RAIZ / nome
        if velho.exists():
            try:
                ANTIGA.mkdir(exist_ok=True)
                destino = ANTIGA / nome
                if destino.exists():
                    if destino.is_dir():
                        shutil.rmtree(destino, ignore_errors=True)
                    else:
                        destino.unlink()
                shutil.move(str(velho), str(destino))
                moveu = True
            except Exception:
                pass
    # chaves que ainda não existem viram arquivos de exemplo
    for nome in ("chave.txt", "chave_gemini.txt"):
        p = DADOS / nome
        if not p.exists():
            p.write_text("cole_sua_chave_aqui\n", encoding="utf-8")
    return moveu


MIGROU = migrar()
