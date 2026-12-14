# Orion.exe (lançador do Mintaka; o arquivo mantém o nome para quem já tem o app)

Programa pequeno em C que acha o Python do PC e abre `app/orion_app.pyw` sem janela preta.
Se o Mintaka já estiver aberto, abrir de novo mostra as Configurações.

Compilar (de qualquer sistema, usando o Zig como compilador para Windows):

```
pip install ziglang
python -m ziglang cc -target x86_64-windows-gnu -O2 -municode -Wl,--subsystem,windows -o Orion.exe orion.c orion.rc
```

O `Orion.exe` precisa ficar na pasta principal, junto da pasta `app/`.
