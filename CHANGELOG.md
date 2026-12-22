# Changelog

## v1.2.6 (22/12/2026)
**Áreas de trabalho no Win + Tab.**
- O **Win + Tab** mostra as áreas de trabalho virtuais no topo: crie, troque, feche e arraste janelas de uma para outra. No Windows 11, mover janelas entre áreas ainda é só pelo Win + Tab do Windows.
- Botão direito em uma janela do Win + Tab: mover para outra área, encaixar à esquerda ou à direita, minimizar e fechar.
- Corrigido: clicar na pesquisa do Win + Tab fechava o painel.

## v1.2.5 (22/12/2026)
**Alt + Tab e Win + Tab próprios, e correções na barra.**
- **Alt + Tab** com miniaturas das janelas, nas cores da barra.
- **Win + Tab** mostra todas as janelas: digite para achar uma, ou aperte Enter para pesquisar no menu Iniciar. As áreas de trabalho virtuais continuam no Win + Tab do Windows (dá para voltar a ele em Barra de tarefas > Comportamento).
- Janelas do mesmo app ficam em um botão só, e o clique mostra as miniaturas.
- Corrigido: apps com a imagem de outro app ou sem ícone, e o Discord repetido na barra depois de se atualizar.
- Corrigido: o plugin Música não voltava depois que o Explorer do Windows reiniciava.
- Corrigido: os ícones centralizados iam para o canto esquerdo quando a música e o monitor ocupavam espaço demais.
- Corrigido: o Mintaka Viewer podia travar ao fechar um PDF.
- Corrigido: o Mintaka não abria quando o Windows ainda apontava para um Python já apagado.

## v1.2.4 (15/12/2026)
**Visual novo nas Configurações, na primeira configuração e no instalador.**
- Azul-noite com a constelação de Órion, títulos com fonte própria e textos mais claros de ler. Azul mostra o que está ligado; âmbar marca o botão principal.
- Configurações: cada página de uma categoria tem ícone, as subpáginas têm link de voltar e dá para usar as chaves e os botões pelo teclado.
- Primeira configuração: o Mintaka responde com o seu nome enquanto você digita, e a constelação acende a cada passo.
- Instalador: a constelação acende conforme a instalação avança.
- Corrigido: a lista de fontes da barra saía do cartão, e na janela pequena as últimas páginas do menu ficavam cortadas.

## v1.2.3 (14/12/2026)
- Avisos no estilo do Mintaka maiores, com brilho ao chegar e o som de notificação do Windows.
- Clique direito na barra > **Memória**: limpar na hora e fechar programas abertos sem janela.
- Limpeza automática em **Geral > Memória do PC** (vem desligada).

## v1.2.2 (14/12/2026)
- Procura atualizações sozinho e avisa quando sai uma versão nova.
- A página Sobre mostra a versão do Windows, a do Mintaka e o botão Procurar atualizações.

## v1.2.1 (14/12/2026)
- Busca (Ctrl+F) no Mintaka Viewer.
- O clique direito nos ícones da setinha abre o menu do próprio app.

## v1.2.0 (14/12/2026)
**O Orion agora se chama Mintaka.** É o mesmo app, com nome e ícone novos: suas chaves, memória e configurações continuam.

**✨ Nome e ícone novos**
- **Mintaka** é uma estrela do cinturão de Órion. O nome mudou no app, na barra, no Viewer, nos atalhos e na ajuda.
- Chame com **"Ei, Mintaka"**. **"Hey Orion"** continua funcionando.
- Ícone novo: a constelação, do violeta ao ciano. Os arquivos que abrem no Mintaka Viewer também ganharam ícone próprio.

**🔎 Pesquisa do menu Iniciar**
- Acha apps, configurações e arquivos no mesmo lugar, mesmo com erro de digitação.
- O que você mais usa aparece primeiro.
- Dá para escolher as pastas pesquisadas em **Barra de tarefas > Pesquisa do Iniciar**.

**🔔 Notificações na barra**
- Um sino com contador mostra as notificações do Windows.
- Se quiser, os avisos podem sair no estilo do Mintaka, no tema da barra. Essa opção vem **desligada**.

**🎵 Plugin Música**
- Mostra na barra o que está tocando, com voltar, tocar/pausar e passar. Instale em **Plugins**; precisa da versão 1.2.

## v1.1.0 (14/12/2026)
**🗣️ Assistente**
- **Pedidos comuns na hora:** abrir programas, mudar o volume e outros pedidos do dia a dia são resolvidos sem esperar a IA.
- **Voz mais rápida:** nos nossos testes, começa a falar em cerca de 0,7 segundo (antes, 1,4).
- **Nomes aproximados:** entende o programa mesmo se o nome não sair certinho.
- **Achar arquivo pelo nome:** nos nossos testes, caiu de 8 a 18 segundos para cerca de 0,1.
- **"Ei, Mintaka":** ele também atende por esse nome. É novidade e só foi testado com vozes sintéticas; "Hey Orion" continua igual.

**🖥️ Barra de tarefas**
- **Clique direito nas redes Wi-Fi** abre um menu com as opções da rede.
- **"!" no ícone** quando o PC está conectado, mas sem internet.
- **25 temas e as opções do Dock já vêm com o Orion:** não precisa mais instalar plugins para isso.

**🖼️ Orion Viewer**
- **Agora é um app separado.** Marque a caixinha no instalador do Orion ou baixe o instalador só dele.
- **Tela inicial nova:** arquivos recentes, as pastas que você escolher, filtros e configurações próprias.
- **Botões maiores** de minimizar, maximizar e fechar, alinhados com os outros.
- **Corrigido:** imagem errada ao maximizar, faixa preta na tela cheia, sombra com linhas e um erro escondido ao fechar.

## v1.0.4 (10/12/2026)
**Novidades**
- 🔎 **Busca fixa na barra de título** das Configurações: clicar em qualquer ponto da caixa já funciona, e as páginas ficam logo abaixo dela
- 🔗 **Coluna da direita em todas as telas**, como nas Configurações do Windows: "Configurações relacionadas" (outras telas do Orion e as do Windows, como barra de tarefas, som, microfone e vídeo) e "Ajuda" (páginas no GitHub)
- 🎨 **Temas da barra** ganhou página própria, separada de Plugins, com prévias
- 📖 Ajuda nova em [docs/](docs/README.md): uma página para cada tela e um guia de como fazer plugins

**Melhorias**
- Cartões das Configurações mais estreitos: o botão fica perto do nome da opção
- Janela estreita: a coluna da direita desce para baixo do conteúdo
- O rodapé ficou só com "Restaurar padrões" e "Salvar configurações"

**Correções**
- A barra de cima (estilo Dock) volta mesmo depois de trocar de estilo várias vezes

## v1.0.3 (09/12/2026)
**Correções e melhorias**
- Estilos da barra arrumados (Windows 10, Windows 11, Clássico, KDE, Dock, GNOME e Minimal): cada um limpa o que sobrou do anterior
- GNOME: barra de cima com Atividades e relógio no meio, dock embaixo e menu Iniciar do GNOME corrigido
- Escolher um estilo não desliga mais o "esconder dock"
- Estilos de barra normal não herdam mais a transparência do dock
- O menu Iniciar não reordena mais as janelas a cada quadro (menos travadas)
- Configurações: o estilo do menu Iniciar fica dentro da subpágina Estilo; a opção "Estilo pronto" saiu
- Por voz, o Orion também troca para os estilos GNOME, KDE e Minimal

## v1.0.1 (09/12/2026)
**Novidades**
- 📶 **Conectar no Wi-Fi com senha pelo próprio painel**: na lista de redes, ao escolher uma rede nova, o painel pede a senha (com botão para ver a senha e Ctrl+V para colar) e conecta. Senha errada é avisada e a rede não fica salva; redes abertas conectam direto
- 🌐 **"Conectado, sem internet"** embaixo do nome da rede, igual ao Windows
- 🧩 Os botões de **Wi-Fi e Bluetooth só aparecem se o PC tiver a placa**, e os outros se reorganizam sem buraco
- ⚙️ **Configurações**: ícone do Orion maior no topo; no pé do menu ficam só o nome e a versão

## v1.0.0 (09/12/2026) — primeira versão estável 🎉
**Novidades**
- ⚙️ **Configurações organizadas como as do Windows 11**: categorias com cartões que abrem subpáginas (Barra de tarefas, Aparência e Integrações), o título mostra o caminho e a busca abre direto na subpágina certa
- Tudo o que veio na 0.9.0-alpha, agora estável: visual novo das Configurações, cor do tema em todas as janelas, menu Iniciar em 5 formatos (Windows 11, Windows 10, só pesquisa, GNOME e KDE), pesquisa na web com o buscador escolhido e os estilos GNOME, KDE Plasma e Minimal

**Correções**
- O Orion não fecha mais ao arrastar janelas com a barra de título integrada nem ao clicar com o botão direito nela

## v0.9.0-alpha (09/12/2026)
> Versão de testes (pré-release). O menu Iniciar novo e a reorganização das Configurações no estilo do Windows 11 (categorias e subpáginas) **ainda estão em andamento**.

**Novidades**
- 🎛️ **Configurações com visual novo**: cartões arredondados em duas colunas, cada seção com ícone e subtítulo, menu lateral com ícones e o item aberto destacado, cartão "Orion online" com onda de áudio e rodapé com **Restaurar padrões** e **Salvar**
- 🎨 **A cor segue o tema**: trocar o tema na Aparência muda a cor das Configurações e de todas as janelas do Orion, na hora
- 🙂 **Personalidade** e **Visual** com botões de ícone, e atalhos de **Recursos e integrações** na página Geral
- 🪶 Ícone de pena nas Configurações e orb do Orion redesenhado, mais liso
- 🚀 **Menu Iniciar em 5 formatos**: Windows 11, Windows 10, só a pesquisa (estilo Spotlight), GNOME (tela cheia) e KDE (categorias)
- 🔎 Pesquisa do Iniciar na web com o buscador que você escolher (Google, Bing, DuckDuckGo, Brave, Ecosia ou YouTube), achando configurações do Windows e do Orion, e com apps recentes opcionais
- 🧩 **Estilos prontos novos**: GNOME, KDE Plasma e Minimal
- 📝 **Orion Viewer 0.5** (loja de plugins): edita e salva textos, código, planilhas e PDF

**Correções**
- O Orion fechava ao arrastar a janela das Configurações (e de outras janelas com a barra de título integrada)
- O clique direito na barra de título não derruba mais o Orion

## v0.8.0-beta (09/12/2026)
**Novidades**
- 🎨 **Temas novos na loja**: Hyperglass (barra transparente com desfoque), GitHub Escuro, Spotify Verde, Drácula, Nord, Catppuccin Mocha, Tokyo Night e Solarized, cada um com uma fonte própria (licença livre) usada só pela barra
- 🖌️ **Temas valem em qualquer estilo** e mudam também o Iniciar, as configurações rápidas, o calendário, o monitor e os menus (cor, fonte e vidro)
- 🧰 **Dock Tools** (plugin da loja): dock na esquerda ou na direita, fundo cobrindo a tela toda, cantos quadrados, tamanho dos ícones, esconder sozinho e sem a barra de cima
- ⚙️ Plugins com opções ganham o botão **Configurar**, que abre uma aba própria em Plugins
- 🖥️ **Vários monitores**: barra/dock só no principal ou em todos, barra de cima no principal, em todos ou escondida, e opção de cada monitor mostrar só os seus apps
- 🪟 **Barras de título integradas** nas Configurações, no assistente, nos diálogos, no Orion Viewer e no instalador
- O dock escondido aparece rapidinho quando um app abre, e as Configurações abrem na frente das outras janelas

**Correções**
- Esconder a barra de cima não deixa mais um vão no topo da tela
- Clicar de novo no botão do perfil fecha o menu
- Dock na lateral mostra todos os apps

## v0.7.0-beta (08/12/2026)
**Novidades**
- 🖥️ **Estilo Dock** (o antigo "Mac") com visual novo: sombra suave, efeito vidro, nome do app ao passar o mouse e indicador do app em foco
- 👤 **Menu do perfil** na barra de cima: sua foto do Windows, Configurações do Orion e do Windows, bloquear, sair, suspender, reiniciar e desligar
- 📊 **Monitor do sistema** (plugin): CPU, memória, GPU e disco em qualquer estilo de barra; ao clicar, painel ao vivo com gráficos, rede e temperaturas (com o MSI Afterburner aberto) ou um menu simples
- ⚡ **Configurações rápidas mais completas**: captura de tela, projetar, área de transferência, sua foto e nome e botão de energia
- 🔤 **Fonte da barra**: escolha nas Configurações (padrão JetBrains Mono; sem ela, Segoe UI)
- 🧩 Loja de plugins com botão **Atualizar**

**Correções**
- Submenus do menu de contexto fecham sozinhos quando o mouse sai deles (o menu principal continua aberto)
- Apps de segundo plano (como o Raycast) não aparecem mais na barra
- Ícones da setinha pararam de piscar, e o WhatsApp e o Raycast voltaram para lá
- O instalador fecha a barra do Orion direitinho antes de atualizar
## v0.6.0-beta (08/12/2026)
**Novidades**
- 🍎 **Estilo Mac na barra**: dock embaixo com ampliação dos ícones e barra em cima com o app em foco, relógio e bandeja; opção de ocultar o dock automaticamente (ele fica à vista na área de trabalho limpa)
- 🧩 **Plugins**: nova página em Configurações, com 9 temas prontos para a barra (Mac, Windows 11 e Windows 10)
- 🗣️ O Orion muda por voz o estilo e as opções da barra, os temas e as próprias configurações, e abre as Configurações em qualquer página
- ⚡ **Configurações mais rápidas**: páginas abrem até 15x mais rápido, com animações suaves
- 🔎 Busca nas Configurações e opções com nomes (Pequeno, Médio, Grande) em vez de pixels

## v0.5.0-alpha (08/12/2026)
**Novidades**
- 🧭 **Barra de tarefas do Orion** (opcional, feita em Rust): substitui a do Windows, com o orb do Orion dentro dela, apps fixados, arrastar para reordenar, modo flutuante, efeito vidro e estilos Win 10, Win 11 e Clássico
- 🪟 **Menu Iniciar próprio**: abre na hora, com pesquisa, apps fixados, todos os apps e sugestão de pesquisa na web; tamanho, cantos e opacidade ajustáveis
- 📅 **Calendário no relógio**: clique no relógio para ver o mês com a agenda e os lembretes do Orion
- ⚡ **Configurações rápidas** na barra: Wi-Fi, Bluetooth, microfone, luz noturna, economia de energia e volume
- 🔄 **Reiniciar o Orion**: pelo ícone na bandeja, pela barra, pelas Configurações ou por voz ("Orion, reinicia o Orion")
- 🎨 **Configurações redesenhadas**: novo visual com as cores do tema do Orion, menu organizado em grupos e textos revisados

**Correções**
- A barra se esconde em vídeos, jogos e apresentações em tela cheia (inclusive tela cheia do Chrome e do Edge)
- Janelas maximizadas acompanham a barra quando ela muda de altura, posição ou modo flutuante
- O cursor não pisca mais em "carregando" a cada poucos segundos
- Revisão geral do código, com várias correções pequenas

## v0.4.2-alpha (07/12/2026)
**Pequenas correções**
- Mais rápido quando um modelo bate o limite: agora tenta primeiro os três modelos do Groq (respondem em 1-2 s) e só depois a reserva do Gemini (mais lenta e às vezes lotada)
- Acha a janela mesmo com o nome um pouco diferente ("fecha o eterno" fecha o Eternum, "discórdia" acha o Discord)
- Não diz mais que fez algo quando a ferramenta respondeu que não conseguiu: fala o que deu errado

## v0.4.1-alpha (07/12/2026)
**Pequenas correções**
- Não fica mais preso em "modelos no limite": a resposta reservada é bem menor (o Groq conta a reserva no limite por minuto) e ele espera no máximo uns 20 s antes de trocar de modelo
- A ferramenta de apagar só aparece quando você pede para apagar (num "abre o arquivo" o modelo menor chegou a tentar apagar; a confirmação segurou)
- Entende "abri" / "abra" / "executa" como abrir
- Não fica mais "rodando" um tempão: cada modelo tem até 20 s para responder (antes até 2 min); se demorar, passa para o próximo
- Um "sim"/"não" solto (sem ele ter perguntado nada, ou o som de um jogo) não repete mais a última ação
- O log agora diz qual modelo bateu o limite, se foi por minuto ou por dia e quando libera
- Sem chave do Gemini, o aviso de limite sugere colocar uma (dobra o fôlego grátis)
- Instalador sem a pasta de cache que tinha entrado sem querer

## v0.4.0-alpha (07/12/2026)
**Novidades**
- 📅 **Agenda e listas**: "marca dentista sexta às 14h" (avisa antes), lista de compras e de tarefas, cronômetro
- ☀️ **"Bom dia"**: clima, agenda, lembretes, e-mails e manchetes num resumo
- 💬 **WhatsApp**: manda mensagem para contatos salvos (sempre confirma antes)
- 📧 **E-mail** (só leitura) e **notificações do Windows**: lê e resume; opção de ler as notificações novas em voz alta
- 🎬 **OBS**: gravar, pausar, salvar replay, trocar cena, mutar e live (com confirmação); abre o OBS sozinho
- 🗂️ **Organizar pastas**: por tipo, data, extensão ou do jeito que você pedir; mostra o plano, pergunta e dá para desfazer
- 📄 **Resumir**: vídeos do YouTube, a página aberta no navegador, PDF, Word e PowerPoint
- 🌐 **Modo tradutor ao vivo**: português ⇄ inglês, espanhol, francês, italiano, alemão, japonês, chinês, coreano e russo
- 📷 **Webcam**: "o que eu tô segurando?" (a câmera liga só na hora)
- 🎙️ **Só obedecer a sua voz**: cadastro em 3 frases, reconhecimento offline
- 🔔 **Avisos sozinho**: chuva chegando, disco cheio, memória alta e versão nova (quieto das 23h às 7h)
- ⬆️ **Atualização**: "atualiza o Orion" baixa e abre o instalador da versão nova
- 🎭 **Personalidades** (padrão, Jarvis, sério, engraçado, direto, amigável) e troca de voz/velocidade falando
- 🧠 **Memória das conversas**: "o que a gente conversou ontem?"
- 💵 Cotação de moedas, 📦 rastreio de encomendas e 🧩 instalar programas pelo winget (com confirmação)
- ⚙️ Página **Integrações** nas Configurações; senhas do e-mail e do OBS criptografadas pelo Windows

**Correções**
- O Orion abre mesmo sem a chave do Groq e pede ela na configuração inicial (antes mostrava um aviso e fechava)
- A legenda acompanha a voz em respostas longas (vira página junto com a fala)
- A boas-vindas da configuração inicial só some quando ele termina de falar

**Otimização (gasta bem menos tokens, a cota grátis dura mais)**
- Cada pedido manda só as ferramentas e regras do assunto: um pedido simples caiu de ~1.600 para ~565 tokens (-65%)
- Conversa simples e pesquisas usam primeiro o modelo menor, poupando a cota do modelo grande
- Resposta máxima menor fora de código, histórico mais enxuto e pedidos sem espaços/acentos escapados
- Recursos pesados (OBS, webcam, PDF, YouTube) só carregam no primeiro uso
- As regras extras só vão para a IA quando o pedido é daquele assunto (respostas mais rápidas, gasta menos da cota grátis)

## v0.3.1-alpha (07/12/2026)
**Novidades**
- 🎨 **Configurações com visual novo**: azul-noite, cartões e botões arredondados, cabeçalho com estrelas, versão e status na lateral
- 🧭 **Tela da primeira vez** refeita, com painel da galáxia e lista de passos
- 📦 **Instalador novo**: janela escura com a galáxia no topo, interruptores, barra de progresso e tela "Tudo pronto!"
- 🛰️ **Ele sabe o próprio repositório**: "me manda o link do seu GitHub" fala e copia o link; "abre o seu GitHub" abre

**Correções**
- "O que tem na minha tela": imagem menor (gasta menos do limite grátis), espera e tenta de novo no limite por minuto e avisa direito
- Rodar um arquivo de código das suas pastas que não é um script cadastrado

## v0.3.0-alpha (07/12/2026)
**Novidades**
- 🧭 **Configuração inicial** ("Vamos configurar o seu Orion"): nome, chave do Groq, visual e sons
- 🌌 **Galáxia é o visual padrão**, com novas animações: abre num "big bang", fecha implodindo, pulsa no ritmo das **palavras de verdade** da voz e a legenda **acende conforme ele fala**
- ⚪ **Visual Leve** refeito: orb minimalista com anel de onda, spinner ao pensar e borda que se desenha ao abrir (~0,4 ms por quadro)
- 🔔 **Efeitos sonoros** de abrir, fechar e desligar (gerados pelo próprio Orion), com opção de desligar e volume
- 🌐 **Ele mesmo responde** perguntas; coisas atuais ele pesquisa na internet (busca do Groq) em vez de abrir o navegador
- 🎵 **Música**: toca no YouTube/YouTube Music e segue com parecidas; pausar, próxima, anterior; Spotify abre a busca
- 🤖 **Claude**: "pergunta pro Claude…" / "pede pro Claude Code…" abre o app do Claude com o pedido (entende "Cloud" também)
- 📂 **Arquivos**: mover, copiar, renomear, apagar (Lixeira, com confirmação), desfazer, editar por linhas e células de planilha .xlsx

**Melhorias**
- Fala começa bem mais rápido (fala a 1ª frase enquanto prepara o resto) e voz um pouco mais rápida
- Animações muito mais lisas: compasso fixo, relógio de 1 ms e desenho em lote (de 2 para 39 quadros/s com o PC ocupado)
- O 1º pedido depois de "Hey Orion" nunca é ignorado
- Legenda não estoura mais com o orb grande

**Correções**
- O som/voz não fazem mais o microfone "se ouvir"
- Comandos do Windows com limite de tempo (nada fica travado)

## v0.2.1-alpha (07/12/2026)
**Novidades**
- **Luz noturna** liga e desliga na hora ("liga a luz noturna")
- **Assistente de foco**: só alarmes, só prioridade ou desligado, sem precisar mexer na página
- **Ajustes rápidos**: brilho do monitor, Bluetooth, modo de jogo, velocidade do mouse, mostrar extensões e arquivos ocultos,
  tempo para desligar a tela / suspender e bloquear o PC
- Transparência do Windows liga/desliga

**Correções**
- Respostas curtas como "pode" e "sim" não são mais descartadas quando ele está esperando uma confirmação
- Confirmações (resolução, energia, desligar) resolvidas na hora, sem passar pela IA
- Resolução nova: os 15 segundos para dizer "mantém" só começam depois que ele termina de falar
- Orb e Galáxia se recentralizam sozinhos quando a resolução ou a barra de tarefas mudam
- "Desliga o assistente de foco" não fecha mais o Orion

## v0.2.0-alpha (07/12/2026)
**Novidades**
- **Instalador** (`Instalar-Orion-AI-Assistant-v0.2.0-alpha.exe`): confere o Python, cria atalhos, desinstalador e atualização sem perder `dados/`
- **Visual Galáxia (teste)**: sem bolinha, uma galáxia que gira e pulsa com a sua voz e com a dele (Configurações → Aparência)
- **Orb grande flutuando no centro** quando chamado na Área de Trabalho (configurável)
- **Lembretes e timers**, com aviso na hora (e os atrasados quando o Orion abrir)
- **Rotinas**: "modo estudo" abre o VS Code no monitor principal e a Udemy no Edge no segundo
- **Ler a tela** com IA de visão, **texto copiado** (traduzir/resumir/corrigir), **clima** e **notícias**
- **Ditado**: "escreve o que eu falar" até "pronto"
- **Status do PC** e "o que está deixando o PC lento"
- **Configurações do PC**: tema do Windows, papel de parede, páginas de configuração; resolução e plano de energia com confirmação
- **Desligar / reiniciar / suspender** com confirmação e 30 s para cancelar
- **Tecla de atalho** (Ctrl+Alt+O) para chamar ou esconder o Orion

**Melhorias**
- Mandar janelas para outro monitor ficou mais confiável: confere se a janela chegou e tenta outros jeitos se não chegou
- Comandos de monitor ("manda o Discord pro outro monitor") resolvidos na hora, sem gastar IA
- Reconhece melhor nomes falados de programas ("o VS Code", "vscode", "o Edge")

## v0.1.0-alpha — Alpha Test (06/12/2026)
Primeira versão pública de teste.

- Assistente de voz em português com chamada **"Hey Orion"**
- **Detector local (offline)** da chamada com Vosk: só o que vem depois do "Hey Orion" vai para a internet
- IA grátis com rodízio automático de modelos (Groq + Google Gemini opcional)
- **Orb animado** (constelação de Órion) acima da barra de tarefas, 4 temas, legenda
- **Configurações** estilo Windows 11 (voz, escuta, aparência, pastas liberadas, chaves de API)
- Controle do PC: abrir programas, janelas (focar, minimizar, maximizar, fechar, **trocar de monitor**),
  volume, mídia, atalhos, digitar texto
- Arquivos: busca por nome aproximado, abrir, ler, criar e editar (só em pastas liberadas, com backup)
- **Programação**: cria, roda (.py/.java/.js) e corrige código; abre no VS Code; terminal para programas com input
- Memória do que você conta sobre você
- Lançador **Orion.exe** e instalação automática das dependências na primeira vez
