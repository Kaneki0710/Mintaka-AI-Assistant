<div align="center">

# 🛰️ Mintaka AI Assistant

**Assistente de voz para Windows, em português, no estilo Jarvis.**<br>
Você diz **"Ei, Mintaka"**, uma galáxia aparece acima da barra de tarefas e ele faz o que você pedir no seu PC.

![Versão](https://img.shields.io/badge/versão-1.2.0-8fd3ff?style=flat-square)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?style=flat-square&logo=windows&logoColor=white)
![Python](https://img.shields.io/badge/Python-3-3776ab?style=flat-square&logo=python&logoColor=white)
![IA grátis](https://img.shields.io/badge/IA-grátis%20(Groq)-f55036?style=flat-square)

<img src="docs/orion_demo.gif" width="380" alt="O Mintaka ouvindo, pensando e respondendo com a legenda acendendo junto com a voz">

**[⬇️ Baixar o instalador](../../releases/latest)** · [O que ele faz](#-o-que-ele-faz) · [Como instalar](#-como-instalar) · [Comandos](#%EF%B8%8F-exemplos-de-comandos) · [Privacidade](#-privacidade-e-segurança)

</div>

> [!NOTE]
> **O Orion agora se chama Mintaka.** É o mesmo app, com nome e ícone novos. A versão 1.2.0 também traz pesquisa melhor no menu Iniciar, central de notificações e o plugin Música. Veja o que mudou no [CHANGELOG](CHANGELOG.md).

---

## ✨ O que ele faz

**🗣️ Conversa**
- Chamada por voz ("Ei, Mintaka") com detector **offline**: o que você fala perto do PC nem sai dele
- Responde ele mesmo, falando; coisas atuais ele pesquisa na internet sozinho
- Modo conversa (continue falando sem repetir "Ei, Mintaka"), memória do que você conta e das conversas anteriores
- Personalidades: padrão, Jarvis, sério, engraçado, direto ou amigável
- Só obedece a **sua voz** (opcional, reconhecimento offline)
- Modo **tradutor ao vivo** (português ⇄ inglês, espanhol, francês…)

**📅 Dia a dia**
- "Bom dia": clima, agenda, lembretes, e-mails e manchetes num resumo
- Agenda, listas (compras, tarefas), lembretes, timers e cronômetro
- Clima, notícias, cotação de moedas e rastreio de encomendas
- Avisa sozinho: chuva chegando, disco cheio, memória alta, versão nova

**💬 Comunicação**
- Manda mensagem no **WhatsApp** (sempre confirma antes)
- Lê e resume seus **e-mails** (só leitura) e as **notificações** do Windows

**🖥️ PC e Windows**
- Abre programas, organiza janelas e **manda para outro monitor**
- Luz noturna, tema, brilho, Bluetooth, Assistente de foco, resolução, plano de energia…
- Música (YouTube/Spotify), volume e mídia, rotinas (ex.: "modo estudo")
- Desligar/reiniciar sempre com confirmação e 30 s para cancelar

**📂 Arquivos e código**
- Acha, abre, lê, cria, edita, move, renomeia e apaga (Lixeira + confirmação), com "desfaz"
- **Organiza pastas** do seu jeito ou sozinho (por tipo, data, regras…)
- Lê e resume **PDF, Word, PowerPoint, páginas e vídeos do YouTube**
- Escreve código, roda, lê o erro e corrige; abre no VS Code; instala programas (winget)

**🖼️ Mintaka Viewer** (app opcional)
- Abre fotos, vídeos, músicas, textos, planilhas e PDF. Vem com o Mintaka ou num instalador só dele

**🎬 Criadores**
- Controla o **OBS**: gravar, pausar, salvar replay, trocar cena, mutar, live

**👀 Visão**
- "Que erro é esse na tela?" (print só quando você pede) e "o que eu tô segurando?" pela **webcam**

## 🌌 Dois visuais

<div align="center">
<img src="docs/visuais.png" width="820" alt="Visual Galáxia e visual Leve lado a lado">
</div>

A **Galáxia** gira, pulsa no ritmo das palavras e acende a legenda conforme ele fala.
O **Leve** é um orb minimalista para quem quer gastar o mínimo do PC. Dá para trocar nas Configurações.

## 🚀 Como instalar

1. Baixe o **`Instalar-Mintaka-v….exe`** da [última versão](../../releases/latest) e abra.
2. Clique em **Instalar** (se faltar Python, ele oferece instalar).
3. Na primeira vez, o Mintaka abre a tela **"Vamos configurar o seu Mintaka"**: cole sua chave **grátis** do Groq
   ([console.groq.com/keys](https://console.groq.com/keys)) e escolha o visual e os sons.
4. Pronto. É só dizer **"Ei, Mintaka"**.

<div align="center">
<img src="docs/instalador.png" width="820" alt="Telas do instalador">
</div>

- **Atualizar:** rode o instalador da versão nova (ou diga "atualiza o Mintaka"). Suas chaves, memória e configurações ficam.
- **"O Windows protegeu o computador"?** Clique em **Mais informações → Executar assim mesmo** (o .exe não tem assinatura digital paga).
- **Opcional:** uma chave do [Google Gemini](https://aistudio.google.com/apikey) serve de reserva quando o Groq bate o limite grátis.

## 🗣️ Exemplos de comandos

<details open>
<summary><b>Básico</b></summary>

| Fale | O que acontece |
|---|---|
| "Ei, Mintaka" | som de abrir → fale o pedido |
| "Ei, Mintaka, abre o Discord" | abre (ou traz para frente) |
| "dispensado" / "pode minimizar" | esconde o Mintaka |
| "Ei, Mintaka, desliga" | fecha o Mintaka |
| "bom dia" | resumo do dia |
| "quem ganhou o jogo ontem?" | pesquisa e responde falando |

</details>

<details>
<summary><b>Dia a dia</b></summary>

| Fale | O que acontece |
|---|---|
| "marca dentista sexta às 14h" | agenda + aviso 15 min antes |
| "coloca pão e leite na lista de compras" | lista de compras |
| "me lembra daqui 20 minutos de tirar a pizza" | lembrete/timer |
| "inicia o cronômetro" | cronômetro |
| "quanto tá o dólar?" | cotação |
| "rastreia o código AB123456789BR" | situação da encomenda |
| "vai chover hoje?" / "notícias de tecnologia" | clima / manchetes |

</details>

<details>
<summary><b>Comunicação</b></summary>

| Fale | O que acontece |
|---|---|
| "manda pro João que vou atrasar" | confirma e manda no WhatsApp |
| "tenho e-mail importante?" | lê e resume a caixa de entrada |
| "lê minhas notificações" | notificações recentes do Windows |
| "modo tradutor em inglês" | traduz a conversa ao vivo |

</details>

<details>
<summary><b>PC, arquivos e código</b></summary>

| Fale | O que acontece |
|---|---|
| "manda o Chrome pro monitor principal" | troca a janela de monitor |
| "liga a luz noturna" / "coloca o brilho em 40" | ajusta na hora |
| "organiza minha pasta de Downloads" | mostra o plano, pergunta e organiza ("desfaz" volta) |
| "separa os prints numa pasta Prints" | organiza com a sua regra |
| "resume esse vídeo" / "resume esse PDF" | lê e resume |
| "cria um programa em Python que… e roda" | escreve, executa e corrige |
| "instala o Discord" | instala pelo winget (com confirmação) |
| "que erro é esse na tela?" | olha a tela e explica |
| "toca Matuê" / "pausa" / "próxima" | música |
| "modo estudo" | VS Code num monitor, Udemy no outro |

</details>

<details>
<summary><b>OBS e webcam</b></summary>

| Fale | O que acontece |
|---|---|
| "começa a gravar" / "para de gravar" | gravação no OBS |
| "salva o replay" / "clipa isso" | salva o replay |
| "muda pra cena Jogo" | troca de cena |
| "o que eu tô segurando?" | foto pela webcam e responde |

</details>

## 🔌 Integrações (opcional)

Em **Configurações → Integrações**:

- **E-mail:** endereço + *senha de app* (no Gmail: [myaccount.google.com/apppasswords](https://myaccount.google.com/apppasswords)). Só leitura.
- **OBS:** no OBS, *Ferramentas → Configurações do servidor WebSocket → Ativar*, e cole a senha.
- **Sua voz:** leia 3 frases e ligue "Só obedecer a minha voz".
- **WhatsApp:** diga "salva o número do João: 11 91234-5678".

## 📖 Ajuda

Cada tela das Configurações tem, na coluna da direita, links para as configurações relacionadas (do Mintaka e do Windows) e para a ajuda dela. Toda a ajuda está em [docs/](docs/README.md), incluindo [como fazer um plugin](docs/plugins.md).

## 🔒 Privacidade e segurança

- Suas chaves, memória e configurações ficam só na pasta `dados/`, no seu PC. As senhas do e-mail e do OBS ficam **criptografadas pelo Windows**.
- O "Ei, Mintaka" e o reconhecimento da sua voz são **offline**. Só a fala depois do "Ei, Mintaka" vai para o Groq.
- Tela e webcam: só quando você pede; a imagem vai para o modelo de visão do Groq e a câmera desliga logo depois.
- Confirmação antes de: mandar mensagem, organizar ou apagar arquivos, instalar programas, live, desligar o PC, resolução e plano de energia.
- Arquivos: só nas pastas que **você** liberar; apagar vai para a **Lixeira**. Ele não mexe em firewall, antivírus, contas, drivers nem registro.
- No plano grátis do **Gemini**, o Google pode usar as conversas para melhorar os modelos: evite dados sensíveis quando ele estiver em uso.

## 📁 Pastas

```
Orion.exe       abre o Mintaka (com ele aberto, abre as Configurações)
app/            o programa (Python)
dados/          SUAS coisas: chaves, memória, configurações e log (nunca vai para o Git)
ferramentas/    parar o Mintaka, modo terminal, reinstalar dependências
barra/          código-fonte da barra de tarefas e do menu Iniciar (Rust)
launcher/       código-fonte do Orion.exe
instalador/     código-fonte dos instaladores
docs/           ajuda de cada tela e guia de plugins
```

## 🧰 Feito com

Python · Rust · tkinter · [Vosk](https://alphacephei.com/vosk/) · [Groq](https://groq.com) · Google Gemini · edge-tts · Open-Meteo · pystray

---

<div align="center"><sub>© 2026 · Todos os direitos reservados</sub></div>
