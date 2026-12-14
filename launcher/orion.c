// Orion.exe — abre o Orion (app\orion_app.pyw) com o Python do PC, sem janela preta.
#include <windows.h>
#include <wchar.h>

static int existe(const wchar_t *p) {
    DWORD a = GetFileAttributesW(p);
    return a != INVALID_FILE_ATTRIBUTES && !(a & FILE_ATTRIBUTE_DIRECTORY);
}

// procura pythonw.exe em "base\\Python3*\\pythonw.exe" e fica com a versão mais nova
static int procurar_em(const wchar_t *base, wchar_t *saida) {
    wchar_t padrao[MAX_PATH * 2];
    WIN32_FIND_DATAW fd;
    int melhor = -1;
    swprintf(padrao, MAX_PATH * 2, L"%ls\\Python3*", base);
    HANDLE h = FindFirstFileW(padrao, &fd);
    if (h == INVALID_HANDLE_VALUE) return 0;
    do {
        if (!(fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) continue;
        int versao = _wtoi(fd.cFileName + 7);   // "Python315" -> 15
        wchar_t teste[MAX_PATH * 2];
        swprintf(teste, MAX_PATH * 2, L"%ls\\%ls\\pythonw.exe", base, fd.cFileName);
        if (existe(teste) && versao > melhor) { melhor = versao; wcscpy(saida, teste); }
    } while (FindNextFileW(h, &fd));
    FindClose(h);
    return melhor >= 0;
}

int WINAPI wWinMain(HINSTANCE hi, HINSTANCE hp, PWSTR cmd, int show) {
    wchar_t exe[MAX_PATH], pasta[MAX_PATH], app[MAX_PATH], script[MAX_PATH];
    wchar_t python[MAX_PATH * 2] = L"", linha[MAX_PATH * 4];
    GetModuleFileNameW(NULL, exe, MAX_PATH);
    wcscpy(pasta, exe);
    wchar_t *barra = wcsrchr(pasta, L'\\');
    if (barra) *barra = 0;
    swprintf(app, MAX_PATH, L"%ls\\app", pasta);
    swprintf(script, MAX_PATH, L"%ls\\orion_app.pyw", app);
    if (!existe(script)) {
        MessageBoxW(NULL, L"Não achei app\\orion_app.pyw.\nO Orion.exe precisa ficar na pasta do Mintaka (junto da pasta app).",
                    L"Mintaka", MB_ICONERROR);
        return 1;
    }
    int usa_py = 0;
    wchar_t achado[MAX_PATH];
    if (SearchPathW(NULL, L"pyw.exe", NULL, MAX_PATH, achado, NULL)) {          // lançador do Python
        wcscpy(python, achado); usa_py = 1;
    } else if (SearchPathW(NULL, L"pythonw.exe", NULL, MAX_PATH, achado, NULL)) {
        wcscpy(python, achado);
    } else {
        wchar_t local[MAX_PATH];
        ExpandEnvironmentStringsW(L"%LOCALAPPDATA%\\Programs\\Python", local, MAX_PATH);
        if (!procurar_em(L"C:", python) && !procurar_em(local, python) &&
            !procurar_em(L"C:\\Program Files", python) && !procurar_em(L"D:", python)) {
            MessageBoxW(NULL, L"Não achei o Python neste PC.\nInstale pelo python.org (marque \"Add python.exe to PATH\").",
                        L"Mintaka", MB_ICONERROR);
            return 1;
        }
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
