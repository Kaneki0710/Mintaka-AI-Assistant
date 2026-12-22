//! O que está tocando agora (plugin Música): usa o controle de mídia do próprio Windows, por eventos.
//! Serve para Spotify, navegadores e outros players. O que a pessoa ouve fica só na memória: nunca em log ou arquivo.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::Result;
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform,
                                 ColorManagementMode, ExifOrientationMode};
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Sessao, GlobalSystemMediaTransportControlsSessionManager as Gerente,
                              GlobalSystemMediaTransportControlsSessionPlaybackStatus as Estado};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Lado da capa guardada (a barra reduz para o tamanho dela).
pub const LADO_CAPA: i32 = 96;

#[derive(Clone, Default, PartialEq)]
pub struct Tocando {
    pub titulo: String,
    pub artista: String,
    pub tocando: bool,
    pub voltar: bool, // o player aceita cada botão?
    pub tocar: bool,
    pub passar: bool,
    pub capa: Option<Arc<Vec<u32>>>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Botao {
    Voltar,
    Tocar,
    Passar,
}

static AGORA: Mutex<Option<Tocando>> = Mutex::new(None);
static PEDIDOS: Mutex<Vec<Botao>> = Mutex::new(Vec::new());
static LIGADO: AtomicBool = AtomicBool::new(false);
static SESSOES: AtomicBool = AtomicBool::new(true); // a lista de players mudou
static MUSICA: AtomicBool = AtomicBool::new(true); // título ou capa mudaram
static EVENTO: AtomicIsize = AtomicIsize::new(0);
static JANELA: AtomicIsize = AtomicIsize::new(0);

pub fn ligar(janela: HWND, sim: bool) {
    JANELA.store(janela, Ordering::SeqCst);
    let mudou = LIGADO.swap(sim, Ordering::SeqCst) != sim;
    if !mudou {
        return;
    }
    if EVENTO.load(Ordering::SeqCst) == 0 {
        EVENTO.store(unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) }, Ordering::SeqCst);
        std::thread::spawn(trabalho);
    } else {
        acordar();
    }
}

/// O que mostrar (None = nada aberto: o widget some).
pub fn agora() -> Option<Tocando> {
    AGORA.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn apertar(b: Botao) {
    PEDIDOS.lock().unwrap_or_else(|e| e.into_inner()).push(b);
    acordar();
}

fn acordar() {
    unsafe { SetEvent(EVENTO.load(Ordering::SeqCst)) };
}

fn definir(novo: Option<Tocando>) {
    let mut a = AGORA.lock().unwrap_or_else(|e| e.into_inner());
    if *a != novo {
        *a = novo;
        drop(a);
        unsafe { PostMessageW(JANELA.load(Ordering::SeqCst), crate::WM_REDESENHAR, 0, 0) };
    }
}

struct Ouvida {
    s: Sessao,
    musica: EventRegistrationToken,
    estado: EventRegistrationToken,
}

impl Drop for Ouvida {
    fn drop(&mut self) {
        let _ = self.s.RemoveMediaPropertiesChanged(self.musica);
        let _ = self.s.RemovePlaybackInfoChanged(self.estado);
    }
}

fn trabalho() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    loop {
        if LIGADO.load(Ordering::SeqCst) {
            let _ = acompanhar();
            definir(None);
        }
        if !LIGADO.load(Ordering::SeqCst) {
            unsafe { WaitForSingleObject(EVENTO.load(Ordering::SeqCst), INFINITE) };
        } else {
            // o serviço de mídia do Windows falhou: tenta de novo daqui a pouco (ou antes, se algo acordar)
            unsafe { WaitForSingleObject(EVENTO.load(Ordering::SeqCst), 10_000) };
        }
    }
}

/// Fica aqui enquanto o widget está ligado; só trabalha quando o Windows avisa que algo mudou.
fn acompanhar() -> Result<()> {
    let g = Gerente::RequestAsync()?.get()?;
    let t1 = g.SessionsChanged(&TypedEventHandler::new(|_, _| {
        SESSOES.store(true, Ordering::SeqCst);
        acordar();
        Ok(())
    }))?;
    let t2 = g.CurrentSessionChanged(&TypedEventHandler::new(|_, _| {
        acordar();
        Ok(())
    }))?;
    let mut ouvidas: Vec<Ouvida> = vec![];
    let mut capa: (String, Option<Arc<Vec<u32>>>) = Default::default();
    SESSOES.store(true, Ordering::SeqCst);
    while LIGADO.load(Ordering::SeqCst) {
        if SESSOES.swap(false, Ordering::SeqCst) {
            ouvidas = ouvir(&g)?;
        }
        let escolhida = escolher(&g, &ouvidas);
        for b in std::mem::take(&mut *PEDIDOS.lock().unwrap_or_else(|e| e.into_inner())) {
            if let Some(s) = &escolhida {
                let _ = mandar(s, b);
            }
        }
        definir(escolhida.and_then(|s| ler(&s, &mut capa).ok()).filter(|t| !t.titulo.is_empty()));
        // de tempos em tempos confere se o serviço de mídia ainda responde: ele mora no Explorer, e se o Explorer cai não vem aviso nenhum
        unsafe { WaitForSingleObject(EVENTO.load(Ordering::SeqCst), 15_000) };
        if g.GetSessions()?.Size()? as usize != ouvidas.len() {
            SESSOES.store(true, Ordering::SeqCst);
        }
        std::thread::sleep(std::time::Duration::from_millis(40)); // trocar de música manda vários avisos juntos
    }
    drop(ouvidas);
    let _ = g.RemoveSessionsChanged(t1);
    let _ = g.RemoveCurrentSessionChanged(t2);
    Ok(())
}

fn ouvir(g: &Gerente) -> Result<Vec<Ouvida>> {
    let mut v = vec![];
    for s in &g.GetSessions()? {
        if !vale(&s) {
            continue;
        }
        let musica = s.MediaPropertiesChanged(&TypedEventHandler::new(|_, _| {
            MUSICA.store(true, Ordering::SeqCst);
            acordar();
            Ok(())
        }))?;
        let estado = s.PlaybackInfoChanged(&TypedEventHandler::new(|_, _| {
            acordar();
            Ok(())
        }))?;
        v.push(Ouvida { s, musica, estado });
    }
    Ok(v)
}

/// ORION_MUSICA_TESTE=<player>: só olha esse player (para testar sem tocar no que a pessoa ouve).
fn vale(s: &Sessao) -> bool {
    match std::env::var("ORION_MUSICA_TESTE") {
        Ok(so) => s.SourceAppUserModelId().map(|i| i.to_string().contains(&so)).unwrap_or(false),
        Err(_) => true,
    }
}

fn estado(s: &Sessao) -> Estado {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).unwrap_or(Estado::Closed)
}

/// Com vários players: o que está tocando (o atual do Windows na frente); sem nenhum, o que está pausado.
fn escolher(g: &Gerente, ouvidas: &[Ouvida]) -> Option<Sessao> {
    let mut v: Vec<Sessao> = g.GetCurrentSession().ok().filter(vale).into_iter().collect();
    v.extend(ouvidas.iter().map(|o| o.s.clone()));
    let estados: Vec<Estado> = v.iter().map(estado).collect();
    melhor(&estados).map(|i| v[i].clone())
}

fn melhor(v: &[Estado]) -> Option<usize> {
    v.iter().position(|e| *e == Estado::Playing)
        .or_else(|| v.iter().position(|e| matches!(*e, Estado::Paused | Estado::Changing)))
}

fn ler(s: &Sessao, capa: &mut (String, Option<Arc<Vec<u32>>>)) -> Result<Tocando> {
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let tocando = i.PlaybackStatus()? == Estado::Playing;
    let sim = |r: Result<bool>| r.unwrap_or(false);
    let pode = sim(c.IsPlayPauseToggleEnabled()) || if tocando { sim(c.IsPauseEnabled()) } else { sim(c.IsPlayEnabled()) };
    let mudou = MUSICA.swap(false, Ordering::SeqCst);
    let p = s.TryGetMediaPropertiesAsync()?.get()?;
    let limpo = |t: Result<windows::core::HSTRING>| -> String {
        t.map(|t| t.to_string()).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()
    };
    let (titulo, artista) = (limpo(p.Title()), limpo(p.Artist()));
    // a capa só é aberta de novo quando a música muda
    let chave = format!("{}|{titulo}|{artista}", s.SourceAppUserModelId().map(|i| i.to_string()).unwrap_or_default());
    if mudou || capa.0 != chave {
        *capa = (chave, abrir_capa(&p).ok().map(Arc::new));
    }
    Ok(Tocando { titulo, artista, tocando, voltar: sim(c.IsPreviousEnabled()), tocar: pode, passar: sim(c.IsNextEnabled()), capa: capa.1.clone() })
}

/// Capa quadrada (corta as sobras do meio), pronta para desenhar, com os cantos arredondados.
fn abrir_capa(p: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> Result<Vec<u32>> {
    let d = BitmapDecoder::CreateAsync(&p.Thumbnail()?.OpenReadAsync()?.get()?)?.get()?;
    let (w, h) = (d.PixelWidth()?.max(1), d.PixelHeight()?.max(1));
    let l = LADO_CAPA as u32;
    let (nw, nh) = encaixar(w, h, l);
    let t = BitmapTransform::new()?;
    t.SetScaledWidth(nw)?;
    t.SetScaledHeight(nh)?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    t.SetBounds(windows::Graphics::Imaging::BitmapBounds { X: (nw - l) / 2, Y: (nh - l) / 2, Width: l, Height: l })?;
    let px = d.GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &t,
                                            ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?.get()?.DetachPixelData()?;
    Ok(arredondar(&px, LADO_CAPA))
}

/// Tamanho em que o lado menor fica do tamanho da capa.
fn encaixar(w: u32, h: u32, l: u32) -> (u32, u32) {
    let k = l as f64 / w.min(h) as f64;
    (((w as f64 * k).round() as u32).max(l), ((h as f64 * k).round() as u32).max(l))
}

fn arredondar(px: &[u8], l: i32) -> Vec<u32> {
    let raio = l as f32 * 0.16;
    px.chunks_exact(4).take((l * l) as usize).enumerate().map(|(i, c)| {
        let (x, y) = ((i as i32 % l) as f32 + 0.5, (i as i32 / l) as f32 + 0.5);
        let fora = |v: f32| (raio - v).max(v - (l as f32 - raio)).max(0.0);
        let k = (raio - fora(x).hypot(fora(y)) + 0.5).clamp(0.0, 1.0);
        let f = |v: u8| (v as f32 * k) as u32;
        (f(c[3]) << 24) | (f(c[2]) << 16) | (f(c[1]) << 8) | f(c[0])
    }).collect()
}

fn mandar(s: &Sessao, b: Botao) -> Result<bool> {
    match b {
        Botao::Voltar => s.TrySkipPreviousAsync()?.get(),
        Botao::Passar => s.TrySkipNextAsync()?.get(),
        Botao::Tocar if estado(s) == Estado::Playing => s.TryPauseAsync()?.get(),
        Botao::Tocar => s.TryPlayAsync()?.get(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mostra_o_que_toca() {
        use Estado as E;
        assert_eq!(melhor(&[E::Paused, E::Stopped, E::Playing]), Some(2));
        assert_eq!(melhor(&[E::Stopped, E::Paused]), Some(1));
        assert_eq!(melhor(&[E::Stopped, E::Closed]), None);
    }

    #[test]
    fn capa_quadrada() {
        assert_eq!(encaixar(1280, 720, 96), (171, 96)); // vídeo deitado: sobra nos lados
        assert_eq!(encaixar(300, 300, 96), (96, 96));
        let v = arredondar(&[255u8; 96 * 96 * 4], 96);
        assert_eq!((v.len(), v[0], v[48 * 96 + 48]), (96 * 96, 0, 0xffff_ffff));
    }
}
