//! Áreas de trabalho virtuais do Windows (faixa de cima do Win+Tab): listar, criar, trocar, fechar e mover janelas.
//! Tudo aqui conversa com o Explorer, então roda fora da thread da barra: se ele demorar, a barra não trava.
use super::*;
use windows::core::{Interface, IUnknown, GUID};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IServiceProvider, CLSCTX_ALL, CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};

pub(crate) const WM_AREAS: u32 = WM_APP + 10;

#[derive(Clone)]
pub(crate) struct Area {
    pub id: GUID,
    pub nome: String,
    pub atual: bool,
    pub janelas: Vec<isize>, // a da frente primeiro
}

pub(crate) enum Acao {
    Criar,
    Ir(GUID),
    Fechar(GUID),
    Mover(isize, Option<GUID>), // None = para uma área nova
}

pub(crate) static ULTIMAS: std::sync::Mutex<Vec<Area>> = std::sync::Mutex::new(Vec::new());
/// Este Windows deixa mover janelas de outros programas (o 10 deixa; no 11 a porta muda a cada versão).
pub(crate) static PODE_MOVER: AtomicBool = AtomicBool::new(false);

const RAIZ: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer";

fn registro(chave: &str, valor: &str) -> Vec<u8> {
    use windows_sys::Win32::System::Registry::*;
    let (k, v, mut t) = (w(&format!("{RAIZ}\\{chave}")), w(valor), 0u32);
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_ANY, std::ptr::null_mut(), std::ptr::null_mut(), &mut t) != 0 {
            return vec![];
        }
        let mut b = vec![0u8; t as usize];
        if RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_ANY, std::ptr::null_mut(), b.as_mut_ptr() as *mut c_void, &mut t) != 0 {
            return vec![];
        }
        b.truncate(t as usize);
        b
    }
}

/// O registro guarda as identidades coladas uma na outra, 16 bytes cada.
fn guids(b: &[u8]) -> Vec<GUID> {
    b.chunks_exact(16).map(|c| GUID {
        data1: u32::from_le_bytes([c[0], c[1], c[2], c[3]]),
        data2: u16::from_le_bytes([c[4], c[5]]),
        data3: u16::from_le_bytes([c[6], c[7]]),
        data4: [c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]],
    }).collect()
}

fn ler() -> Vec<Area> {
    let ids = guids(&registro("VirtualDesktops", "VirtualDesktopIDs"));
    let mut sessao = 0;
    unsafe { windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(GetCurrentProcessId(), &mut sessao) };
    let atual = guids(&registro(&format!("SessionInfo\\{sessao}\\VirtualDesktops"), "CurrentVirtualDesktop")).first().copied()
        .or_else(|| guids(&registro("VirtualDesktops", "CurrentVirtualDesktop")).first().copied());
    let mut v: Vec<Area> = ids.iter().enumerate().map(|(i, id)| {
        let b = registro(&format!("VirtualDesktops\\Desktops\\{{{id:?}}}"), "Name");
        let nome = String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>());
        Area { id: *id, nome: if nome.is_empty() { format!("Área de trabalho {}", i + 1) } else { nome }, atual: Some(*id) == atual, janelas: vec![] }
    }).collect();
    if v.is_empty() {
        // nunca criou outra: o Windows nem anota a única que existe
        v.push(Area { id: GUID::zeroed(), nome: "Área de trabalho 1".into(), atual: true, janelas: vec![] });
    }
    if !v.iter().any(|a| a.atual) {
        v[0].atual = true;
    }
    let ger: Option<IVirtualDesktopManager> = unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL).ok() };
    for h in janelas_de_todas() {
        let id = ger.as_ref().and_then(|g| unsafe { g.GetWindowDesktopId(windows::Win32::Foundation::HWND(h as _)).ok() });
        let i = if v.len() == 1 { Some(0) } else { v.iter().position(|a| Some(a.id) == id) };
        // escondida na área atual = app da Store dormindo, não é uma janela aberta
        if let Some(i) = i.filter(|&i| !v[i].atual || !camuflada(h)) {
            v[i].janelas.push(h);
        }
    }
    v
}

/// Função número `n` da tabela de um objeto COM.
unsafe fn metodo(o: &IUnknown, n: usize) -> *const c_void {
    *(*(o.as_raw() as *const *const *const c_void)).add(n)
}

type P = *mut c_void;

/// Gerente interno das áreas no Windows 10. Outra versão do Windows não responde por este nome, e aí valem os atalhos do teclado.
struct Interno {
    casca: IServiceProvider,
    ger: IUnknown,
}

impl Interno {
    fn novo() -> Option<Interno> {
        const CASCA: GUID = GUID::from_u128(0xC2F03A33_21F5_47FA_B4BB_156362A2F239);
        unsafe {
            let casca: IServiceProvider = CoCreateInstance(&CASCA, None, CLSCTX_LOCAL_SERVER).ok()?;
            let ger = Self::servico(&casca, GUID::from_u128(0xC5E0CDCA_7B6E_41B2_9FC4_D93975CC467B), GUID::from_u128(0xF31574D6_B682_4CDC_BD56_1827860ABEC6))?;
            Some(Interno { casca, ger })
        }
    }

    unsafe fn servico(casca: &IServiceProvider, serv: GUID, iid: GUID) -> Option<IUnknown> {
        let mut p: P = std::ptr::null_mut();
        let ok = (Interface::vtable(casca).QueryService)(casca.as_raw(), &serv, &iid, &mut p).is_ok();
        (ok && !p.is_null()).then(|| IUnknown::from_raw(p))
    }

    unsafe fn achar(&self, id: &GUID) -> Option<IUnknown> {
        let f: unsafe extern "system" fn(P, *const GUID, *mut P) -> i32 = std::mem::transmute(metodo(&self.ger, 12));
        let mut p: P = std::ptr::null_mut();
        (f(self.ger.as_raw(), id, &mut p) >= 0 && !p.is_null()).then(|| IUnknown::from_raw(p))
    }

    unsafe fn criar(&self) -> Option<IUnknown> {
        let f: unsafe extern "system" fn(P, *mut P) -> i32 = std::mem::transmute(metodo(&self.ger, 10));
        let mut p: P = std::ptr::null_mut();
        (f(self.ger.as_raw(), &mut p) >= 0 && !p.is_null()).then(|| IUnknown::from_raw(p))
    }

    unsafe fn ir(&self, a: &IUnknown) -> bool {
        let f: unsafe extern "system" fn(P, P) -> i32 = std::mem::transmute(metodo(&self.ger, 9));
        f(self.ger.as_raw(), a.as_raw()) >= 0
    }

    /// As janelas da área fechada vão para `outra`.
    unsafe fn fechar(&self, a: &IUnknown, outra: &IUnknown) -> bool {
        let f: unsafe extern "system" fn(P, P, P) -> i32 = std::mem::transmute(metodo(&self.ger, 11));
        f(self.ger.as_raw(), a.as_raw(), outra.as_raw()) >= 0
    }

    unsafe fn mover(&self, h: isize, a: &IUnknown) -> bool {
        const VISTAS: GUID = GUID::from_u128(0x1841C6D7_4F9D_42C0_AF41_8747538F10E5);
        let Some(vistas) = Self::servico(&self.casca, VISTAS, VISTAS) else { return false };
        let f: unsafe extern "system" fn(P, isize, *mut P) -> i32 = std::mem::transmute(metodo(&vistas, 6));
        let mut p: P = std::ptr::null_mut();
        if f(vistas.as_raw(), h, &mut p) < 0 || p.is_null() {
            return false;
        }
        let vista = IUnknown::from_raw(p);
        let f: unsafe extern "system" fn(P, P, P) -> i32 = std::mem::transmute(metodo(&self.ger, 4));
        f(self.ger.as_raw(), vista.as_raw(), a.as_raw()) >= 0
    }
}

/// Mesma coisa pelos atalhos do próprio Windows (Ctrl+Win+D, F4 e setas).
fn por_teclado(a: &Acao) {
    let atalho = |t: u16| {
        apertar(&[VK_CONTROL, VK_LWIN, t]);
        std::thread::sleep(std::time::Duration::from_millis(250));
    };
    let ir = |id: &GUID| {
        let v = ler();
        if let (Some(de), Some(para)) = (v.iter().position(|x| x.atual), v.iter().position(|x| x.id == *id)) {
            for _ in 0..de.abs_diff(para) {
                atalho(if para > de { VK_RIGHT } else { VK_LEFT });
            }
        }
    };
    match a {
        Acao::Criar => atalho(b'D' as u16),
        Acao::Ir(id) => ir(id),
        Acao::Fechar(id) => {
            ir(id);
            atalho(VK_F4);
        }
        Acao::Mover(..) => {}
    }
}

fn fazer(a: &Acao) {
    let feito = Interno::novo().map(|i| unsafe {
        match a {
            Acao::Criar => i.criar().is_some(),
            Acao::Ir(id) => i.achar(id).map(|d| i.ir(&d)).unwrap_or(false),
            Acao::Fechar(id) => {
                // como no Windows: quem herda as janelas é a área da esquerda (ou a da direita, se for a primeira)
                let v = ler();
                let k = v.iter().position(|x| x.id == *id).unwrap_or(0);
                let outra = v.get(if k > 0 { k - 1 } else { 1 }).and_then(|o| i.achar(&o.id));
                match (i.achar(id), outra) {
                    (Some(d), Some(o)) => i.fechar(&d, &o),
                    _ => false,
                }
            }
            Acao::Mover(h, para) => para.map(|id| i.achar(&id)).unwrap_or_else(|| i.criar()).map(|d| i.mover(*h, &d)).unwrap_or(false),
        }
    }).unwrap_or(false);
    if !feito {
        por_teclado(a);
    }
    std::thread::sleep(std::time::Duration::from_millis(120)); // o Explorer anota no registro logo depois
}

/// Faz `acao` (se tiver) e lê as áreas em segundo plano; o painel recebe `WM_AREAS` quando ficar pronto.
pub(crate) fn pedir(painel: HWND, acao: Option<Acao>) {
    std::thread::spawn(move || {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            match &acao {
                Some(a) => fazer(a),
                None => PODE_MOVER.store(Interno::novo().is_some(), Ordering::Relaxed),
            }
            let v = ler();
            if let Ok(mut u) = ULTIMAS.lock() {
                *u = v;
            }
            unsafe { PostMessageW(painel, WM_AREAS, 0, 0) };
        }));
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_identidades_do_registro() {
        let b: Vec<u8> = (0..33).collect(); // dois inteiros e uma sobra
        let v = guids(&b);
        assert_eq!(v.len(), 2);
        assert_eq!(format!("{:?}", v[0]), "03020100-0504-0706-0809-0A0B0C0D0E0F");
    }

    /// Mexe nas áreas deste PC: cria uma, confere e fecha a mesma. `cargo test areas_deste_pc -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn areas_deste_pc() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let antes = ler();
        println!("{:?} interno={}", antes.iter().map(|a| (a.atual, a.janelas.len())).collect::<Vec<_>>(), Interno::novo().is_some());
        fazer(&Acao::Criar);
        let meio = ler();
        let nova: Vec<GUID> = meio.iter().map(|a| a.id).filter(|i| !antes.iter().any(|a| a.id == *i)).collect();
        let ids = |v: &[Area]| v.iter().map(|a| a.id).collect::<Vec<_>>();
        // (com uma só no começo, o Windows anota as duas de uma vez)
        assert_eq!(meio.len(), antes.len() + 1);
        fazer(&Acao::Fechar(*nova.last().unwrap()));
        let fim = ler();
        assert_eq!(fim.len(), antes.len());
        if antes.len() > 1 {
            assert_eq!(ids(&fim), ids(&antes));
        }
    }
}
