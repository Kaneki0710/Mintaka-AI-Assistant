// Acha o Python do PC. Usado pelo instalador e pelo Orion.exe (launcher/orion.c).
// O registro pode guardar um Python que já foi apagado, e aí o lançador pyw.exe só mostra um erro:
// por isso o pyw.exe só é usado quando o Python que ele vai abrir existe mesmo.
#ifndef ACHAR_PYTHON_H
#define ACHAR_PYTHON_H
#include <windows.h>
#include <wchar.h>

static int py_existe(const wchar_t *p) {
    DWORD a = GetFileAttributesW(p);
    return a != INVALID_FILE_ATTRIBUTES && !(a & FILE_ATTRIBUTE_DIRECTORY);
}

// procura pythonw.exe em "base\\Python3*\\pythonw.exe" e fica com a versão mais nova
static int py_na_pasta(const wchar_t *base, wchar_t *saida) {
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
        if (py_existe(teste) && versao > melhor) { melhor = versao; wcscpy(saida, teste); }
    } while (FindNextFileW(h, &fd));
    FindClose(h);
    return melhor >= 0;
}

// Python 3 mais novo do registro que existe de verdade. *anotado = o mais novo que está escrito lá, *achado = o que existe (-1 = nenhum)
static void py_no_registro(wchar_t *saida, int *anotado, int *achado) {
    HKEY raizes[2] = { HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE };
    *anotado = *achado = -1;
    for (int r = 0; r < 2; r++) {
        HKEY k;
        if (RegOpenKeyExW(raizes[r], L"Software\\Python\\PythonCore", 0, KEY_READ, &k)) continue;
        for (DWORD i = 0;; i++) {
            wchar_t nome[100], sub[140], pasta[MAX_PATH] = L"", exe[MAX_PATH * 2];
            DWORD n = 100, t = sizeof(pasta);
            if (RegEnumKeyExW(k, i, nome, &n, NULL, NULL, NULL, NULL)) break;
            if (wcsncmp(nome, L"3.", 2)) continue;
            int versao = _wtoi(nome + 2);
            swprintf(sub, 140, L"%ls\\InstallPath", nome);
            if (RegGetValueW(k, sub, NULL, RRF_RT_REG_SZ, NULL, pasta, &t) || !pasta[0]) continue;
            size_t c = wcslen(pasta);
            swprintf(exe, MAX_PATH * 2, L"%ls%lspythonw.exe", pasta, pasta[c - 1] == L'\\' ? L"" : L"\\");
            if (versao > *anotado) *anotado = versao;
            if (versao > *achado && py_existe(exe)) { *achado = versao; wcscpy(saida, exe); }
        }
        RegCloseKey(k);
    }
}

// `saida` precisa de MAX_PATH * 2. *usa_py = é o lançador (precisa do "-3").
static int achar_python(wchar_t *saida, int *usa_py) {
    wchar_t achado[MAX_PATH], local[MAX_PATH], reg[MAX_PATH * 2];
    int anotado, existe;
    *usa_py = 0;
    py_no_registro(reg, &anotado, &existe);
    if (SearchPathW(NULL, L"pyw.exe", NULL, MAX_PATH, achado, NULL) &&
        (anotado >= 0 ? anotado == existe : wcsstr(achado, L"\\WindowsApps\\") != NULL)) {
        wcscpy(saida, achado); *usa_py = 1; return 1;
    }
    if (existe >= 0 && existe != anotado) { wcscpy(saida, reg); return 1; }
    // (o pythonw.exe da pasta WindowsApps é só um atalho: com o Python apagado ele dá o mesmo erro do pyw.exe)
    if (SearchPathW(NULL, L"pythonw.exe", NULL, MAX_PATH, achado, NULL) && (anotado == existe || !wcsstr(achado, L"\\WindowsApps\\"))) { wcscpy(saida, achado); return 1; }
    if (existe >= 0) { wcscpy(saida, reg); return 1; }
    ExpandEnvironmentStringsW(L"%LOCALAPPDATA%\\Programs\\Python", local, MAX_PATH);
    return py_na_pasta(L"C:", saida) || py_na_pasta(local, saida) ||
           py_na_pasta(L"C:\\Program Files", saida) || py_na_pasta(L"D:", saida);
}
#endif
