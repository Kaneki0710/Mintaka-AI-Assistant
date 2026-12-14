# ORION — Operador de Rotinas e Inteligência Online

## Abrir
- Dois cliques no **Orion.exe**. Ele fica escondido ouvindo (sem janela).
- Abrir o Orion.exe de novo com ele já rodando = abre as **Configurações**.
- Na primeira vez ele instala o que precisa (abre uma janela preta, é só esperar) e baixa o
  detector de voz offline (31 MB).

## Usar
- **"Hey Orion, …"** → o orb sobe da barra de tarefas.
- **Modo conversa:** depois da resposta dá para continuar falando sem repetir "Hey Orion".
- **"Dispensado"** (ou "pode minimizar", ou clique no orb) → ele se esconde.
- **"Hey Orion, desliga"** → fecha de vez.
- Ícone do Orion perto do relógio (setinha ^) → Configurações, pausar escuta, sair.

## Pastas
- `Orion.exe` — abre o Orion
- `app/` — o programa (não precisa mexer; `config.py` tem os programas e pastas padrão)
- `dados/` — **suas coisas**: chaves, memória, configurações, log, modelo de voz
- `ferramentas/` — Parar Orion, modo terminal (para testar), reinstalar dependências
- `_versao_antiga/` — arquivos da versão anterior; pode apagar depois que tudo funcionar

## Programar com ele
- "Hey Orion, cria um programa em Python na área de trabalho que pergunta o nome e dá oi"
- "…roda ele" / "…abre ele no VS Code" / "…tem um erro, conserta"
- "Hey Orion, mostra a estrutura do projeto X"
- Ele roda .py, .java e .js, lê a saída e os erros e corrige sozinho (até 2 tentativas).
- Programas que pedem digitação ele abre num terminal para você.

## Achar arquivos
- Pode falar o nome aproximado: "procura o relatorio de vendas" acha o `RelatorioVendas.xlsx`.
- Se estiver numa pasta não liberada, ele avisa onde está e pergunta se você quer liberar.

## Se algo der errado
- `dados/orion_log.txt` tem tudo o que ele ouviu, ignorou e fez.
- Se o Windows mostrar "O Windows protegeu o computador" no Orion.exe: *Mais informações* → *Executar assim mesmo*
  (aparece porque o .exe é novo e não tem assinatura digital paga).
