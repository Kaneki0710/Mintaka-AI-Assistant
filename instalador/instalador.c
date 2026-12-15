// Instalador do Orion e do Orion Viewer. O mesmo arquivo é compilado duas vezes (build_instalador.py):
//   SO_VIEWER=0: instalador principal, com a caixinha "instalar também o Viewer"
//   SO_VIEWER=1: instalador só do Viewer
// - Instala/atualiza (nunca mexe na pasta dados/ do usuário)
// - Verifica o Python e oferece instalar
// - Atalhos (Menu Iniciar, Área de Trabalho, abrir com o Windows)
// - Registra em Configurações > Aplicativos, com desinstalador
// Os arquivos do Orion vão grudados no final deste .exe (ver build_instalador.py).
#include <initguid.h>
#include <windows.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <shellapi.h>
#include <commctrl.h>
#include <knownfolders.h>
#include <wchar.h>
#include <stdio.h>
#include <shlwapi.h>
#include <gdiplus.h>

#include "nomes.h"                       // nomes que aparecem para o usuário

#ifndef VERSAO
#define VERSAO L"0.0.0"
#endif
#ifndef VERSAO_VIEWER
#define VERSAO_VIEWER L"0.0.0"
#endif
#ifndef SO_VIEWER
#define SO_VIEWER 0
#endif
#if SO_VIEWER
#define PRODUTO NOME_VIEWER
#define PRODUTO_CURTO NOME_VIEWER
#define VERSAO_PRODUTO VERSAO_VIEWER
#else
#define PRODUTO NOME
#define PRODUTO_CURTO NOME_CURTO
#define VERSAO_PRODUTO VERSAO
#endif

// Identidade: NUNCA muda com o nome. É por aqui que uma versão nova acha a antiga, atualiza no lugar e guarda tudo.
#define CHAVE_REG L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\OrionAIAssistant"
#define CHAVE_VIEWER L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\OrionViewer"
#define DADOS_VIEWER L"Orion Viewer"     // configurações do Viewer, em %LOCALAPPDATA% (igual a viewer/src/dados.rs)
#define EXE_VIEWER L"orion_viewer.exe"
#define EDITOR L"Kaneki0710"
// Nomes já usados nas pastas e nos atalhos, para achar e trocar pelos de nomes.h.
#define ANTIGO_ORION L"Orion AI Assistant"
#define ANTIGO_VIEWER L"Orion Viewer"
#define ANTIGO_INICIO L"Orion"

static HWND hJan;
// estado da tela (tudo é desenhado à mão, sem controles do Windows)
static wchar_t g_pasta[MAX_PATH * 2], g_status[300], g_python[MAX_PATH * 3], g_exe[MAX_PATH * 2], g_dirpasta[MAX_PATH * 2];
static int g_desk = 1, g_inicio = 0, g_abrir = 1, g_progresso = -1, g_ocupado = 0, g_fim = 0, g_python_ok = 0;
static int g_viewer = SO_VIEWER;
static void repintar(void);
static int dpi = 96;
static wchar_t pythonAchado[MAX_PATH * 2];
static int atualizacao = 0;

// Testes: com a variável ORION_TESTE=<pasta>, atalhos e registro vão para lugares separados (a pasta e
// HKCU\\Software\\OrionTeste) e nada do Orion de verdade é fechado ou trocado.
static wchar_t g_teste[MAX_PATH] = L"";

static int separar_teste(void) {
    HKEY k;
    if (!GetEnvironmentVariableW(L"ORION_TESTE", g_teste, MAX_PATH)) return 1;
    if (RegCreateKeyW(HKEY_CURRENT_USER, L"Software\\OrionTeste", &k) != ERROR_SUCCESS) return 0;
    return RegOverridePredefKey(HKEY_CURRENT_USER, k) == ERROR_SUCCESS;
}

static int S(int v) { return MulDiv(v, dpi, 96); }

static int existe_arquivo(const wchar_t *p) {
    DWORD a = GetFileAttributesW(p);
    return a != INVALID_FILE_ATTRIBUTES && !(a & FILE_ATTRIBUTE_DIRECTORY);
}

// ---------------- Python ----------------
static int procurar_em(const wchar_t *base, wchar_t *saida) {
    wchar_t padrao[MAX_PATH * 2];
    WIN32_FIND_DATAW fd;
    int melhor = -1;
    swprintf(padrao, MAX_PATH * 2, L"%ls\\Python3*", base);
    HANDLE h = FindFirstFileW(padrao, &fd);
    if (h == INVALID_HANDLE_VALUE) return 0;
    do {
        if (!(fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) continue;
        int versao = _wtoi(fd.cFileName + 7);
        wchar_t teste[MAX_PATH * 2];
        swprintf(teste, MAX_PATH * 2, L"%ls\\%ls\\pythonw.exe", base, fd.cFileName);
        if (existe_arquivo(teste) && versao > melhor) { melhor = versao; wcscpy(saida, teste); }
    } while (FindNextFileW(h, &fd));
    FindClose(h);
    return melhor >= 0;
}

static int achar_python(wchar_t *saida) {
    wchar_t achado[MAX_PATH], local[MAX_PATH];
    if (SearchPathW(NULL, L"pyw.exe", NULL, MAX_PATH, achado, NULL)) { wcscpy(saida, achado); return 1; }
    if (SearchPathW(NULL, L"pythonw.exe", NULL, MAX_PATH, achado, NULL)) { wcscpy(saida, achado); return 1; }
    ExpandEnvironmentStringsW(L"%LOCALAPPDATA%\\Programs\\Python", local, MAX_PATH);
    return procurar_em(L"C:", saida) || procurar_em(local, saida) ||
           procurar_em(L"C:\\Program Files", saida) || procurar_em(L"D:", saida);
}

static void atualizar_status_python(void) {
    wchar_t txt[MAX_PATH * 3];
    if (achar_python(pythonAchado)) { swprintf(txt, MAX_PATH * 3, L"Python encontrado: %ls", pythonAchado); g_python_ok = 1; }
    else { pythonAchado[0] = 0; g_python_ok = 0; wcscpy(txt, L"Python n\u00e3o encontrado \u2014 vou oferecer instalar ao clicar em Instalar."); }
    wcscpy(g_python, txt);
    if (hJan) repintar();
}

static int rodar_e_esperar(wchar_t *linha, DWORD flags) {
    STARTUPINFOW si = { sizeof(si) };
    PROCESS_INFORMATION pi;
    if (!CreateProcessW(NULL, linha, NULL, NULL, FALSE, flags, NULL, NULL, &si, &pi)) return -1;
    // continua processando a janela enquanto espera (não "trava")
    while (MsgWaitForMultipleObjects(1, &pi.hProcess, FALSE, INFINITE, QS_ALLINPUT) == WAIT_OBJECT_0 + 1) {
        MSG m;
        while (PeekMessageW(&m, NULL, 0, 0, PM_REMOVE)) { TranslateMessage(&m); DispatchMessageW(&m); }
    }
    DWORD codigo = 1;
    GetExitCodeProcess(pi.hProcess, &codigo);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    return (int)codigo;
}

static int garantir_python(void) {
    if (SO_VIEWER || g_teste[0]) return 1;                   // o Viewer não usa Python
    if (pythonAchado[0] || achar_python(pythonAchado)) return 1;
    int r = MessageBoxW(hJan,
        L"O " NOME_CURTO L" precisa do Python (gratuito) e n\u00e3o achei ele neste PC.\n\n"
        L"Sim \u2014 instalar o Python agora, automaticamente\n"
        L"N\u00e3o \u2014 abrir o site python.org para eu instalar e continuar mesmo assim\n"
        L"Cancelar \u2014 parar a instala\u00e7\u00e3o",
        L"Instalar " NOME, MB_YESNOCANCEL | MB_ICONQUESTION);
    if (r == IDCANCEL) return 0;
    if (r == IDNO) {
        ShellExecuteW(hJan, L"open", L"https://www.python.org/downloads/", NULL, NULL, SW_SHOWNORMAL);
        return 1;
    }
    wcscpy(g_status, L"Instalando o Python (abre uma janela, pode demorar alguns minutos)...");
    g_progresso = 5; repintar();
    wchar_t cmd[] = L"winget install -e --id Python.Python.3.12 --scope user --accept-package-agreements --accept-source-agreements";
    int codigo = rodar_e_esperar(cmd, CREATE_NEW_CONSOLE);
    if (codigo == -1) {
        MessageBoxW(hJan, L"N\u00e3o consegui instalar automaticamente (o winget n\u00e3o est\u00e1 dispon\u00edvel).\n"
                          L"Vou abrir o site do Python: instale e depois abra o " NOME_CURTO L".", L"Instalar " NOME, MB_ICONWARNING);
        ShellExecuteW(hJan, L"open", L"https://www.python.org/downloads/", NULL, NULL, SW_SHOWNORMAL);
    }
    atualizar_status_python();
    return 1;
}

// ---------------- pacote grudado no .exe ----------------
static BYTE *pacote = NULL;
static DWORD tamPacote = 0;

static int ler_pacote(void) {
    wchar_t eu[MAX_PATH];
    GetModuleFileNameW(NULL, eu, MAX_PATH);
    HANDLE h = CreateFileW(eu, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (h == INVALID_HANDLE_VALUE) return 0;
    LARGE_INTEGER t, pos;
    BYTE rodape[12];
    DWORD lidos = 0;
    GetFileSizeEx(h, &t);
    if (t.QuadPart < 12) { CloseHandle(h); return 0; }
    pos.QuadPart = t.QuadPart - 12;
    SetFilePointerEx(h, pos, NULL, FILE_BEGIN);
    ReadFile(h, rodape, 12, &lidos, NULL);
    if (lidos != 12 || memcmp(rodape + 4, "ORIONPK1", 8) != 0) { CloseHandle(h); return 0; }
    tamPacote = *(DWORD *)rodape;
    if ((LONGLONG)tamPacote > t.QuadPart - 12) { CloseHandle(h); return 0; }
    pos.QuadPart = t.QuadPart - 12 - tamPacote;
    SetFilePointerEx(h, pos, NULL, FILE_BEGIN);
    pacote = (BYTE *)HeapAlloc(GetProcessHeap(), 0, tamPacote);
    ReadFile(h, pacote, tamPacote, &lidos, NULL);
    CloseHandle(h);
    return lidos == tamPacote;
}

static int escrever_arquivo(const wchar_t *alvo, const BYTE *dados, DWORD tam) {
    wchar_t pai[MAX_PATH * 2];
    wcscpy(pai, alvo);
    wchar_t *b = wcsrchr(pai, L'\\');
    if (b) { *b = 0; SHCreateDirectoryExW(NULL, pai, NULL); }
    for (int tentativa = 0; tentativa < 6; tentativa++) {
        HANDLE h = CreateFileW(alvo, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
        if (h != INVALID_HANDLE_VALUE) {
            DWORD escritos = 0;
            BOOL ok = WriteFile(h, dados, tam, &escritos, NULL);
            CloseHandle(h);
            return ok && escritos == tam;
        }
        Sleep(500);   // arquivo em uso (ex: o Orion fechando): espera um pouco
    }
    return 0;
}

// formato: u32 quantidade; para cada arquivo: u16 tamanho_nome, nome UTF-16, u32 tamanho, bytes
// Os arquivos do Viewer vêm com "@viewer\\" na frente do nome e vão para a pasta dele (viewer = 1).
#define PREFIXO L"@viewer\\"
static DWORD bytesExtraidos = 0;
static int extrair(const wchar_t *destino, int viewer, wchar_t *erro) {
    bytesExtraidos = 0;
    BYTE *c = pacote, *fim = pacote + tamPacote;
    DWORD n = *(DWORD *)c; c += 4;
    for (DWORD i = 0; i < n; i++) {
        if (c + 2 > fim) return 0;
        WORD len = *(WORD *)c; c += 2;
        wchar_t rel[MAX_PATH] = L"";
        if (len >= MAX_PATH || c + len * 2 + 4 > fim) return 0;
        memcpy(rel, c, len * 2); rel[len] = 0; c += len * 2;
        DWORD tam = *(DWORD *)c; c += 4;
        if (c + tam > fim) return 0;
        size_t np = wcslen(PREFIXO);
        int do_viewer = wcsncmp(rel, PREFIXO, np) == 0;
        if (do_viewer != viewer) { c += tam; continue; }
        wchar_t alvo[MAX_PATH * 2];
        swprintf(alvo, MAX_PATH * 2, L"%ls\\%ls", destino, rel + (do_viewer ? np : 0));
        bytesExtraidos += tam;
        if (!escrever_arquivo(alvo, c, tam)) { swprintf(erro, MAX_PATH * 3, L"N\u00e3o consegui gravar:\n%ls", alvo); return 0; }
        c += tam;
    }
    return 1;
}

// Desinstalador = este .exe sem o pacote grudado (só o programa, uns 300 KB).
static void criar_desinstalador(const wchar_t *pasta) {
    wchar_t eu[MAX_PATH], t[MAX_PATH * 2];
    GetModuleFileNameW(NULL, eu, MAX_PATH);
    swprintf(t, MAX_PATH * 2, L"%ls\\Desinstalar.exe", pasta);
    if (_wcsicmp(eu, t) == 0) return;
    HANDLE h = CreateFileW(eu, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (h == INVALID_HANDLE_VALUE) return;
    DWORD tam = GetFileSize(h, NULL) - 12 - tamPacote, lidos = 0;
    BYTE *b = (BYTE *)HeapAlloc(GetProcessHeap(), 0, tam);
    if (b && ReadFile(h, b, tam, &lidos, NULL) && lidos == tam) escrever_arquivo(t, b, tam);
    if (b) HeapFree(GetProcessHeap(), 0, b);
    CloseHandle(h);
}

// ---------------- Orion rodando ----------------
// A barra de tarefas do Orion fecha "por bem": assim ela devolve a barra do Windows antes de ser trocada.
static void fechar_barra(void) {
    HWND b = FindWindowW(L"OrionBarra", NULL);
    if (!b) return;
    PostMessageW(b, WM_APP + 2, 0, 0);
    for (int i = 0; i < 30 && IsWindow(b); i++) Sleep(100);
}

static void fechar_orion(const wchar_t *pasta) {
    if (g_teste[0]) return;
    fechar_barra();
    wchar_t arq[MAX_PATH * 2];
    char txt[32] = "";
    swprintf(arq, MAX_PATH * 2, L"%ls\\dados\\orion.pid", pasta);
    HANDLE h = CreateFileW(arq, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
    if (h == INVALID_HANDLE_VALUE) return;
    DWORD lidos = 0;
    ReadFile(h, txt, sizeof(txt) - 1, &lidos, NULL);
    CloseHandle(h);
    DWORD pid = (DWORD)atoi(txt);
    if (!pid) return;
    HANDLE p = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, FALSE, pid);
    if (!p) return;
    // só fecha se for mesmo o Python do Orion (o número do processo pode ter sido reaproveitado)
    wchar_t img[MAX_PATH];
    DWORD tam = MAX_PATH;
    if (QueryFullProcessImageNameW(p, 0, img, &tam)) {
        CharLowerW(img);
        if (wcsstr(img, L"python")) { TerminateProcess(p, 0); WaitForSingleObject(p, 3000); }
    }
    CloseHandle(p);
}

// ---------------- atalhos ----------------
static int criar_atalho(const wchar_t *lnk, const wchar_t *alvo, const wchar_t *pasta, const wchar_t *descricao) {
    IShellLinkW *sl = NULL;
    IPersistFile *pf = NULL;
    int ok = 0;
    if (FAILED(CoCreateInstance(&CLSID_ShellLink, NULL, CLSCTX_INPROC_SERVER, &IID_IShellLinkW, (void **)&sl))) return 0;
    sl->lpVtbl->SetPath(sl, alvo);
    sl->lpVtbl->SetWorkingDirectory(sl, pasta);
    sl->lpVtbl->SetDescription(sl, descricao);
    sl->lpVtbl->SetIconLocation(sl, alvo, 0);
    if (SUCCEEDED(sl->lpVtbl->QueryInterface(sl, &IID_IPersistFile, (void **)&pf))) {
        ok = SUCCEEDED(pf->lpVtbl->Save(pf, lnk, TRUE));
        pf->lpVtbl->Release(pf);
    }
    sl->lpVtbl->Release(sl);
    return ok;
}

static void caminho_conhecido(REFKNOWNFOLDERID id, const wchar_t *nome, wchar_t *saida) {
    PWSTR p = NULL;
    saida[0] = 0;
    if (g_teste[0]) {
        const wchar_t *sub = IsEqualGUID(id, &FOLDERID_Desktop) ? L"Desktop" : IsEqualGUID(id, &FOLDERID_Startup) ? L"Startup" : L"Programs";
        swprintf(saida, MAX_PATH * 2, L"%ls\\%ls", g_teste, sub);
        SHCreateDirectoryExW(NULL, saida, NULL);
        swprintf(saida, MAX_PATH * 2, L"%ls\\%ls\\%ls", g_teste, sub, nome);
        return;
    }
    if (SUCCEEDED(SHGetKnownFolderPath(id, 0, NULL, &p))) {
        swprintf(saida, MAX_PATH * 2, L"%ls\\%ls", p, nome);
        CoTaskMemFree(p);
    }
}

// ---------------- registro (Configurações > Aplicativos) ----------------
static void reg_texto(HKEY k, const wchar_t *nome, const wchar_t *valor) {
    RegSetValueExW(k, nome, 0, REG_SZ, (const BYTE *)valor, (DWORD)((wcslen(valor) + 1) * sizeof(wchar_t)));
}
static void registrar(const wchar_t *chave, const wchar_t *nome, const wchar_t *versao, const wchar_t *pasta, const wchar_t *exe) {
    HKEY k;
    wchar_t tmp[MAX_PATH * 2];
    if (RegCreateKeyExW(HKEY_CURRENT_USER, chave, 0, NULL, 0, KEY_WRITE, NULL, &k, NULL) != ERROR_SUCCESS) return;
    reg_texto(k, L"DisplayName", nome);
    reg_texto(k, L"DisplayVersion", versao);
    reg_texto(k, L"Publisher", EDITOR);
    reg_texto(k, L"InstallLocation", pasta);
    swprintf(tmp, MAX_PATH * 2, L"\"%ls\\Desinstalar.exe\"", pasta);
    reg_texto(k, L"UninstallString", tmp);
    swprintf(tmp, MAX_PATH * 2, L"%ls\\%ls", pasta, exe);
    reg_texto(k, L"DisplayIcon", tmp);
    reg_texto(k, L"URLInfoAbout", LINK);
    DWORD um = 1, tamanho = bytesExtraidos / 1024 + 1;
    RegSetValueExW(k, L"NoModify", 0, REG_DWORD, (BYTE *)&um, 4);
    RegSetValueExW(k, L"NoRepair", 0, REG_DWORD, (BYTE *)&um, 4);
    RegSetValueExW(k, L"EstimatedSize", 0, REG_DWORD, (BYTE *)&tamanho, 4);
    RegCloseKey(k);
}
// Lê um texto do registro (nome = NULL: o valor padrão da chave). saida: MAX_PATH * 2 letras.
static int ler_reg(const wchar_t *chave, const wchar_t *nome, wchar_t *saida) {
    DWORD tam = MAX_PATH * 2 * sizeof(wchar_t);
    saida[0] = 0;
    return RegGetValueW(HKEY_CURRENT_USER, chave, nome, RRF_RT_REG_SZ, NULL, saida, &tam) == ERROR_SUCCESS && saida[0];
}

static int parece_orion(const wchar_t *pasta) {
    wchar_t t[MAX_PATH * 2];
    swprintf(t, MAX_PATH * 2, L"%ls\\app\\orion_app.pyw", pasta);
    if (existe_arquivo(t)) return 1;
    swprintf(t, MAX_PATH * 2, L"%ls\\Orion.exe", pasta);
    return existe_arquivo(t);
}

static int parece_viewer(const wchar_t *pasta) {
    wchar_t t[MAX_PATH * 2];
    swprintf(t, MAX_PATH * 2, L"%ls\\" EXE_VIEWER, pasta);
    return existe_arquivo(t);
}

// Onde fica (ou vai ficar) um programa: a pasta da instalação anterior ou a padrão. Devolve 1 se já está instalado.
static int pasta_do_programa(int viewer, wchar_t *saida) {
    if (ler_reg(viewer ? CHAVE_VIEWER : CHAVE_REG, L"InstallLocation", saida) && (viewer ? parece_viewer(saida) : parece_orion(saida))) return 1;
    // sem registro: procura na pasta padrão de agora e na do nome antigo, para não criar uma segunda cópia
    const wchar_t *nomes[2] = { viewer ? PASTA_VIEWER : PASTA_ORION, viewer ? ANTIGO_VIEWER : ANTIGO_ORION };
    wchar_t local[MAX_PATH];
    ExpandEnvironmentStringsW(L"%LOCALAPPDATA%\\Programs", local, MAX_PATH);
    for (int i = 0; i < 2; i++) {
        swprintf(saida, MAX_PATH * 2, L"%ls\\%ls", local, nomes[i]);
        if (viewer ? parece_viewer(saida) : parece_orion(saida)) return 1;
    }
    swprintf(saida, MAX_PATH * 2, L"%ls\\%ls", local, nomes[0]);
    return 0;
}

// ---------------- apagar (só o que é do Orion) ----------------
static void apagar(const wchar_t *caminho) {
    wchar_t duplo[MAX_PATH * 2 + 2] = L"";
    wcsncpy(duplo, caminho, MAX_PATH * 2);
    duplo[wcslen(duplo) + 1] = 0;          // a API pede dois zeros no fim
    SHFILEOPSTRUCTW op = { 0 };
    op.wFunc = FO_DELETE;
    op.pFrom = duplo;
    op.fFlags = FOF_NO_UI;
    SHFileOperationW(&op);
}

// ---------------- Viewer ----------------
static void passo(int pct, const wchar_t *txt) { g_progresso = pct; if (txt) wcscpy(g_status, txt); repintar(); }

// O Viewer já foi um plugin do Orion (plugins\\orion_viewer). Guarda em `lista` as cópias que existem: a que está
// no "Abrir com", a do Orion instalado e a da pasta que está sendo atualizada.
#define MAX_VELHOS 4
static int plugins_antigos(const wchar_t *pastaOrion, wchar_t lista[MAX_VELHOS][MAX_PATH * 2]) {
    static const wchar_t FIM[] = L"\\plugins\\orion_viewer";
    wchar_t cand[MAX_VELHOS][MAX_PATH * 2] = { L"", L"", L"", L"" }, t[MAX_PATH * 2];
    int n = 0;
    // comando no registro: "C:\...\orion_viewer.exe" "%1"
    if (ler_reg(L"Software\\Classes\\Orion.Viewer\\shell\\open\\command", NULL, t) && t[0] == L'"') {
        wchar_t *f = wcschr(t + 1, L'"');
        if (f) { *f = 0; PathRemoveFileSpecW(t + 1); wcscpy(cand[0], t + 1); }
    }
    if (ler_reg(CHAVE_REG, L"InstallLocation", t)) swprintf(cand[1], MAX_PATH * 2, L"%ls%ls", t, FIM);
    if (pastaOrion && pastaOrion[0]) swprintf(cand[2], MAX_PATH * 2, L"%ls%ls", pastaOrion, FIM);
    ExpandEnvironmentStringsW(L"%LOCALAPPDATA%\\Programs\\" ANTIGO_ORION, t, MAX_PATH);
    swprintf(cand[3], MAX_PATH * 2, L"%ls%ls", t, FIM);
    for (int i = 0; i < MAX_VELHOS; i++) {
        size_t lc = wcslen(cand[i]), lf = wcslen(FIM);
        if (lc <= lf || _wcsicmp(cand[i] + lc - lf, FIM) != 0) continue;       // só mexe em pasta de plugin
        swprintf(t, MAX_PATH * 2, L"%ls\\plugin.json", cand[i]);
        if (!existe_arquivo(t)) continue;
        int repetida = 0;
        for (int j = 0; j < n; j++) repetida |= _wcsicmp(lista[j], cand[i]) == 0;
        if (!repetida) wcscpy(lista[n++], cand[i]);
    }
    return n;
}

typedef struct { const wchar_t *pasta; HWND achada; } Busca;
static BOOL CALLBACK ver_janela(HWND h, LPARAM l) {
    Busca *b = (Busca *)l;
    wchar_t classe[32] = L"", img[MAX_PATH * 2];
    GetClassNameW(h, classe, 32);
    if (wcscmp(classe, L"OrionViewer") != 0) return TRUE;
    DWORD pid = 0, tam = MAX_PATH * 2;
    GetWindowThreadProcessId(h, &pid);
    HANDLE p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!p) return TRUE;
    if (QueryFullProcessImageNameW(p, 0, img, &tam)) {
        PathRemoveFileSpecW(img);
        if (_wcsicmp(img, b->pasta) == 0) b->achada = h;
    }
    CloseHandle(p);
    return b->achada == NULL;
}

// Fecha as janelas do Viewer que roda desta pasta. Com algo sem salvar, ele mesmo pergunta. 0 = o usuário desistiu.
static int fechar_viewer(const wchar_t *pasta) {
    for (;;) {
        for (int i = 0; i < 80; i++) {
            Busca b = { pasta, NULL };
            EnumWindows(ver_janela, (LPARAM)&b);
            if (!b.achada) { if (i) Sleep(300); return 1; }
            // Janela desativada = já está perguntando se salva. Pedir de novo fecharia as versões antigas sem salvar.
            if (i % 20 == 0 && IsWindowEnabled(b.achada)) { SetForegroundWindow(b.achada); PostMessageW(b.achada, WM_CLOSE, 0, 0); }
            Sleep(100);
        }
        if (MessageBoxW(hJan, L"O " NOME_VIEWER L" est\u00e1 aberto. Salve o que precisar, feche ele e clique em Repetir.",
                        PRODUTO, MB_RETRYCANCEL | MB_ICONWARNING | MB_SETFOREGROUND) != IDRETRY) return 0;
    }
}

static void rodar_viewer(const wchar_t *pasta, const wchar_t *arg) {
    wchar_t linha[MAX_PATH * 3];
    swprintf(linha, MAX_PATH * 3, L"\"%ls\\" EXE_VIEWER L"\" %ls", pasta, arg);
    rodar_e_esperar(linha, CREATE_NO_WINDOW);
}

// Atalho com o nome atual; se o nome do app mudou, tira o antigo. quer: 1 cria, 0 apaga, -1 só troca o nome se já existia.
static void atalho(REFKNOWNFOLDERID onde, const wchar_t *nome, const wchar_t *antigo, int quer, const wchar_t *exe, const wchar_t *pasta, const wchar_t *desc) {
    wchar_t arq[MAX_PATH], lnk[MAX_PATH * 2];
    int tinha = 0;
    if (wcscmp(nome, antigo) != 0) {
        swprintf(arq, MAX_PATH, L"%ls.lnk", antigo);
        caminho_conhecido(onde, arq, lnk);
        if (lnk[0]) tinha = DeleteFileW(lnk);
    }
    if (quer < 0 && !tinha) return;
    swprintf(arq, MAX_PATH, L"%ls.lnk", nome);
    caminho_conhecido(onde, arq, lnk);
    if (!lnk[0]) return;
    if (quer) criar_atalho(lnk, exe, pasta, desc);
    else DeleteFileW(lnk);
}

// Instala o Viewer em `pasta` e tira o plugin antigo. desktop: 1 cria, 0 apaga, -1 deixa como está (só troca o nome).
static int instalar_viewer(const wchar_t *pasta, const wchar_t *pastaOrion, int desktop, wchar_t *erro) {
    wchar_t velhos[MAX_VELHOS][MAX_PATH * 2], t[MAX_PATH * 2];
    int n = plugins_antigos(pastaOrion, velhos);
    for (int i = -1; i < n; i++)
        if (!fechar_viewer(i < 0 ? pasta : velhos[i])) { wcscpy(erro, L"O " NOME_VIEWER L" ficou aberto e n\u00e3o foi instalado."); return 0; }
    SHCreateDirectoryExW(NULL, pasta, NULL);
    if (!extrair(pasta, 1, erro)) {
        if (!erro[0]) wcscpy(erro, L"O instalador parece estar corrompido. Baixe de novo.");
        return 0;
    }
    criar_desinstalador(pasta);
    registrar(CHAVE_VIEWER, NOME_VIEWER, VERSAO_VIEWER, pasta, EXE_VIEWER);
    swprintf(t, MAX_PATH * 2, L"%ls\\" EXE_VIEWER, pasta);
    const wchar_t *desc = L"Fotos, v\u00eddeos, m\u00fasicas, textos, planilhas e PDF";
    atalho(&FOLDERID_Programs, NOME_VIEWER, ANTIGO_VIEWER, 1, t, pasta, desc);
    atalho(&FOLDERID_Desktop, NOME_VIEWER, ANTIGO_VIEWER, desktop, t, pasta, desc);
    // Aponta o "Abrir com" para o lugar novo ANTES de apagar o plugin. O nome no registro (Orion.Viewer) é o mesmo,
    // então quem escolheu o Viewer como padrão continua com ele.
    rodar_viewer(pasta, L"--registrar");
    for (int i = 0; i < n; i++) {
        swprintf(t, MAX_PATH * 2, L"%ls\\plugin.json", velhos[i]);
        DeleteFileW(t);                              // mesmo se algum arquivo estiver preso, o Orion não vê mais o plugin
        apagar(velhos[i]);
    }
    return 1;
}

static int desinstalar_viewer(const wchar_t *pasta) {
    wchar_t t[MAX_PATH * 2];
    int r = MessageBoxW(NULL, L"Desinstalar o " NOME_VIEWER L"?\n\nApagar tamb\u00e9m as configura\u00e7\u00f5es e a lista de recentes dele?\n"
        L"(as suas fotos, v\u00eddeos e arquivos n\u00e3o s\u00e3o apagados)\n\nSim \u2014 desinstalar e apagar as configura\u00e7\u00f5es\n"
        L"N\u00e3o \u2014 desinstalar e manter as configura\u00e7\u00f5es\nCancelar \u2014 n\u00e3o desinstalar",
        L"Desinstalar " NOME_VIEWER, MB_YESNOCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2);
    if (r == IDCANCEL || !fechar_viewer(pasta)) return 0;
    rodar_viewer(pasta, L"--remover");
    const wchar_t *itens[] = { EXE_VIEWER, L"ffmpeg.exe", L"FFMPEG_LICENCA.txt" };
    for (int i = 0; i < 3; i++) { swprintf(t, MAX_PATH * 2, L"%ls\\%ls", pasta, itens[i]); apagar(t); }
    if (r == IDYES) {
        if (g_teste[0]) swprintf(t, MAX_PATH * 2, L"%ls\\" DADOS_VIEWER, g_teste);
        else ExpandEnvironmentStringsW(L"%LOCALAPPDATA%\\" DADOS_VIEWER, t, MAX_PATH * 2);
        apagar(t);
    }
    atalho(&FOLDERID_Programs, NOME_VIEWER, ANTIGO_VIEWER, 0, NULL, NULL, NULL);
    atalho(&FOLDERID_Desktop, NOME_VIEWER, ANTIGO_VIEWER, 0, NULL, NULL, NULL);
    RegDeleteTreeW(HKEY_CURRENT_USER, CHAVE_VIEWER);
    MessageBoxW(NULL, NOME_VIEWER L" desinstalado.", L"Desinstalar " NOME_VIEWER, MB_ICONINFORMATION);
    return 1;
}

// ---------------- instalar ----------------

static void instalar(void) {
    if (g_ocupado || g_fim) return;
    wchar_t pasta[MAX_PATH * 2], erro[MAX_PATH * 3] = L"", t[MAX_PATH * 2];
    wcscpy(pasta, g_pasta);
    size_t L = wcslen(pasta);
    while (L > 3 && (pasta[L - 1] == L'\\' || pasta[L - 1] == L'/')) pasta[--L] = 0;
    if (L < 3) { MessageBoxW(hJan, L"Escolha uma pasta de instalação.", PRODUTO, MB_ICONWARNING); return; }
    g_ocupado = 1;
    repintar();
    if (!garantir_python()) { g_ocupado = 0; g_progresso = -1; g_status[0] = 0; repintar(); return; }

#if SO_VIEWER
    passo(25, L"Copiando os arquivos...");
    if (!instalar_viewer(pasta, NULL, g_desk, erro)) {
        MessageBoxW(hJan, erro, L"Erro ao instalar", MB_ICONERROR);
        g_ocupado = 0; g_progresso = -1; g_status[0] = 0; repintar();
        return;
    }
    swprintf(g_exe, MAX_PATH * 2, L"%ls\\" EXE_VIEWER, pasta);
    wcscpy(g_dirpasta, pasta);
    (void)t;
#else
    passo(10, L"Fechando o " NOME_CURTO L" (se estiver aberto)...");
    fechar_orion(pasta);
    passo(25, L"Copiando os arquivos...");
    SHCreateDirectoryExW(NULL, pasta, NULL);
    if (!extrair(pasta, 0, erro)) {
        if (!erro[0]) wcscpy(erro, L"O instalador parece estar corrompido. Baixe de novo.");
        MessageBoxW(hJan, erro, L"Erro ao instalar", MB_ICONERROR);
        g_ocupado = 0; g_progresso = -1; g_status[0] = 0; repintar();
        return;
    }
    swprintf(t, MAX_PATH * 2, L"%ls\\ferramentas\\Parar Orion.bat", pasta);   // agora se chama "Parar Mintaka.bat"
    DeleteFileW(t);
    passo(60, L"Criando atalhos...");
    criar_desinstalador(pasta);
    swprintf(g_exe, MAX_PATH * 2, L"%ls\\Orion.exe", pasta);
    wcscpy(g_dirpasta, pasta);
    const wchar_t *desc = NOME_CURTO L" - assistente de voz";
    atalho(&FOLDERID_Programs, NOME, ANTIGO_ORION, 1, g_exe, pasta, desc);
    atalho(&FOLDERID_Desktop, NOME, ANTIGO_ORION, g_desk, g_exe, pasta, desc);
    atalho(&FOLDERID_Startup, ATALHO_INICIO, ANTIGO_INICIO, g_inicio, g_exe, pasta, desc);
    registrar(CHAVE_REG, NOME, VERSAO, pasta, L"Orion.exe");
    if (g_viewer) {
        passo(75, L"Instalando o " NOME_VIEWER L"...");
        pasta_do_programa(1, t);
        if (!instalar_viewer(t, pasta, -1, erro)) MessageBoxW(hJan, erro, NOME_VIEWER, MB_ICONWARNING);   // o Orion já está instalado
    }
#endif
    passo(100, L"Pronto!");
    Sleep(250);
    g_ocupado = 0;
    g_fim = 1;
    if (g_abrir) ShellExecuteW(NULL, L"open", g_exe, NULL, pasta, SW_SHOWNORMAL);
    repintar();
}

// ---------------- desinstalar ----------------
// apaga o próprio desinstalador (e a pasta, se ficou vazia) depois de fechar
static void apagar_depois(const wchar_t *eu, const wchar_t *pasta) {
    wchar_t linha[MAX_PATH * 6];
    swprintf(linha, MAX_PATH * 6, L"cmd.exe /c ping 127.0.0.1 -n 3 >nul & del /f /q \"%ls\" & rmdir \"%ls\"", eu, pasta);
    STARTUPINFOW si = { sizeof(si) };
    PROCESS_INFORMATION pi;
    if (CreateProcessW(NULL, linha, NULL, NULL, FALSE, CREATE_NO_WINDOW, NULL, NULL, &si, &pi)) {
        CloseHandle(pi.hThread); CloseHandle(pi.hProcess);
    }
}

static int desinstalar(void) {
    wchar_t eu[MAX_PATH], pasta[MAX_PATH * 2], t[MAX_PATH * 2], msg[MAX_PATH * 3];
    GetModuleFileNameW(NULL, eu, MAX_PATH);
    wcscpy(pasta, eu);
    wchar_t *b = wcsrchr(pasta, L'\\');
    if (b) *b = 0;
    if (parece_viewer(pasta) && !parece_orion(pasta)) {
        if (desinstalar_viewer(pasta)) apagar_depois(eu, pasta);
        return 0;
    }
    if (!parece_orion(pasta)) {
        MessageBoxW(NULL, L"N\u00e3o achei o " NOME_CURTO L" nesta pasta.", L"Desinstalar " NOME, MB_ICONWARNING);
        return 1;
    }
    swprintf(msg, MAX_PATH * 3, L"Desinstalar o " NOME L" de:\n%ls ?", pasta);
    if (MessageBoxW(NULL, msg, L"Desinstalar " NOME, MB_YESNO | MB_ICONQUESTION) != IDYES) return 0;
    int r = MessageBoxW(NULL,
        L"Apagar tamb\u00e9m os seus dados?\n(chaves de API, mem\u00f3ria, configura\u00e7\u00f5es e o modelo de voz)\n\n"
        L"Sim \u2014 apagar tudo\nN\u00e3o \u2014 manter a pasta \"dados\" (para reinstalar depois sem perder nada)",
        L"Desinstalar " NOME, MB_YESNOCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2);
    if (r == IDCANCEL) return 0;
    fechar_orion(pasta);
    // apaga só o que é do Orion, nunca a pasta inteira (vai que tem outras coisas suas lá)
    const wchar_t *itens[] = { L"app", L"ferramentas", L"_versao_antiga", L"Orion.exe", L"LEIA-ME.md" };
    for (int i = 0; i < 5; i++) { swprintf(t, MAX_PATH * 2, L"%ls\\%ls", pasta, itens[i]); apagar(t); }
    if (r == IDYES) { swprintf(t, MAX_PATH * 2, L"%ls\\dados", pasta); apagar(t); }
    atalho(&FOLDERID_Programs, NOME, ANTIGO_ORION, 0, NULL, NULL, NULL);
    atalho(&FOLDERID_Desktop, NOME, ANTIGO_ORION, 0, NULL, NULL, NULL);
    atalho(&FOLDERID_Startup, ATALHO_INICIO, ANTIGO_INICIO, 0, NULL, NULL, NULL);
    RegDeleteTreeW(HKEY_CURRENT_USER, CHAVE_REG);
    MessageBoxW(NULL, r == IDYES ? NOME_CURTO L" desinstalado." : NOME_CURTO L" desinstalado. Seus dados ficaram na pasta \"dados\".",
                L"Desinstalar " NOME, MB_ICONINFORMATION);
    apagar_depois(eu, pasta);
    return 0;
}

// ---------------- janela (desenhada à mão com GDI+, sem controles do Windows) ----------------
// Cores (ARGB) iguais às das Configurações (paleta() em app/orion_ui_widgets.py, tema Gelo e ouro)
#define C_FUNDO     0xFF101A33
#define C_LATERAL   0xFF0C1429
#define C_CARTAO    0xFF182442
#define C_HOVER     0xFF202F54
#define C_BORDA     0xFF2A3960
#define C_CONTROLE  0xFF212F54
#define C_CONTR_HV  0xFF2C3C69
#define C_CONTR_BD  0xFF405280
#define C_CAMPO     0xFF0E172D
#define C_TEXTO     0xFFF3EEE2
#define C_TEXTO2    0xFFC3CBE0
#define C_TEXTO3    0xFF97A3C4
#define C_ACENTO    0xFF8FD3FF            // ligado / escolhido
#define C_AMBAR     0xFFFFC45E            // agir (botão principal) e a estrela Mintaka
#define C_AMBAR_HV  0xFFFFD386
#define C_OK        0xFF4ADE80
#define C_AVISO     0xFFFFC45E

enum { A_ALTERAR, A_DESK, A_INICIO, A_ABRIR, A_VIEWER, A_CANCELAR, A_INSTALAR, A_ABRIR_ORION, A_FECHAR, A_JAN_MIN, A_JAN_X, N_ALVOS };
static RECT alvo[N_ALVOS];
static int alvo_ativo[N_ALVOS];
static int hover = -1, foco = -1;             // foco: controle escolhido com o Tab
static ULONG_PTR gdiToken;
static GpBitmap *banner = NULL;
static IStream *bannerStream = NULL;
static GpFontFamily *famTexto = NULL, *famTitulo = NULL;

#define LARG 760
#define ALT  500
#define LADO 260                         // painel da constelação, à esquerda
#define CX   300                         // coluna do conteúdo
#define CL   428

static void repintar(void) {
    if (hJan) RedrawWindow(hJan, NULL, NULL, RDW_INVALIDATE | RDW_UPDATENOW);
}

// ---- formas arredondadas e texto ----
static GpPath *caminho_arred(float x, float y, float w, float h, float r) {
    GpPath *p = NULL;
    GdipCreatePath(FillModeAlternate, &p);
    float d = r * 2;
    if (d > w) d = w;
    if (d > h) d = h;
    GdipAddPathArc(p, x, y, d, d, 180, 90);
    GdipAddPathArc(p, x + w - d, y, d, d, 270, 90);
    GdipAddPathArc(p, x + w - d, y + h - d, d, d, 0, 90);
    GdipAddPathArc(p, x, y + h - d, d, d, 90, 90);
    GdipClosePathFigure(p);
    return p;
}

static void encher(GpGraphics *g, float x, float y, float w, float h, float r, ARGB cor) {
    GpSolidFill *b = NULL;
    GdipCreateSolidFill(cor, &b);
    if (r <= 0) GdipFillRectangle(g, (GpBrush *)b, x, y, w, h);       // arco de raio zero não desenha nada
    else {
        GpPath *p = caminho_arred(x, y, w, h, r);
        GdipFillPath(g, (GpBrush *)b, p);
        GdipDeletePath(p);
    }
    GdipDeleteBrush((GpBrush *)b);
}

static void contornar(GpGraphics *g, float x, float y, float w, float h, float r, ARGB cor, float esp) {
    GpPath *p = caminho_arred(x, y, w, h, r);
    GpPen *c = NULL;
    GdipCreatePen1(cor, esp, UnitPixel, &c);
    GdipDrawPath(g, c, p);
    GdipDeletePen(c);
    GdipDeletePath(p);
}

static void circulo(GpGraphics *g, float cx, float cy, float r, ARGB cor) {
    GpSolidFill *b = NULL;
    GdipCreateSolidFill(cor, &b);
    GdipFillEllipse(g, (GpBrush *)b, cx - r, cy - r, r * 2, r * 2);
    GdipDeleteBrush((GpBrush *)b);
}

// alinh: 0 = esquerda, 1 = centro, 2 = direita.  reticencias: corta caminhos longos no meio ("C:\...\pasta")
static void texto(GpGraphics *g, const wchar_t *t, float x, float y, float w, float h, float tam, int negrito,
                  ARGB cor, int alinh, int reticencias) {
    GpFont *f = NULL;
    GdipCreateFont(negrito ? famTitulo : famTexto, (REAL)S((int)tam), negrito ? FontStyleBold : FontStyleRegular,
                   UnitPixel, &f);
    GpStringFormat *fmt = NULL;
    GdipCreateStringFormat(StringFormatFlagsNoWrap, LANG_NEUTRAL, &fmt);
    GdipSetStringFormatAlign(fmt, alinh == 1 ? StringAlignmentCenter : alinh == 2 ? StringAlignmentFar : StringAlignmentNear);
    GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
    GdipSetStringFormatTrimming(fmt, reticencias ? StringTrimmingEllipsisPath : StringTrimmingEllipsisCharacter);
    GpSolidFill *b = NULL;
    GdipCreateSolidFill(cor, &b);
    RectF r = { (REAL)S((int)x), (REAL)S((int)y), (REAL)S((int)w), (REAL)S((int)h) };
    GdipDrawString(g, t, -1, f, &r, fmt, (GpBrush *)b);
    GdipDeleteBrush((GpBrush *)b);
    GdipDeleteStringFormat(fmt);
    GdipDeleteFont(f);
}

// coordenadas lógicas (96 dpi) -> pixels
static float P(float v) { return (float)S((int)(v + 0.5f)); }

static void def_alvo(int id, int x, int y, int w, int h, int ativo) {
    alvo[id].left = S(x); alvo[id].top = S(y); alvo[id].right = S(x + w); alvo[id].bottom = S(y + h);
    alvo_ativo[id] = ativo;
}

static void botao(GpGraphics *g, int id, int x, int y, int w, int h, const wchar_t *t, int principal) {
    int hv = hover == id;
    ARGB fundo = principal ? (hv ? C_AMBAR_HV : C_AMBAR) : (hv ? C_CONTR_HV : C_CONTROLE);
    encher(g, P(x), P(y), P(w), P(h), P(8), fundo);
    if (!principal) contornar(g, P(x) + 0.5f, P(y) + 0.5f, P(w) - 1, P(h) - 1, P(8), C_CONTR_BD, 1);
    texto(g, t, x, y, w, h, 14, principal, principal ? C_FUNDO : C_TEXTO, 1, 0);
    def_alvo(id, x, y, w, h, 1);
}

// uma linha de opção: texto à esquerda e a chave à direita; a linha inteira é clicável
#define LINHA 44
static void opcao(GpGraphics *g, int id, int y, int ligado, const wchar_t *rotulo, int ultima) {
    int hv = hover == id && !g_ocupado, x = CX + CL - 16 - 44, yc = y + LINHA / 2;
    if (hv) encher(g, P(CX + 5), P(y + 3), P(CL - 10), P(LINHA - 6), P(8), C_HOVER);
    texto(g, rotulo, CX + 13, y, CL - 90, LINHA, 14, 0, g_ocupado ? C_TEXTO3 : C_TEXTO, 0, 0);
    if (ligado) {
        encher(g, P(x), P(yc - 12), P(44), P(24), P(12), g_ocupado ? C_TEXTO3 : C_ACENTO);
        circulo(g, P(x + 32), P(yc), P(8), C_FUNDO);
    } else {
        encher(g, P(x), P(yc - 12), P(44), P(24), P(12), C_CONTROLE);
        contornar(g, P(x) + 0.5f, P(yc - 12) + 0.5f, P(44) - 1, P(24) - 1, P(12), C_TEXTO3, P(1));
        circulo(g, P(x + 12), P(yc), P(7), C_TEXTO2);
    }
    if (!ultima) encher(g, P(CX + 16), P(y + LINHA), P(CL - 32), 1, 0, C_BORDA);
    def_alvo(id, CX, y, CL, LINHA, !g_ocupado);
}

// título na fonte do app (Outfit, dentro do .exe). É variável: só o GDI enxerga o peso "SemiBold", o GDI+ não.
static void titulo(GpGraphics *g, const wchar_t *t, int x, int y, int w, int tam, ARGB cor, int centro) {
    HDC dc = NULL;
    if (GdipGetDC(g, &dc) != Ok) return;
    wchar_t achada[LF_FACESIZE] = L"";
    HFONT f = CreateFontW(-S(tam), 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, L"Outfit SemiBold");
    HGDIOBJ velha = SelectObject(dc, f);
    GetTextFaceW(dc, LF_FACESIZE, achada);
    if (_wcsnicmp(achada, L"Outfit", 6) != 0) {          // Windows sem fontes variáveis: a do sistema
        SelectObject(dc, velha);
        DeleteObject(f);
        f = CreateFontW(-S(tam), 0, 0, 0, FW_SEMIBOLD, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, L"Segoe UI");
        velha = SelectObject(dc, f);
    }
    RECT r = { S(x), S(y), S(x + w), S(y + tam * 3 / 2) };
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, RGB((cor >> 16) & 255, (cor >> 8) & 255, cor & 255));
    DrawTextW(dc, t, -1, &r, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | (centro ? DT_CENTER : DT_LEFT));
    SelectObject(dc, velha);
    DeleteObject(f);
    GdipReleaseDC(g, dc);
}

// brilho em volta de uma estrela acesa
static void brilho(GpGraphics *g, float cx, float cy, float r, ARGB cor) {
    GpPath *p = NULL;
    GpPathGradient *b = NULL;
    GdipCreatePath(FillModeAlternate, &p);
    GdipAddPathEllipse(p, cx - r, cy - r, r * 2, r * 2);
    if (GdipCreatePathGradientFromPath(p, &b) == Ok) {
        ARGB fora = cor & 0x00FFFFFF;
        INT n = 1;
        GdipSetPathGradientCenterColor(b, (cor & 0x00FFFFFF) | 0xA0000000);
        GdipSetPathGradientSurroundColorsWithCount(b, &fora, &n);
        GdipFillPath(g, (GpBrush *)b, p);
        GdipDeleteBrush((GpBrush *)b);
    }
    GdipDeletePath(p);
}

// Órion (mesmos pontos de ESTRELAS em app/orion_tema.py). Começa só com Mintaka acesa; as outras acendem com a instalação.
static void constelacao(GpGraphics *g, int acesas) {
    static const float E[8][3] = { { .02f, -.80f, 1.6f }, { -.42f, -.50f, 3.0f }, { .37f, -.43f, 2.2f }, { -.14f, .05f, 2.1f },
                                   { 0, 0, 2.3f }, { .14f, -.05f, 2.1f }, { -.32f, .62f, 2.1f }, { .42f, .56f, 3.0f } };
    static const int L[8][2] = { { 0, 1 }, { 0, 2 }, { 1, 3 }, { 2, 5 }, { 3, 4 }, { 4, 5 }, { 3, 6 }, { 5, 7 } };
    static const int ORDEM[8] = { 5, 4, 3, 1, 0, 2, 7, 6 };
    float x[8], y[8], e = 138;
    int on[8] = { 0 };
    for (int i = 0; i < acesas && i < 8; i++) on[ORDEM[i]] = 1;
    for (int i = 0; i < 8; i++) { x[i] = P(LADO / 2 + E[i][0] * e * 1.05f); y[i] = P(206 + (E[i][1] + .09f) * e); }
    for (int i = 0; i < 8; i++) {
        GpPen *c = NULL;
        GdipCreatePen1(on[L[i][0]] && on[L[i][1]] ? 0xA08FD3FF : 0x5097A3C4, P(1), UnitPixel, &c);
        GdipDrawLine(g, c, x[L[i][0]], y[L[i][0]], x[L[i][1]], y[L[i][1]]);
        GdipDeletePen(c);
    }
    for (int i = 0; i < 8; i++) {
        float r = P(1) * (E[i][2] * 1.5f + 1.2f);
        ARGB cor = i == 5 ? C_AMBAR : C_TEXTO;
        if (i == 5) r *= 1.35f;
        if (on[i]) brilho(g, x[i], y[i], r * 4, cor);
        circulo(g, x[i], y[i], on[i] ? r : r * .75f, on[i] ? cor : 0xFF6F7A9C);
    }
}

// minimizar e fechar no canto, no lugar da barra de título do Windows (estilo Windows 11)
#define BJ_L 46
#define BJ_A 32
static void botoes_janela(GpGraphics *g) {
    int ids[2] = { A_JAN_MIN, A_JAN_X };
    for (int i = 0; i < 2; i++) {
        int x = LARG - BJ_L * (2 - i), id = ids[i];
        if (hover == id) encher(g, P(x), 0, P(BJ_L), P(BJ_A), 0, id == A_JAN_X ? 0xFFC42B1C : 0x1FFFFFFF);
        GpPen *c = NULL;
        GdipCreatePen1(hover == id ? 0xFFFFFFFF : C_TEXTO2, P(1), UnitPixel, &c);
        float cx = P(x + BJ_L / 2.0f), cy = P(BJ_A / 2.0f), m = P(5);
        if (id == A_JAN_MIN) GdipDrawLine(g, c, cx - m, cy, cx + m, cy);
        else {
            GdipDrawLine(g, c, cx - m, cy - m, cx + m, cy + m);
            GdipDrawLine(g, c, cx - m, cy + m, cx + m, cy - m);
        }
        GdipDeletePen(c);
        def_alvo(id, x, 0, BJ_L, BJ_A, 1);
    }
}

static void desenhar(HDC dc, int W, int H) {
    (void)W;
    GpGraphics *g = NULL;
    GdipCreateFromHDC(dc, &g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetTextRenderingHint(g, TextRenderingHintClearTypeGridFit);
    GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    GdipGraphicsClear(g, C_FUNDO);
    for (int i = 0; i < N_ALVOS; i++) alvo_ativo[i] = 0;

    // painel da esquerda: céu (imagem gerada pelo build), constelação, nome e versão
    encher(g, 0, 0, P(LADO), (float)H, 0, C_LATERAL);
    if (banner) GdipDrawImageRectI(g, (GpImage *)banner, 0, 0, S(LADO), S(ALT));
    constelacao(g, g_fim ? 8 : g_progresso < 0 ? 1 : 1 + g_progresso * 7 / 100);
    titulo(g, PRODUTO, 0, 392, LADO, 22, C_TEXTO, 1);
    texto(g, L"vers\u00e3o " VERSAO_PRODUTO, 0, 426, LADO, 20, 13, 0, C_TEXTO3, 1, 0);
    botoes_janela(g);

    if (!g_fim) {
        titulo(g, atualizacao ? L"Atualizar o " PRODUTO_CURTO : L"Instalar o " PRODUTO_CURTO, CX, 44, CL, 28, C_TEXTO, 0);
        texto(g, atualizacao
#if SO_VIEWER
                  ? L"Suas configura\u00e7\u00f5es ficam como est\u00e3o."
                  : L"Fotos, v\u00eddeos, m\u00fasicas, textos, planilhas e PDF num lugar s\u00f3.",
#else
                  ? L"Suas chaves, mem\u00f3ria e configura\u00e7\u00f5es ficam como est\u00e3o."
                  : L"Um assistente de voz para o Windows. Chame com \"" FRASE L"\".",
#endif
              CX - 3, 88, CL + 10, 22, 14, 0, C_TEXTO2, 0, 0);

        // pasta
        texto(g, L"Pasta", CX - 3, 126, 200, 20, 13, 0, C_TEXTO2, 0, 0);
        encher(g, P(CX), P(150), P(CL), P(44), P(10), C_CAMPO);
        contornar(g, P(CX) + 0.5f, P(150) + 0.5f, P(CL) - 1, P(44) - 1, P(10), C_CONTR_BD, 1);
        texto(g, g_pasta, CX + 11, 150, g_ocupado ? CL - 24 : CL - 116, 44, 13, 0, C_TEXTO, 0, 1);
        if (!g_ocupado) botao(g, A_ALTERAR, CX + CL - 92, 156, 86, 32, L"Alterar", 0);

        // opções
        int y = 210, n = SO_VIEWER ? 2 : 4;
        encher(g, P(CX), P(y), P(CL), P(LINHA * n), P(10), C_CARTAO);
        opcao(g, A_DESK, y, g_desk, L"Criar atalho na \u00c1rea de Trabalho", 0);
#if SO_VIEWER
        opcao(g, A_ABRIR, y + LINHA, g_abrir, L"Abrir quando terminar", 1);
        if (g_python[0]) {                           // aqui: o aviso de que o plugin antigo vai sair
            circulo(g, P(CX + 5), P(321), P(4), C_ACENTO);
            texto(g, g_python, CX + 14, 310, CL - 10, 22, 12, 0, C_TEXTO3, 0, 0);
        }
#else
        opcao(g, A_INICIO, y + LINHA, g_inicio, L"Abrir junto com o Windows", 0);
        opcao(g, A_ABRIR, y + LINHA * 2, g_abrir, L"Abrir quando terminar", 0);
        opcao(g, A_VIEWER, y + LINHA * 3, g_viewer, L"Instalar o " NOME_VIEWER L" (fotos, v\u00eddeos e PDF)", 1);
        if (g_progresso < 0) {                       // Python
            circulo(g, P(CX + 5), P(407), P(4), g_python_ok ? C_OK : C_AVISO);
            texto(g, g_python, CX + 14, 396, CL - 10, 22, 12, 0, C_TEXTO3, 0, 1);
        }
#endif

        if (g_progresso >= 0) {
            texto(g, g_status, CX - 3, 430, CL, 20, 13, 0, C_TEXTO2, 0, 0);
            encher(g, P(CX), P(458), P(CL), P(8), P(4), C_CONTROLE);
            float w = P(CL) * (g_progresso / 100.0f);
            if (w > P(8)) encher(g, P(CX), P(458), w, P(8), P(4), C_AMBAR);
        }
        if (!g_ocupado) {
            botao(g, A_CANCELAR, CX + CL - 220, 440, 100, 38, L"Cancelar", 0);
            botao(g, A_INSTALAR, CX + CL - 112, 440, 112, 38, atualizacao ? L"Atualizar" : L"Instalar", 1);
        }
    } else {
        titulo(g, atualizacao ? PRODUTO_CURTO L" atualizado" : L"Tudo pronto", CX, 44, CL, 28, C_TEXTO, 0);
#if SO_VIEWER
        texto(g, g_abrir ? L"O " NOME_VIEWER L" est\u00e1 abrindo." : L"Abra pelo Menu Iniciar ou pelo bot\u00e3o abaixo.",
              CX - 3, 88, CL + 10, 22, 14, 0, C_TEXTO2, 0, 0);
        const wchar_t *frase = L"Abrir com \u203a " NOME_ABRIR_COM, *dica = L"Tamb\u00e9m aparece no clique direito de fotos, v\u00eddeos e PDF.";
#else
        texto(g, g_abrir ? L"O " NOME_CURTO L" est\u00e1 abrindo." : L"Abra pelo Menu Iniciar ou pelo bot\u00e3o abaixo.",
              CX - 3, 88, CL + 10, 22, 14, 0, C_TEXTO2, 0, 0);
        const wchar_t *frase = L"\u201c" FRASE L"\u201d", *dica = L"Diga isso e fale o seu pedido logo em seguida.";
        if (!atualizacao) texto(g, L"A primeira abertura leva cerca de um minuto.", CX - 3, 110, CL + 10, 22, 14, 0, C_TEXTO2, 0, 0);
#endif
        encher(g, P(CX), P(160), P(CL), P(92), P(14), C_CARTAO);
        titulo(g, frase, CX + 22, 176, CL - 44, 20, C_TEXTO, 0);
        texto(g, dica, CX + 19, 210, CL - 40, 22, 13, 0, C_TEXTO3, 0, 0);
        if (g_abrir) botao(g, A_FECHAR, CX + CL - 112, 440, 112, 38, L"Concluir", 1);
        else {
            botao(g, A_FECHAR, CX + CL - 246, 440, 96, 38, L"Fechar", 0);
            botao(g, A_ABRIR_ORION, CX + CL - 140, 440, 140, 38, SO_VIEWER ? L"Abrir agora" : L"Abrir o " NOME_CURTO, 1);
        }
    }
    if (foco >= 0 && alvo_ativo[foco]) {             // contorno de quem está usando o teclado
        RECT *r = &alvo[foco];
        contornar(g, r->left - 2.5f, r->top - 2.5f, r->right - r->left + 5.0f, r->bottom - r->top + 5.0f, P(10), C_TEXTO, P(2));
    }
    GdipDeleteGraphics(g);
}

static int alvo_em(int x, int y) {
    POINT p = { x, y };
    for (int i = 0; i < N_ALVOS; i++)
        if (alvo_ativo[i] && PtInRect(&alvo[i], p)) return i;
    return -1;
}

static void procurar_pasta(void) {
    IFileOpenDialog *d = NULL;
    if (FAILED(CoCreateInstance(&CLSID_FileOpenDialog, NULL, CLSCTX_ALL, &IID_IFileOpenDialog, (void **)&d))) return;
    DWORD op = 0;
    d->lpVtbl->GetOptions(d, &op);
    d->lpVtbl->SetOptions(d, op | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
    d->lpVtbl->SetTitle(d, L"Onde instalar o " PRODUTO_CURTO L"?");
    if (SUCCEEDED(d->lpVtbl->Show(d, hJan))) {
        IShellItem *it = NULL;
        if (SUCCEEDED(d->lpVtbl->GetResult(d, &it))) {
            PWSTR p = NULL;
            if (SUCCEEDED(it->lpVtbl->GetDisplayName(it, SIGDN_FILESYSPATH, &p))) {
                // pasta que já tem o programa = atualizar ali; senão cria a subpasta dele
                if (SO_VIEWER ? parece_viewer(p) : parece_orion(p)) wcscpy(g_pasta, p);
                else swprintf(g_pasta, MAX_PATH * 2, L"%ls\\%ls", p, SO_VIEWER ? PASTA_VIEWER : PASTA_ORION);
                CoTaskMemFree(p);
            }
            it->lpVtbl->Release(it);
        }
    }
    d->lpVtbl->Release(d);
    repintar();
}

static void clicar(int id) {
    switch (id) {
    case A_ALTERAR: if (!g_ocupado) procurar_pasta(); break;
    case A_DESK: g_desk = !g_desk; repintar(); break;
    case A_INICIO: g_inicio = !g_inicio; repintar(); break;
    case A_ABRIR: g_abrir = !g_abrir; repintar(); break;
    case A_VIEWER: g_viewer = !g_viewer; repintar(); break;
    case A_CANCELAR: if (!g_ocupado) DestroyWindow(hJan); break;
    case A_INSTALAR: instalar(); break;
    case A_ABRIR_ORION: ShellExecuteW(NULL, L"open", g_exe, NULL, g_dirpasta, SW_SHOWNORMAL); DestroyWindow(hJan); break;
    case A_FECHAR: DestroyWindow(hJan); break;
    case A_JAN_MIN: ShowWindow(hJan, SW_MINIMIZE); break;
    case A_JAN_X: SendMessageW(hJan, WM_CLOSE, 0, 0); break;      // WM_CLOSE: não fecha no meio da instalação
    }
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l) {
    switch (m) {
    case WM_NCCALCSIZE:
        if (w) {
            // tira só a barra de título do Windows: a borda, a sombra e o arrastar continuam dele
            RECT *r = (RECT *)l;
            LONG topo = r->top;
            LRESULT res = DefWindowProcW(h, m, w, l);
            r->top = topo;
            return res;
        }
        break;
    case WM_NCHITTEST: {
        LRESULT res = DefWindowProcW(h, m, w, l);
        if (res != HTCLIENT) return res;
        POINT p = { (short)LOWORD(l), (short)HIWORD(l) };
        ScreenToClient(h, &p);
        // faixa de cima (fora dos botões) = barra de título: arrastar, Snap e menu do clique direito
        if (p.y < S(BJ_A) && p.x < S(LARG - 2 * BJ_L)) return HTCAPTION;
        return HTCLIENT;
    }
    case WM_ERASEBKGND:
        return 1;                                    // tudo é pintado no WM_PAINT (sem piscar)
    case WM_PAINT: {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(h, &ps);
        RECT r;
        GetClientRect(h, &r);
        HDC mem = CreateCompatibleDC(dc);
        HBITMAP bmp = CreateCompatibleBitmap(dc, r.right, r.bottom);
        HGDIOBJ velho = SelectObject(mem, bmp);
        desenhar(mem, r.right, r.bottom);
        BitBlt(dc, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
        SelectObject(mem, velho);
        DeleteObject(bmp);
        DeleteDC(mem);
        EndPaint(h, &ps);
        return 0;
    }
    case WM_MOUSEMOVE: {
        int novo = alvo_em((short)LOWORD(l), (short)HIWORD(l));
        if (novo != hover) { hover = novo; InvalidateRect(h, NULL, FALSE); }
        TRACKMOUSEEVENT t = { sizeof(t), TME_LEAVE, h, 0 };
        TrackMouseEvent(&t);
        return 0;
    }
    case WM_MOUSELEAVE:
        if (hover != -1) { hover = -1; InvalidateRect(h, NULL, FALSE); }
        return 0;
    case WM_SETCURSOR:
        if (LOWORD(l) == HTCLIENT) {
            SetCursor(LoadCursor(NULL, hover >= 0 ? IDC_HAND : IDC_ARROW));
            return TRUE;
        }
        break;
    case WM_LBUTTONUP: {
        int id = alvo_em((short)LOWORD(l), (short)HIWORD(l));
        foco = -1;
        if (id >= 0) clicar(id);
        return 0;
    }
    case WM_KEYDOWN:
        if (w == VK_TAB && !g_ocupado) {             // Tab anda pelos controles; Espaço ou Enter aciona
            int passo_tab = GetKeyState(VK_SHIFT) < 0 ? A_JAN_MIN - 1 : 1;
            if (foco < 0 && passo_tab != 1) foco = 0;
            for (int i = 0; i < A_JAN_MIN; i++) {
                foco = (foco + passo_tab) % A_JAN_MIN;
                if (alvo_ativo[foco]) break;
            }
            InvalidateRect(h, NULL, FALSE);
        } else if ((w == VK_SPACE || w == VK_RETURN) && foco >= 0 && alvo_ativo[foco]) clicar(foco);
        else if (w == VK_RETURN && !g_ocupado) clicar(g_fim ? (g_abrir ? A_FECHAR : A_ABRIR_ORION) : A_INSTALAR);
        else if (w == VK_ESCAPE && !g_ocupado) DestroyWindow(h);
        return 0;
    case WM_CLOSE:
        if (g_ocupado) return 0;                     // não fecha no meio da instalação
        break;
    case WM_DESTROY:
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(h, m, w, l);
}

static void carregar_banner(HINSTANCE hi) {
    HRSRC r = FindResourceW(hi, MAKEINTRESOURCEW(2), (LPCWSTR)RT_RCDATA);
    if (!r) return;
    HGLOBAL hg = LoadResource(hi, r);
    void *dados = hg ? LockResource(hg) : NULL;
    DWORD tam = SizeofResource(hi, r);
    if (!dados || !tam) return;
    bannerStream = SHCreateMemStream((const BYTE *)dados, tam);   // fica vivo enquanto a imagem existir
    if (bannerStream) GdipCreateBitmapFromStream(bannerStream, &banner);
}

static void carregar_fonte(HINSTANCE hi) {            // vale só para este programa, nada é instalado no Windows
    HRSRC r = FindResourceW(hi, MAKEINTRESOURCEW(3), (LPCWSTR)RT_RCDATA);
    HGLOBAL hg = r ? LoadResource(hi, r) : NULL;
    DWORD n = 0;
    if (hg) AddFontMemResourceEx(LockResource(hg), SizeofResource(hi, r), NULL, &n);
}

static void barra_escura(HWND h) {
    typedef HRESULT (WINAPI *DwmSet)(HWND, DWORD, LPCVOID, DWORD);
    HMODULE d = LoadLibraryW(L"dwmapi.dll");
    if (!d) return;
    DwmSet f = (DwmSet)(void *)GetProcAddress(d, "DwmSetWindowAttribute");
    if (f) {
        BOOL sim = TRUE;
        f(h, 20, &sim, sizeof(sim));                           // barra de título escura
        COLORREF cor = RGB((C_LATERAL >> 16) & 255, (C_LATERAL >> 8) & 255, C_LATERAL & 255);
        f(h, 35, &cor, sizeof(cor));                           // cor da barra (Windows 11)
    }
}

int WINAPI wWinMain(HINSTANCE hi, HINSTANCE hp, PWSTR cmd, int show) {
    CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    if (!separar_teste()) return 3;                   // sem a separação, o teste mexeria no Windows de verdade
    INITCOMMONCONTROLSEX icc = { sizeof(icc), ICC_STANDARD_CLASSES };
    InitCommonControlsEx(&icc);

    wchar_t eu[MAX_PATH];
    GetModuleFileNameW(NULL, eu, MAX_PATH);
    wchar_t *nome = wcsrchr(eu, L'\\');
    nome = nome ? nome + 1 : eu;
    if (wcsstr(cmd, L"/desinstalar") || _wcsnicmp(nome, L"Desinstalar", 11) == 0) return desinstalar();

    if (!ler_pacote()) {
        MessageBoxW(NULL, L"Este instalador est\u00e1 incompleto ou corrompido. Baixe de novo.", PRODUTO, MB_ICONERROR);
        return 1;
    }

    GdiplusStartupInput gin = { 1, NULL, FALSE, FALSE };
    GdiplusStartup(&gdiToken, &gin, NULL);
    if (GdipCreateFontFamilyFromName(L"Segoe UI", NULL, &famTexto) != Ok) GdipGetGenericFontFamilySansSerif(&famTexto);
    if (GdipCreateFontFamilyFromName(L"Segoe UI Semibold", NULL, &famTitulo) != Ok) famTitulo = famTexto;
    carregar_banner(hi);
    carregar_fonte(hi);

    HDC tela = GetDC(NULL);
    dpi = GetDeviceCaps(tela, LOGPIXELSY);
    ReleaseDC(NULL, tela);

    atualizacao = pasta_do_programa(SO_VIEWER, g_pasta);
    wchar_t velhos[MAX_VELHOS][MAX_PATH * 2], outro[MAX_PATH * 2];
    int temPlugin = plugins_antigos(SO_VIEWER ? NULL : g_pasta, velhos);
    if (SO_VIEWER) {
        if (temPlugin) wcscpy(g_python, L"O plugin antigo vai ser trocado por este app. O \"Abrir com\" continua como voc\u00ea deixou.");
    } else {
        g_viewer = temPlugin || pasta_do_programa(1, outro);   // quem já usa o Viewer começa com a caixinha ligada
        wchar_t inicio[MAX_PATH * 2];
        const wchar_t *nomes[2] = { ATALHO_INICIO L".lnk", ANTIGO_INICIO L".lnk" };
        for (int i = 0; i < 2; i++) {
            caminho_conhecido(&FOLDERID_Startup, nomes[i], inicio);
            if (inicio[0] && existe_arquivo(inicio)) g_inicio = 1;     // mantém o que já era
        }
        atualizar_status_python();
    }

    WNDCLASSW wc = { 0 };
    wc.lpfnWndProc = proc;
    wc.hInstance = hi;
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.hbrBackground = NULL;
    wc.hIcon = LoadIconW(hi, MAKEINTRESOURCEW(1));
    wc.lpszClassName = L"OrionInstalador";
    RegisterClassW(&wc);

    RECT r = { 0, 0, S(LARG), S(ALT) };
    DWORD estilo = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    AdjustWindowRect(&r, estilo, FALSE);
    int lw = r.right - r.left, lh = r.bottom;      // sem a barra de título em cima (WM_NCCALCSIZE)
    hJan = CreateWindowExW(0, wc.lpszClassName, atualizacao ? L"Atualizar " PRODUTO : L"Instalar " PRODUTO, estilo,
                           (GetSystemMetrics(SM_CXSCREEN) - lw) / 2, (GetSystemMetrics(SM_CYSCREEN) - lh) / 3,
                           lw, lh, NULL, NULL, hi, NULL);
    barra_escura(hJan);
    SetWindowPos(hJan, NULL, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
    ShowWindow(hJan, SW_SHOWNORMAL);
    UpdateWindow(hJan);
    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if (banner) GdipDisposeImage((GpImage *)banner);
    if (bannerStream) bannerStream->lpVtbl->Release(bannerStream);
    GdiplusShutdown(gdiToken);
    CoUninitialize();
    return 0;
}
