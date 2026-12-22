// Orion.exe — abre o Orion (app\orion_app.pyw) com o Python do PC, sem janela preta.
#include <windows.h>
#include <wchar.h>
#include "../instalador/achar_python.h"


int WINAPI wWinMain(HINSTANCE hi, HINSTANCE hp, PWSTR cmd, int show) {
    wchar_t exe[MAX_PATH], pasta[MAX_PATH], app[MAX_PATH], script[MAX_PATH];
    wchar_t python[MAX_PATH * 2] = L"", linha[MAX_PATH * 4];
    GetModuleFileNameW(NULL, exe, MAX_PATH);
    wcscpy(pasta, exe);
    wchar_t *barra = wcsrchr(pasta, L'\\');
    if (barra) *barra = 0;
    swprintf(app, MAX_PATH, L"%ls\\app", pasta);
    swprintf(script, MAX_PATH, L"%ls\\orion_app.pyw", app);
    if (!py_existe(script)) {
        MessageBoxW(NULL, L"Não achei app\\orion_app.pyw.\nO Orion.exe precisa ficar na pasta do Mintaka (junto da pasta app).",
                    L"Mintaka", MB_ICONERROR);
        return 1;
    }
    int usa_py = 0;
    if (!achar_python(python, &usa_py)) {
        if (MessageBoxW(NULL, L"O Mintaka precisa do Python, e não achei ele neste PC (ou foi apagado pela metade).\n\n"
                        L"Abrir o site para instalar? Depois é só abrir o Mintaka de novo.", L"Mintaka", MB_YESNO | MB_ICONWARNING) == IDYES)
            ShellExecuteW(NULL, L"open", L"https://www.python.org/downloads/", NULL, NULL, SW_SHOWNORMAL);
        return 1;
    }
    if (usa_py) swprintf(linha, MAX_PATH * 4, L"\"%ls\" -3 \"%ls\"", python, script);
    else        swprintf(linha, MAX_PATH * 4, L"\"%ls\" \"%ls\"", python, script);
    STARTUPINFOW si = { sizeof(si) };
    PROCESS_INFORMATION pi;
    if (!CreateProcessW(NULL, linha, NULL, NULL, FALSE, CREATE_NO_WINDOW, NULL, app, &si, &pi)) {
        MessageBoxW(NULL, L"Não consegui iniciar o Python.", L"Mintaka", MB_ICONERROR);
        return 1;
    }
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    return 0;
}
