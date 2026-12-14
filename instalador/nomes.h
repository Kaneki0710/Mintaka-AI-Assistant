// Tudo que aparece para o usuário, num lugar só: o instalador (C), o build (Python) e o Viewer (build.rs) leem daqui.
// Trocar o nome do app = mudar só este arquivo (e ATALHO_INICIO junto com app/orion_config_paginas.py).
// Quem já tem a versão com o nome antigo é atualizado no lugar: ver "Identidade" em instalador.c.
#define NOME L"Mintaka"
#define NOME_CURTO L"Mintaka"
#define NOME_VIEWER L"Mintaka Viewer"
#define NOME_ABRIR_COM L"Mintaka"
#define FRASE L"Ei, Mintaka"
// pasta de quem instala pela primeira vez, em %LOCALAPPDATA%\Programs (quem já tem continua na pasta de antes)
#define PASTA_ORION L"Mintaka"
#define PASTA_VIEWER L"Mintaka Viewer"
// "abrir junto com o Windows": as Configurações do app criam e apagam este mesmo atalho
#define ATALHO_INICIO L"Mintaka"
#define LINK L"https://github.com/Kaneki0710/Mintaka-AI-Assistant"
