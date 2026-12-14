# Como fazer um plugin

Um plugin é uma pasta dentro de `plugins/` com um arquivo `plugin.json`. Ele aparece na página **Plugins** das Configurações.

```
plugins/
  meu_plugin/
    plugin.json
    main.py        (opcional)
```

## O plugin.json

```json
{
  "id": "meu_plugin",
  "nome": "Meu plugin",
  "descricao": "O que ele faz, em uma frase.",
  "versao": "1.0",
  "autor": "Seu nome",
  "icone": "aparencia"
}
```

## Temas da barra

O Mintaka já vem com temas prontos. Um plugin pode trazer outros: um tema é só dado, sem código, e aparece em **Temas da barra**.

```json
{
  "id": "tema_exemplo",
  "nome": "Tema exemplo",
  "temas_barra": [
    { "nome": "Exemplo escuro", "estilo": "win11", "...": "cores e opções da barra" }
  ]
}
```

`estilo` pode ser `mac`, `win11`, `win10` ou `classico`. As outras chaves são as mesmas opções da barra (veja exemplos em `barra/temas/temas.json`).

## Opções novas nas Configurações

Use `configuracoes` para pôr opções da barra na aba do seu plugin:

```json
"configuracoes": [
  { "chave": "dock_ocultar", "nome": "Esconder sozinho", "descricao": "O dock some e volta." },
  { "chave": "margem", "nome": "Distância da beirada", "opcoes": [["Colado", 0], ["Normal", 8]] }
]
```

- Sem `opcoes` vira um liga/desliga; com `opcoes` vira uma escolha.
- Com `"proprio": true`, a opção volta ao padrão quando o plugin é desligado ou removido.

## Comandos de voz

Com `"python": "main.py"`, o plugin pode ter código com `FUNCOES`, `FERRAMENTAS`, `GRUPOS` e `SIMPLES`, do mesmo jeito que os recursos do Mintaka.

O código roda com o mesmo acesso do Mintaka, então começa desligado: a pessoa liga de propósito. Ações que mexem no PC devem pedir confirmação.

## Testar
1. Copie a pasta para `plugins/`.
2. Abra **Configurações → Plugins** e ligue o plugin.
3. Se der erro, veja `dados/plugins_erros.log`.

[← Todas as ajudas](README.md)
