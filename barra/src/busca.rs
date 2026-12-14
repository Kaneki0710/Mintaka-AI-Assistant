//! Pesquisa do Iniciar: compara nomes (sem acento, em qualquer ordem, com pequenos erros), guarda na memória
//! o índice de arquivos e pastas e lembra o que você mais abre. Tudo fica só neste PC: nada daqui vai para log.
//! Ler as pastas e procurar são feitos em threads de fundo; a janela recebe um aviso quando tem novidade.
use std::collections::{HashMap, HashSet};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Arquivos achados no máximo por pesquisa (os melhores) e itens no máximo no índice.
const MAX_ACHADOS: usize = 100;
const MAX_ITENS: usize = 300_000;
const MAX_USOS: usize = 300;

/// O que as Configurações mandam.
#[derive(Clone, PartialEq, Default)]
pub struct Opcoes {
    pub arquivos: bool,
    pub pastas: Vec<String>, // caminho normal ou "shell:Desktop", "shell:Personal"...
    pub niveis: u32,         // 0 = só a pasta; 1 a 3 = entra nas subpastas
    pub aprender: bool,
    pub arq_usos: PathBuf,
}

// ------------------------------------------------------------------ comparar nomes
fn letra(c: char) -> Option<char> {
    Some(match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        '\u{300}'..='\u{36f}' | '™' | '®' | '©' | '\'' | '’' => return None, // acento solto, marcas
        c if c.is_alphanumeric() => c,
        _ => ' ',
    })
}

fn normalizar_em(t: &str, s: &mut String) {
    let ini = s.len();
    for c in t.chars().flat_map(char::to_lowercase) {
        match letra(c) {
            Some(' ') => {
                if s.len() > ini && !s.ends_with(' ') {
                    s.push(' ');
                }
            }
            Some(c) => s.push(c),
            None => {}
        }
    }
    if s.len() > ini && s.ends_with(' ') {
        s.pop();
    }
}

/// Minúsculas, sem acento, e tudo que não é letra ou número vira um espaço.
pub fn normalizar(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    normalizar_em(t, &mut s);
    s
}

pub struct Consulta {
    texto: String,
    palavras: Vec<String>,
    junto: String,
}

impl Consulta {
    pub fn nova(t: &str) -> Self {
        let texto = normalizar(t);
        Consulta { palavras: texto.split(' ').filter(|p| !p.is_empty()).map(String::from).collect(), junto: texto.replace(' ', ""), texto }
    }
}

/// `junto` aparece na chave sem contar os espaços ("hw monitor" acha "hwmonitor" e "wifi" acha "wi fi").
fn contem_junto(chave: &str, junto: &str) -> bool {
    let (k, j) = (chave.as_bytes(), junto.as_bytes());
    (0..k.len()).any(|i| {
        // só a partir do começo de uma palavra
        k[i] == j[0] && (i == 0 || k[i - 1] == b' ') && {
            let mut r = k[i..].iter().filter(|b| **b != b' ');
            j.iter().all(|b| r.next() == Some(b))
        }
    })
}

/// Erros de digitação entre a palavra e o começo da outra (troca, falta, sobra ou letras invertidas).
fn erros(palavra: &str, outra: &str, limite: usize) -> Option<usize> {
    let (a, b) = (palavra.as_bytes(), outra.as_bytes());
    if a.len() > 32 || b.len() + limite < a.len() {
        return None;
    }
    let b = &b[..b.len().min(a.len() + limite)];
    let (mut ante, mut ant, mut at) = ([0usize; 40], [0usize; 40], [0usize; 40]);
    for (j, v) in ant.iter_mut().enumerate().take(b.len() + 1) {
        *v = j;
    }
    for i in 1..=a.len() {
        at[0] = i;
        let mut menor = i;
        for j in 1..=b.len() {
            let mut v = (ant[j - 1] + (a[i - 1] != b[j - 1]) as usize).min(ant[j] + 1).min(at[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(ante[j - 2] + 1);
            }
            at[j] = v;
            menor = menor.min(v);
        }
        if menor > limite {
            return None;
        }
        ante = ant;
        ant = at;
    }
    ant[..=b.len()].iter().copied().min().filter(|e| *e <= limite)
}

/// Quanto o nome combina com a pesquisa (menor = melhor). None = não combina.
/// `extra` = outras palavras que também servem (nome em inglês, nome do .exe...).
pub fn pontuar(q: &Consulta, chave: &str, extra: &str, com_erro: bool) -> Option<i32> {
    if q.junto.is_empty() {
        return None;
    }
    let tamanho = (chave.len() / 12).min(4) as i32;
    if let Some(resto) = chave.strip_prefix(q.texto.as_str()) {
        return Some(if resto.is_empty() { 0 } else if resto.starts_with(' ') { 2 + tamanho } else { 4 + tamanho });
    }
    // o outro nome combina inteiro ("notepad" = Bloco de Notas): vale quase igual ao nome
    if extra.split(' ').any(|t| t == q.texto) || extra.starts_with(&q.texto) {
        return Some(6 + tamanho);
    }
    let mut errou = false;
    let soma: Option<i32> = q.palavras.iter().map(|p| {
        let comeco = chave.split(' ').filter_map(|t| t.strip_prefix(p.as_str())).map(|r| !r.is_empty() as i32).min();
        if comeco.is_some() {
            return comeco;
        }
        if chave.contains(p.as_str()) {
            return Some(6);
        }
        if extra.split(' ').any(|t| t.starts_with(p.as_str())) {
            return Some(7);
        }
        if !com_erro || p.len() < 4 {
            return None;
        }
        // palavra curta precisa começar com a mesma letra (senão acha coisa demais)
        let e = chave.split(' ').chain(extra.split(' '))
            .filter(|t| p.len() > 5 || t.as_bytes().first() == p.as_bytes().first())
            .filter_map(|t| erros(p, t, if p.len() >= 7 { 2 } else { 1 })).min()?;
        errou = true;
        Some(8 * e as i32)
    }).sum();
    if let Some(soma) = soma {
        return Some(if errou { 40 } else { 8 } + soma + tamanho);
    }
    if q.junto.len() >= 3 && (contem_junto(chave, &q.junto) || contem_junto(extra, &q.junto)) {
        return Some(12 + tamanho);
    }
    // iniciais: "vsc" = Visual Studio Code
    if q.palavras.len() == 1 && q.junto.len() >= 2 {
        let mut ini = chave.split(' ').filter_map(|t| t.bytes().next());
        if q.junto.bytes().all(|b| ini.next() == Some(b)) {
            return Some(14 + tamanho);
        }
    }
    None
}

// ------------------------------------------------------------------ o que você mais abre
type Usos = HashMap<String, (u32, u64)>; // caminho -> (vezes, última vez em segundos)
static USOS: Mutex<Option<Usos>> = Mutex::new(None);

fn agora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Lê os usos guardados (na thread de fundo). Com a opção desligada, apaga o que tinha.
fn cuidar_usos(op: &Opcoes) {
    let Ok(mut g) = USOS.lock() else { return };
    if !op.aprender {
        *g = None;
        let _ = std::fs::remove_file(&op.arq_usos);
    } else if g.is_none() {
        *g = Some(std::fs::read_to_string(&op.arq_usos).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default());
    }
}

pub fn lembrar_uso(op: &Opcoes, caminho: &str) {
    if !op.aprender {
        return;
    }
    let (op, chave) = (op.clone(), caminho.to_lowercase());
    std::thread::spawn(move || {
        cuidar_usos(&op);
        let Ok(mut g) = USOS.lock() else { return };
        let Some(u) = g.as_mut() else { return };
        let e = u.entry(chave).or_insert((0, 0));
        *e = (e.0.saturating_add(1), agora());
        if u.len() > MAX_USOS {
            if let Some(velho) = u.iter().min_by_key(|(_, v)| v.1).map(|(k, _)| k.clone()) {
                u.remove(&velho);
            }
        }
        if let Ok(t) = serde_json::to_string(u) {
            let _ = std::fs::write(&op.arq_usos, t);
        }
    });
}

/// Pontos que o uso desconta: mais vezes e mais recente = mais para cima.
fn desconto((vezes, quando): (u32, u64), agora: u64) -> i32 {
    let peso = match agora.saturating_sub(quando) / 86400 { 0..=3 => 1.0, 4..=14 => 0.75, 15..=60 => 0.5, _ => 0.25 };
    (((1.0 + vezes as f32).ln() * 5.0).min(14.0) * peso).round() as i32
}

/// Desconta os usos da pontuação de cada item.
pub fn descontar_usos<T>(itens: &mut [(i32, T)], caminho: impl Fn(&T) -> String) {
    let Ok(g) = USOS.lock() else { return };
    let Some(u) = g.as_ref().filter(|u| !u.is_empty()) else { return };
    let t = agora();
    for (p, it) in itens {
        if let Some(v) = u.get(&caminho(it).to_lowercase()) {
            *p -= desconto(*v, t);
        }
    }
}

// ------------------------------------------------------------------ índice de arquivos
struct Arq {
    ini: u32, // onde o nome começa em `textos` (a chave vem logo depois)
    nome: u16,
    chave: u16,
    pasta: u32,
    dias: u32, // dia da última mudança (desde 1970)
    dir: bool,
}

#[derive(Default)]
pub struct Indice {
    textos: String, // nomes e chaves num bloco só: pouca memória e procura rápida
    pastas: Vec<String>,
    itens: Vec<Arq>,
    /// atalhos achados no caminho (viram apps)
    pub atalhos: Vec<PathBuf>,
}

pub struct Achado {
    pub nome: String,
    pub caminho: String, // pasta termina com "\"
    pub pasta: String,   // nome da pasta onde está
    pub pontos: i32,
}

static INDICE: Mutex<Option<Arc<Indice>>> = Mutex::new(None);

fn pular_pasta(nome: &str) -> bool {
    nome.starts_with(['.', '$']) || ["node_modules", "__pycache__", "venv", "site-packages"].iter().any(|p| nome.eq_ignore_ascii_case(p))
}

fn e_atalho(nome: &str) -> bool {
    let ext = nome.rsplit('.').next().unwrap_or("");
    ["lnk", "url", "appref-ms"].iter().any(|e| ext.eq_ignore_ascii_case(e))
}

impl Indice {
    pub fn novo(raizes: &[PathBuf], niveis: u32) -> Indice {
        let mut ix = Indice::default();
        let mut vistas = HashSet::new();
        // a pasta de dentro primeiro: ela entra com todos os níveis dela, e a de fora não repete
        let mut raizes: Vec<&PathBuf> = raizes.iter().collect();
        raizes.sort_by_key(|r| std::cmp::Reverse(r.components().count()));
        for r in raizes {
            ix.varrer(r, niveis, &mut vistas);
        }
        ix.textos.shrink_to_fit();
        ix.itens.shrink_to_fit();
        ix
    }

    fn varrer(&mut self, pasta: &Path, niveis: u32, vistas: &mut HashSet<String>) {
        let mostra = pasta.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_string();
        if self.itens.len() >= MAX_ITENS || !vistas.insert(mostra.to_lowercase()) {
            return;
        }
        // "D:" sozinho seria a pasta atual do disco D
        let Ok(lista) = std::fs::read_dir(format!("{mostra}\\")) else { return };
        let np = self.pastas.len() as u32;
        self.pastas.push(mostra);
        for e in lista.flatten() {
            let (Ok(m), Ok(tipo), nome) = (e.metadata(), e.file_type(), e.file_name()) else { continue };
            let Some(nome) = nome.to_str() else { continue };
            // escondido, do sistema, temporário do Office ou ligação para outra pasta
            if m.file_attributes() & 0x6 != 0 || nome.starts_with("~$") || tipo.is_symlink() || (tipo.is_dir() && pular_pasta(nome)) {
                continue;
            }
            if !tipo.is_dir() && e_atalho(nome) {
                self.atalhos.push(e.path());
                continue;
            }
            if self.itens.len() >= MAX_ITENS {
                return;
            }
            let ini = self.textos.len();
            self.textos.push_str(nome);
            normalizar_em(nome, &mut self.textos);
            let dias = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() / 86400).unwrap_or(0) as u32;
            self.itens.push(Arq { ini: ini as u32, nome: nome.len() as u16, chave: (self.textos.len() - ini - nome.len()) as u16, pasta: np, dias, dir: tipo.is_dir() });
            if tipo.is_dir() && niveis > 0 {
                self.varrer(&e.path(), niveis - 1, vistas);
            }
        }
    }

    fn nome(&self, a: &Arq) -> &str {
        &self.textos[a.ini as usize..a.ini as usize + a.nome as usize]
    }

    fn caminho(&self, a: &Arq) -> String {
        format!("{}\\{}{}", self.pastas[a.pasta as usize], self.nome(a), if a.dir { "\\" } else { "" })
    }

    /// Os melhores arquivos e pastas. `tolerar` = se não achar quase nada, aceita erro de digitação.
    pub fn procurar(&self, q: &Consulta, tolerar: bool) -> Vec<Achado> {
        let hoje = (agora() / 86400) as u32;
        let passar = |erro: bool| -> Vec<(i32, &Arq)> {
            self.itens.iter().filter_map(|a| {
                let c = a.ini as usize + a.nome as usize;
                let p = pontuar(q, &self.textos[c..c + a.chave as usize], "", erro)?;
                // apps com o mesmo acerto vêm antes; arquivo mexido há pouco sobe um pouco
                let novo = match hoje.saturating_sub(a.dias) { 0..=1 => 4, 2..=7 => 3, 8..=31 => 2, 32..=180 => 1, _ => 0 };
                Some((p + ARQUIVO - novo, a))
            }).collect()
        };
        let mut v = passar(false);
        if tolerar && v.len() < 3 {
            v = passar(true);
        }
        descontar_usos(&mut v, |a| self.caminho(a));
        v.sort_by(|(p, a), (r, b)| p.cmp(r).then(b.dias.cmp(&a.dias)).then_with(|| self.nome(a).cmp(self.nome(b))));
        v.truncate(MAX_ACHADOS);
        v.into_iter().map(|(pontos, a)| {
            let onde = &self.pastas[a.pasta as usize];
            Achado { nome: self.nome(a).to_string(), caminho: self.caminho(a), pasta: onde.rsplit('\\').next().unwrap_or(onde).to_string(), pontos }
        }).collect()
    }
}

/// Um arquivo fica este tanto abaixo de um app que combina igual.
pub const ARQUIVO: i32 = 8;

/// Monta o índice de novo (chamar numa thread de fundo). Devolve os atalhos achados.
pub fn indexar(op: &Opcoes) -> Vec<PathBuf> {
    cuidar_usos(op);
    let novo = op.arquivos.then(|| {
        let raizes: Vec<PathBuf> = op.pastas.iter().filter_map(|p| crate::shell::caminho_real(p)).collect();
        Indice::novo(&raizes, op.niveis)
    });
    let atalhos = novo.as_ref().map(|i| i.atalhos.clone()).unwrap_or_default();
    if let Ok(mut g) = INDICE.lock() {
        *g = novo.map(Arc::new);
    }
    atalhos
}

// ------------------------------------------------------------------ procurar em segundo plano
struct Pedido {
    texto: String,
    tolerar: bool,
    hwnd: isize,
    msg: u32,
}

static FILA: Mutex<Option<Sender<Pedido>>> = Mutex::new(None);
static RESPOSTA: Mutex<Option<(String, Vec<Achado>)>> = Mutex::new(None);

/// Procura arquivos sem travar a janela: quando terminar, `msg` chega nela e `resposta()` tem o resultado.
pub fn pedir(texto: &str, tolerar: bool, hwnd: isize, msg: u32) {
    let Ok(mut g) = FILA.lock() else { return };
    let envio = g.get_or_insert_with(|| {
        let (tx, rx) = channel::<Pedido>();
        std::thread::spawn(move || while let Ok(mut p) = rx.recv() {
            while let Ok(novo) = rx.try_recv() {
                p = novo; // digitou mais: só a última importa
            }
            let ix = INDICE.lock().ok().and_then(|g| g.clone());
            let achados = ix.map(|ix| ix.procurar(&Consulta::nova(&p.texto), p.tolerar)).unwrap_or_default();
            if let Ok(mut r) = RESPOSTA.lock() {
                *r = Some((p.texto, achados));
            }
            unsafe { PostMessageW(p.hwnd, p.msg, 0, 0) };
        });
        tx
    });
    let _ = envio.send(Pedido { texto: texto.into(), tolerar, hwnd, msg });
}

/// (texto procurado, achados) da última procura.
pub fn resposta() -> Option<(String, Vec<Achado>)> {
    RESPOSTA.lock().ok().and_then(|mut g| g.take())
}

// ------------------------------------------------------------------ ícones em segundo plano
static FILA_ICONES: Mutex<Option<Sender<(String, String)>>> = Mutex::new(None);
static PEDIDOS: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// Janela do Iniciar (0 = fechado): recebe os avisos de lista e ícone prontos.
pub static JANELA: AtomicIsize = AtomicIsize::new(0);

/// Pede o ícone `chave` (lido de `caminho`); `carregar` roda na thread de fundo e guarda o resultado.
pub fn pedir_icone(chave: &str, caminho: &str, msg: u32, carregar: fn(&str, &str)) {
    let Ok(mut p) = PEDIDOS.lock() else { return };
    if !p.get_or_insert_with(HashSet::new).insert(chave.to_string()) {
        return;
    }
    drop(p);
    let Ok(mut g) = FILA_ICONES.lock() else { return };
    let envio = g.get_or_insert_with(|| {
        let (tx, rx) = channel::<(String, String)>();
        std::thread::spawn(move || {
            crate::sistema::iniciar_com();
            while let Ok((chave, caminho)) = rx.recv() {
                carregar(&chave, &caminho);
                if let Ok(mut p) = PEDIDOS.lock() {
                    p.get_or_insert_with(HashSet::new).remove(&chave);
                }
                let h = JANELA.load(Ordering::SeqCst);
                if h != 0 {
                    unsafe { PostMessageW(h, msg, 0, 0) };
                }
            }
        });
        tx
    });
    let _ = envio.send((chave.into(), caminho.into()));
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::Instant;

    fn p(q: &str, nome: &str) -> Option<i32> {
        pontuar(&Consulta::nova(q), &normalizar(nome), "", true)
    }

    #[test]
    fn combina_nomes() {
        assert_eq!(normalizar("  Relatório_Finançeiro (2).PDF "), "relatorio financeiro 2 pdf");
        assert_eq!(normalizar("Marvel's Spider-Man™"), "marvels spider man");
        assert!(p("relatorio", "Relatório Final.docx").is_some());
        assert!(p("final relatorio", "Relatório Final.docx").is_some()); // outra ordem
        assert!(p("orio fin", "Relatório Final.docx").is_some()); // pedaço do nome
        assert!(p("vsc", "Visual Studio Code").is_some());
        assert!(p("hw monitor", "HWMonitor").is_some() && p("wifi", "Wi-Fi").is_some());
        assert!(p("spofity", "Spotify").is_some() && p("calculadra", "Calculadora").is_some()); // digitou errado
        assert!(p("relatorio vendas", "Relatório Final.docx").is_none());
        assert!(p("steam", "Discord").is_none() && p("", "Discord").is_none() && p("™", "Discord").is_none());
        assert!(pontuar(&Consulta::nova("spofity"), "spotify", "", false).is_none());
    }

    #[test]
    fn ordena_do_melhor_para_o_pior() {
        let (a, b, c, d, e) = (p("steam", "Steam"), p("steam", "Steam Link"), p("steam", "Jogos da Steam"), p("steam", "MeuSteamzinho"), p("staem", "Steam"));
        assert!(a < b && b < c && c < d && d < e, "{a:?} {b:?} {c:?} {d:?} {e:?}");
        assert!(desconto((10, 1000), 1000) > desconto((1, 1000), 1000));
        assert!(desconto((5, 0), 86400) > desconto((5, 0), 86400 * 90));
    }

    #[test]
    fn lembra_o_que_abriu() {
        let arq = std::env::temp_dir().join(format!("orion_usos_{}.json", std::process::id()));
        let mut op = Opcoes { aprender: true, arq_usos: arq.clone(), ..Default::default() };
        lembrar_uso(&op, "D:\\Teste\\Nota.txt");
        for _ in 0..100 {
            if arq.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut v = vec![(10, "d:\\teste\\nota.TXT"), (10, "outro")];
        descontar_usos(&mut v, |c| c.to_string());
        assert!(v[0].0 < 10 && v[1].0 == 10, "{v:?}");
        // desligou: esquece e apaga o arquivo
        op.aprender = false;
        cuidar_usos(&op);
        assert!(!arq.exists());
    }

    #[test]
    fn niveis_de_subpasta() {
        let base = std::env::temp_dir().join(format!("orion_busca_{}", std::process::id()));
        for (pasta, arq) in [("", "Orçamento 2026.xlsx"), ("a", "nota um.txt"), ("a\\b", "nota dois.txt"), ("a\\b\\c", "nota tres.txt"),
                             ("a\\b\\c\\d", "nota quatro.txt"), ("node_modules", "nota lixo.js"), (".git", "nota git"), ("", "Jogo.lnk")] {
            std::fs::create_dir_all(base.join(pasta)).unwrap();
            std::fs::write(base.join(pasta).join(arq), "x").unwrap();
        }
        for (niveis, notas) in [(0, 0), (1, 1), (2, 2), (3, 3)] {
            let ix = Indice::novo(&[base.clone()], niveis);
            assert_eq!(ix.procurar(&Consulta::nova("nota"), false).len(), notas, "niveis {niveis}");
            assert_eq!(ix.atalhos.len(), 1);
        }
        let ix = Indice::novo(&[base.clone()], 3);
        let v = ix.procurar(&Consulta::nova("2026 orcamento"), false);
        assert_eq!((v.len(), v[0].nome.as_str()), (1, "Orçamento 2026.xlsx"));
        assert!(Path::new(&v[0].caminho).exists());
        assert_eq!(ix.procurar(&Consulta::nova("orcamemto"), true).len(), 1); // erro de digitação
        assert!(ix.procurar(&Consulta::nova("orcamemto"), false).is_empty());
        // pasta dentro da outra: entra com os níveis dela, sem repetir nada
        let ix = Indice::novo(&[base.clone(), base.join("a\\b")], 2);
        assert_eq!(ix.procurar(&Consulta::nova("nota"), false).len(), 4);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Medição: cargo test --release medir_busca -- --ignored --nocapture  (pastas em ORION_PASTAS, separadas por ;)
    #[test]
    #[ignore]
    fn medir_busca() {
        let pastas: Vec<PathBuf> = std::env::var("ORION_PASTAS").unwrap().split(';').map(PathBuf::from).collect();
        for _ in 0..2 {
            let t = Instant::now();
            let ix = Indice::novo(&pastas, 3);
            let tempo = t.elapsed();
            let kb = (ix.textos.capacity() + ix.itens.capacity() * std::mem::size_of::<Arq>() + ix.pastas.iter().map(|p| p.capacity() + 24).sum::<usize>()) / 1024;
            println!("indice: {} itens, {} pastas, {kb} KB, {tempo:?}", ix.itens.len(), ix.pastas.len());
            for q in ["a", "nota", "relatorio final", "zzqqxxyy"] {
                let t = Instant::now();
                let n = ix.procurar(&Consulta::nova(q), true).len();
                println!("  {q:?}: {n} em {:?}", t.elapsed());
            }
        }
    }
}
