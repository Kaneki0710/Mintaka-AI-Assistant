# Como lançar uma versão nova com instalador

1. Mude o número em `app/orion_caminhos.py`:  `VERSAO = "0.1.2-alpha"`
   (e o `version` em `viewer/Cargo.toml` e `barra/Cargo.toml`)
2. (uma vez só) instale o compilador:  `pip install ziglang`
   (num clone do GitHub faltam dois programas: compile o `Orion.exe`, veja `launcher/`, e ponha um `ffmpeg.exe` em `viewer/ffmpeg/`)
3. Nesta pasta, rode:  `python build_instalador.py`
   (ou `python build_instalador.py --saida PASTA`; precisa do Rust, porque compila a barra e o Viewer junto)
4. Saem na pasta principal: **`Instalar-Mintaka-v<versão>.exe`** e **`Mintaka-Viewer-Instalar-v<versão>.exe`** (só o Viewer)
5. No GitHub: *Releases → Draft a new release*, crie a tag `v<versão>`, marque *Pre-release*
   e anexe os instaladores (e, se quiser, também o .zip).
   **Anexe primeiro o principal**: as versões até a 1.0.4 baixam o primeiro `.exe` da lista ao se atualizar.

O instalador:
- instala em `%LOCALAPPDATA%\Programs\Mintaka` (ou na pasta escolhida; quem já tinha o Orion continua na pasta de antes);
- **atualiza sem mexer na pasta `dados/`** (chaves, memória, configurações, modelo de voz);
- verifica o Python e oferece instalar (via winget) se faltar;
- cria atalhos (Menu Iniciar, Área de Trabalho opcional, abrir com o Windows opcional);
- aparece em *Configurações → Aplicativos*, com desinstalador (que pergunta se apaga os dados).

Os nomes dos apps ficam em `nomes.h`. O instalador troca o plugin antigo do Viewer pelo app (guarda configurações e o "Abrir com").
