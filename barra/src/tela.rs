//! Desenho próprio da barra: tudo suavizado (antialiasing) e com transparência por pixel.
//! Pinta num buffer 32 bits (BGRA pré-multiplicado) e entrega pronto para o Windows com
//! UpdateLayeredWindow. Ícones e textos são convertidos uma vez e guardados em cache.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Cor COLORREF (0x00BBGGRR) -> (r, g, b) em 0..1
pub fn canais(c: u32) -> (f32, f32, f32) {
    ((c & 0xff) as f32 / 255.0, ((c >> 8) & 0xff) as f32 / 255.0, ((c >> 16) & 0xff) as f32 / 255.0)
}

pub fn de_canais(r: f32, g: f32, b: f32) -> u32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    q(r) | (q(g) << 8) | (q(b) << 16)
}

/// Gira o tom (matiz) de uma cor; usado nas cores da bolinha (efeito galáxia).
pub fn girar_tom(c: u32, graus: f32) -> u32 {
    let (r, g, b) = canais(c);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    if d < 0.001 {
        return c;
    }
    let mut h = if mx == r { ((g - b) / d).rem_euclid(6.0) } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 } * 60.0;
    h = (h + graus).rem_euclid(360.0);
    let s = d / mx;
    let v = mx;
    let cc = v * s;
    let x = cc * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - cc;
    let (r1, g1, b1) = match (h / 60.0) as i32 {
        0 => (cc, x, 0.0),
        1 => (x, cc, 0.0),
        2 => (0.0, cc, x),
        3 => (0.0, x, cc),
        4 => (x, 0.0, cc),
        _ => (cc, 0.0, x),
    };
    de_canais(r1 + m, g1 + m, b1 + m)
}

pub struct Tela {
    pub w: i32,
    pub h: i32,
    pub dc: HDC,
    bmp: HBITMAP,
    antigo: HGDIOBJ,
    px: *mut u32,
}

fn dib(w: i32, h: i32) -> (HDC, HBITMAP, HGDIOBJ, *mut u32) {
    unsafe {
        let dc = CreateCompatibleDC(0);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w.max(1);
        bi.bmiHeader.biHeight = -h.max(1);
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, 0, 0);
        let antigo = SelectObject(dc, bmp);
        (dc, bmp, antigo, bits as *mut u32)
    }
}

impl Drop for Tela {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.antigo);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

impl Tela {
    pub fn nova(w: i32, h: i32) -> Tela {
        let (dc, bmp, antigo, px) = dib(w, h);
        Tela { w: w.max(1), h: h.max(1), dc, bmp, antigo, px }
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        if self.px.is_null() {
            return &mut [];
        }
        unsafe { std::slice::from_raw_parts_mut(self.px, (self.w * self.h) as usize) }
    }

    /// Copia para uma janela comum (sem transparência por pixel).
    pub fn copiar_para(&self, dc: HDC) {
        unsafe { BitBlt(dc, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY) };
    }

    pub fn limpar(&mut self) {
        self.pixels().fill(0);
    }

    /// Mistura um pixel (cor em 0..1, alfa 0..1) por cima do que já tem.
    #[inline(always)]
    fn pinta(p: &mut u32, r: f32, g: f32, b: f32, a: f32) {
        if a <= 0.002 {
            return;
        }
        let a8 = (a.min(1.0) * 255.0 + 0.5) as u32;
        Self::pinta_int(p, (r * 255.0) as u32, (g * 255.0) as u32, (b * 255.0) as u32, a8);
    }

    /// Mesma mistura, só com números inteiros (bem mais rápido; é o que roda em cada pixel).
    #[inline(always)]
    fn pinta_int(p: &mut u32, r: u32, g: u32, b: u32, a: u32) {
        if a == 0 {
            return;
        }
        if a >= 255 {
            *p = 0xff00_0000 | (r << 16) | (g << 8) | b;
            return;
        }
        let d = *p;
        let inv = 255 - a;
        // (x * inv + 127) / 255 sem divisão
        let m = |x: u32| { let t = x * inv + 128; (t + (t >> 8)) >> 8 };
        let s = |x: u32| { let t = x * a + 128; (t + (t >> 8)) >> 8 };
        let na = a + m(d >> 24);
        let nr = s(r) + m((d >> 16) & 0xff);
        let ng = s(g) + m((d >> 8) & 0xff);
        let nb = s(b) + m(d & 0xff);
        *p = (na.min(255) << 24) | (nr.min(255) << 16) | (ng.min(255) << 8) | nb.min(255);
    }

    #[allow(dead_code)]
    pub fn ponto(&mut self, x: i32, y: i32, c: u32, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let (r, g, b) = canais(c);
        let w = self.w;
        Self::pinta(&mut self.pixels()[(y * w + x) as usize], r, g, b, a);
    }

    /// Retângulo com cantos arredondados, bordas suavizadas.
    pub fn caixa(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, raio: f32, c: u32, a: f32) {
        if x1 <= x0 || y1 <= y0 || a <= 0.0 {
            return;
        }
        let (r, g, b) = canais(c);
        let (ri, gi, bi) = ((r * 255.0) as u32, (g * 255.0) as u32, (b * 255.0) as u32);
        let raio = raio.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hx, hy) = ((x1 - x0) / 2.0 - raio, (y1 - y0) / 2.0 - raio);
        let w = self.w;
        let (ix0, iy0) = ((x0.floor() as i32).max(0), (y0.floor() as i32).max(0));
        let (ix1, iy1) = ((x1.ceil() as i32).min(self.w), (y1.ceil() as i32).min(self.h));
        if ix0 >= ix1 || iy0 >= iy1 {
            return;
        }
        let a8 = (a.min(1.0) * 255.0 + 0.5) as u32;
        let px = self.pixels();
        let cobertura = |x: i32, qy: f32| -> f32 {
            let qx = (x as f32 + 0.5 - cx).abs() - hx;
            let fora = if qx > 0.0 && qy > 0.0 { (qx * qx + qy * qy).sqrt() - raio } else { qx.max(qy) - raio };
            (0.5 - fora).clamp(0.0, 1.0)
        };
        for y in iy0..iy1 {
            let qy = (y as f32 + 0.5 - cy).abs() - hy;
            let linha = (y * w) as usize;
            // miolo: onde a cobertura é 100% nesta linha (sem raiz quadrada, sem frações)
            let folga = if qy > 0.0 { (raio * raio - qy * qy).max(0.0).sqrt() } else { raio };
            let mx0 = ((cx - hx - folga + 0.5).ceil() as i32).max(ix0);
            let mx1 = ((cx + hx + folga - 0.5).floor() as i32).min(ix1);
            let linha_inteira = qy <= raio - 0.5 && (y as f32) >= y0 && (y as f32 + 1.0) <= y1;
            if linha_inteira && mx1 > mx0 {
                for x in ix0..mx0 {
                    let cob = cobertura(x, qy);
                    if cob > 0.0 {
                        Self::pinta_int(&mut px[linha + x as usize], ri, gi, bi, (a8 as f32 * cob) as u32);
                    }
                }
                if a8 >= 255 {
                    let cor = 0xff00_0000 | (ri << 16) | (gi << 8) | bi;
                    px[linha + mx0 as usize..linha + mx1 as usize].fill(cor);
                } else {
                    for v in &mut px[linha + mx0 as usize..linha + mx1 as usize] {
                        Self::pinta_int(v, ri, gi, bi, a8);
                    }
                }
                for x in mx1.max(mx0)..ix1 {
                    let cob = cobertura(x, qy);
                    if cob > 0.0 {
                        Self::pinta_int(&mut px[linha + x as usize], ri, gi, bi, (a8 as f32 * cob) as u32);
                    }
                }
            } else {
                for x in ix0..ix1 {
                    let cob = cobertura(x, qy);
                    if cob > 0.0 {
                        Self::pinta_int(&mut px[linha + x as usize], ri, gi, bi, (a8 as f32 * cob) as u32);
                    }
                }
            }
        }
    }

    /// Só o contorno (1 px) de uma caixa arredondada.
    pub fn contorno(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, raio: f32, c: u32, a: f32) {
        let (r, g, b) = canais(c);
        let raio = raio.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hx, hy) = ((x1 - x0) / 2.0 - raio, (y1 - y0) / 2.0 - raio);
        let w = self.w;
        let (ix0, iy0) = ((x0.floor() as i32).max(0), (y0.floor() as i32).max(0));
        let (ix1, iy1) = ((x1.ceil() as i32).min(self.w), (y1.ceil() as i32).min(self.h));
        let px = self.pixels();
        for y in iy0..iy1 {
            let qy = (y as f32 + 0.5 - cy).abs() - hy;
            for x in ix0..ix1 {
                let qx = (x as f32 + 0.5 - cx).abs() - hx;
                let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - raio;
                let cob = (1.0 - (d + 0.5).abs()).clamp(0.0, 1.0);
                if cob > 0.0 {
                    Self::pinta(&mut px[(y * w + x) as usize], r, g, b, a * cob);
                }
            }
        }
    }

    /// Pinta cada pixel de uma área com uma função (x, y relativos ao centro) -> (cor, alfa). Usado pela bolinha.
    pub fn sombreado(&mut self, cx: f32, cy: f32, raio: f32, f: impl Fn(f32, f32) -> Option<(f32, f32, f32, f32)>) {
        let w = self.w;
        let (x0, y0) = (((cx - raio).floor() as i32).max(0), ((cy - raio).floor() as i32).max(0));
        let (x1, y1) = (((cx + raio).ceil() as i32).min(self.w), ((cy + raio).ceil() as i32).min(self.h));
        let px = self.pixels();
        for y in y0..y1 {
            for x in x0..x1 {
                if let Some((r, g, b, a)) = f(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy) {
                    Self::pinta(&mut px[(y * w + x) as usize], r, g, b, a);
                }
            }
        }
    }

    /// Copia uma imagem pré-multiplicada (ícone) por cima, com transparência extra `a`.
    pub fn imagem(&mut self, img: &[u32], iw: i32, ih: i32, x: i32, y: i32, a: f32) {
        let w = self.w;
        let h = self.h;
        let k = (a.clamp(0.0, 1.0) * 256.0) as u32;
        let px = self.pixels();
        for j in 0..ih {
            let ty = y + j;
            if ty < 0 || ty >= h {
                continue;
            }
            for i in 0..iw {
                let tx = x + i;
                if tx < 0 || tx >= w {
                    continue;
                }
                let mut s = img[(j * iw + i) as usize];
                if s >> 24 == 0 {
                    continue;
                }
                if k < 256 {
                    let f = |v: u32| ((v * k) >> 8) & 0xff;
                    s = (f(s >> 24) << 24) | (f((s >> 16) & 0xff) << 16) | (f((s >> 8) & 0xff) << 8) | f(s & 0xff);
                }
                // "por cima" com pixels pré-multiplicados
                let d = &mut px[(ty * w + tx) as usize];
                let sa = s >> 24;
                if sa >= 255 {
                    *d = s;
                    continue;
                }
                let inv = 255 - sa;
                let q = *d;
                let m = |sh: u32| { let t = ((q >> sh) & 0xff) * inv + 128; ((((s >> sh) & 0xff) + ((t + (t >> 8)) >> 8)).min(255)) << sh };
                *d = m(24) | m(16) | m(8) | m(0);
            }
        }
    }

    /// Imagem quadrada pré-multiplicada (`lado` px) desenhada em outro tamanho (`tam`, com fração), bilinear.
    /// Usada na ampliação do dock: um ícone grande serve para todos os tamanhos da animação.
    pub fn imagem_escalada(&mut self, img: &[u32], lado: i32, x: f32, y: f32, tam: f32, a: f32) {
        if lado <= 0 || tam < 1.0 || img.len() < (lado * lado) as usize {
            return;
        }
        let (w, h) = (self.w, self.h);
        let k = a.clamp(0.0, 1.0);
        let esc = lado as f32 / tam;
        let max = (lado - 1) as f32;
        let (x0, x1) = ((x.floor() as i32).max(0), ((x + tam).ceil() as i32).min(w));
        let (y0, y1) = ((y.floor() as i32).max(0), ((y + tam).ceil() as i32).min(h));
        let px = self.pixels();
        for ty in y0..y1 {
            let sy = (ty as f32 + 0.5 - y) * esc - 0.5;
            if sy < -0.5 || sy > max + 0.5 {
                continue;
            }
            let sy = sy.clamp(0.0, max);
            let iy = sy as i32;
            let fy = sy - iy as f32;
            let iy1 = (iy + 1).min(lado - 1);
            for tx in x0..x1 {
                let sx = (tx as f32 + 0.5 - x) * esc - 0.5;
                if sx < -0.5 || sx > max + 0.5 {
                    continue;
                }
                let sx = sx.clamp(0.0, max);
                let ix = sx as i32;
                let fx = sx - ix as f32;
                let ix1 = (ix + 1).min(lado - 1);
                let q = [(img[(iy * lado + ix) as usize], (1.0 - fx) * (1.0 - fy)), (img[(iy * lado + ix1) as usize], fx * (1.0 - fy)),
                         (img[(iy1 * lado + ix) as usize], (1.0 - fx) * fy), (img[(iy1 * lado + ix1) as usize], fx * fy)];
                let mut s = [0f32; 4];
                for (v, p) in q {
                    if v >> 24 == 0 {
                        continue;
                    }
                    for (c, sc) in s.iter_mut().enumerate() {
                        *sc += ((v >> (c * 8)) & 0xff) as f32 * p;
                    }
                }
                let sa = s[3] * k;
                if sa < 0.5 {
                    continue;
                }
                let d = &mut px[(ty * w + tx) as usize];
                let inv = 1.0 - sa / 255.0;
                let mut out = 0u32;
                for (c, sc) in s.iter().enumerate() {
                    let dv = ((*d >> (c * 8)) & 0xff) as f32;
                    out |= ((sc * k + dv * inv).round().min(255.0) as u32) << (c * 8);
                }
                *d = out;
            }
        }
    }

    /// Máscara de cobertura (texto/glifo) pintada com uma cor.
    pub fn mascara(&mut self, m: &[u8], mw: i32, mh: i32, x: i32, y: i32, c: u32, a: f32) {
        let (r, g, b) = canais(c);
        let (ri, gi, bi) = ((r * 255.0) as u32, (g * 255.0) as u32, (b * 255.0) as u32);
        let k = (a.clamp(0.0, 1.0) * 256.0) as u32;
        let w = self.w;
        let h = self.h;
        let px = self.pixels();
        for j in 0..mh {
            let ty = y + j;
            if ty < 0 || ty >= h {
                continue;
            }
            for i in 0..mw {
                let tx = x + i;
                if tx < 0 || tx >= w {
                    continue;
                }
                let cob = m[(j * mw + i) as usize] as u32;
                if cob > 0 {
                    Self::pinta_int(&mut px[(ty * w + tx) as usize], ri, gi, bi, (cob * k) >> 8);
                }
            }
        }
    }

    /// Texto suavizado. `alinhar`: 0 = esquerda, 1 = centro. Devolve a largura usada.
    pub fn texto(&mut self, s: &str, fonte: HFONT, rc: RECT, alinhar: u8, c: u32, a: f32) -> i32 {
        let Some(t) = texto_cache(s, fonte) else { return 0 };
        let (tw, th) = (t.0, t.1);
        let largura = rc.right - rc.left;
        let mut x = rc.left;
        if alinhar == 1 {
            x = rc.left + (largura - tw) / 2;
        } else if alinhar == 2 {
            x = rc.right - tw; // à direita
        }
        let y = rc.top + (rc.bottom - rc.top - th) / 2;
        // corta o que passa da largura com um degradê (em vez de "...")
        if tw > largura && alinhar == 0 {
            let mut m = t.2.clone();
            let fim = largura.max(0);
            let deg = 16.min(fim);
            for j in 0..th {
                for i in 0..tw {
                    let k = &mut m[(j * tw + i) as usize];
                    if i >= fim {
                        *k = 0;
                    } else if i > fim - deg {
                        *k = (*k as f32 * (fim - i) as f32 / deg as f32) as u8;
                    }
                }
            }
            self.mascara(&m, tw, th, x, y, c, a);
            return largura;
        }
        self.mascara(&t.2, tw, th, x, y, c, a);
        tw
    }

    /// Só move e/ou muda a transparência da janela, sem mandar o desenho de novo (quase de graça).
    pub fn mover(hwnd: HWND, x: i32, y: i32, alfa: u8) {
        unsafe {
            let pos = POINT { x, y };
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alfa, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(hwnd, 0, &pos, std::ptr::null(), 0, std::ptr::null(), 0, &bf, ULW_ALPHA);
        }
    }

    /// Entrega só um pedaço que mudou (ex.: a bolinha) — o Windows atualiza só aquela área da tela.
    pub fn mostrar_parte(&self, hwnd: HWND, x: i32, y: i32, alfa: u8, sujo: RECT) {
        unsafe {
            let pos = POINT { x, y };
            let tam = SIZE { cx: self.w, cy: self.h };
            let orig = POINT { x: 0, y: 0 };
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alfa, AlphaFormat: AC_SRC_ALPHA as u8 };
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: 0,
                pptDst: &pos,
                psize: &tam,
                hdcSrc: self.dc,
                pptSrc: &orig,
                crKey: 0,
                pblend: &bf,
                dwFlags: ULW_ALPHA,
                prcDirty: &sujo,
            };
            if UpdateLayeredWindowIndirect(hwnd, &info) == 0 {
                self.mostrar(hwnd, x, y, alfa);
            }
        }
    }

    /// Entrega o quadro para a janela (transparência por pixel).
    pub fn mostrar(&self, hwnd: HWND, x: i32, y: i32, alfa: u8) {
        unsafe {
            let pos = POINT { x, y };
            let tam = SIZE { cx: self.w, cy: self.h };
            let orig = POINT { x: 0, y: 0 };
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alfa, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(hwnd, 0, &pos, &tam, self.dc, &orig, 0, &bf, ULW_ALPHA);
        }
    }
}

// ------------------------------------------------------------------ caches
thread_local! {
    static ICONES: RefCell<HashMap<(isize, i32), Rc<Vec<u32>>>> = RefCell::new(HashMap::new());
    static TEXTOS: RefCell<HashMap<(String, isize), Rc<(i32, i32, Vec<u8>)>>> = RefCell::new(HashMap::new());
}

/// Tamanho real da imagem guardada no ícone (16, 32, 48, 256...).
fn tamanho_nativo(h: isize) -> i32 {
    unsafe {
        let mut ii: ICONINFO = std::mem::zeroed();
        if GetIconInfo(h, &mut ii) == 0 {
            return 32;
        }
        let bmp = if ii.hbmColor != 0 { ii.hbmColor } else { ii.hbmMask };
        let mut b: BITMAP = std::mem::zeroed();
        GetObjectW(bmp, std::mem::size_of::<BITMAP>() as i32, &mut b as *mut _ as *mut c_void);
        if ii.hbmColor != 0 {
            DeleteObject(ii.hbmColor);
        }
        if ii.hbmMask != 0 {
            DeleteObject(ii.hbmMask);
        }
        let n = b.bmWidth;
        if n <= 0 { 32 } else { n.min(256) }
    }
}

/// Desenha o ícone no tamanho que ele foi feito (preto e branco, compara = transparência certa
/// até para ícones antigos sem canal alfa).
fn icone_cru(h: isize, n: i32) -> Option<Vec<u32>> {
    let mut saida = vec![0u32; (n * n) as usize];
    unsafe {
        let (dc1, b1, a1, p1) = dib(n, n);
        let (dc2, b2, a2, p2) = dib(n, n);
        if p1.is_null() || p2.is_null() {
            return None;
        }
        let tot = (n * n) as usize;
        let s1 = std::slice::from_raw_parts_mut(p1, tot);
        let s2 = std::slice::from_raw_parts_mut(p2, tot);
        s1.fill(0xff000000);
        s2.fill(0xffffffff);
        let ok = DrawIconEx(dc1, 0, 0, h, n, n, 0, 0, DI_NORMAL) != 0 && DrawIconEx(dc2, 0, 0, h, n, n, 0, 0, DI_NORMAL) != 0;
        for i in 0..tot {
            let (k, b) = (s1[i], s2[i]);
            let ch = |v: u32, s: u32| ((v >> s) & 0xff) as i32;
            let dif = ((ch(b, 16) - ch(k, 16)) + (ch(b, 8) - ch(k, 8)) + (ch(b, 0) - ch(k, 0))) / 3;
            let al = (255 - dif).clamp(0, 255) as u32;
            saida[i] = (al << 24) | ((ch(k, 16) as u32).min(al) << 16) | ((ch(k, 8) as u32).min(al) << 8) | (ch(k, 0) as u32).min(al);
        }
        SelectObject(dc1, a1);
        DeleteObject(b1);
        DeleteDC(dc1);
        SelectObject(dc2, a2);
        DeleteObject(b2);
        DeleteDC(dc2);
        if !ok {
            return None; // ícone que não existe mais: melhor nada do que uma imagem estragada guardada
        }
    }
    Some(saida)
}

/// Muda o tamanho com qualidade (média da área ao diminuir; bilinear ao aumentar). Pixels pré-multiplicados.
fn redimensionar(src: &[u32], n: i32, t: i32) -> Vec<u32> {
    if n == t {
        return src.to_vec();
    }
    let mut out = vec![0u32; (t * t) as usize];
    let ch = |v: u32, s: u32| ((v >> s) & 0xff) as f32;
    let escala = n as f32 / t as f32;
    for y in 0..t {
        for x in 0..t {
            let mut acc = [0f32; 4];
            if escala > 1.0 {
                // diminuir: média de todos os pixels que caem neste
                let (x0, x1) = (x as f32 * escala, (x + 1) as f32 * escala);
                let (y0, y1) = (y as f32 * escala, (y + 1) as f32 * escala);
                let mut peso_t = 0.0;
                for sy in y0.floor() as i32..(y1.ceil() as i32).min(n) {
                    let wy = (y1.min((sy + 1) as f32) - y0.max(sy as f32)).max(0.0);
                    for sx in x0.floor() as i32..(x1.ceil() as i32).min(n) {
                        let wx = (x1.min((sx + 1) as f32) - x0.max(sx as f32)).max(0.0);
                        let p = src[(sy * n + sx) as usize];
                        let w = wx * wy;
                        acc[0] += ch(p, 24) * w;
                        acc[1] += ch(p, 16) * w;
                        acc[2] += ch(p, 8) * w;
                        acc[3] += ch(p, 0) * w;
                        peso_t += w;
                    }
                }
                if peso_t > 0.0 {
                    for a in acc.iter_mut() {
                        *a /= peso_t;
                    }
                }
            } else {
                // aumentar: bilinear (fica liso em vez de quadriculado)
                let fx = ((x as f32 + 0.5) * escala - 0.5).clamp(0.0, (n - 1) as f32);
                let fy = ((y as f32 + 0.5) * escala - 0.5).clamp(0.0, (n - 1) as f32);
                let (ix, iy) = (fx.floor() as i32, fy.floor() as i32);
                let (dx, dy) = (fx - ix as f32, fy - iy as f32);
                let (ix2, iy2) = ((ix + 1).min(n - 1), (iy + 1).min(n - 1));
                for (px, py, w) in [(ix, iy, (1.0 - dx) * (1.0 - dy)), (ix2, iy, dx * (1.0 - dy)), (ix, iy2, (1.0 - dx) * dy), (ix2, iy2, dx * dy)] {
                    let p = src[(py * n + px) as usize];
                    acc[0] += ch(p, 24) * w;
                    acc[1] += ch(p, 16) * w;
                    acc[2] += ch(p, 8) * w;
                    acc[3] += ch(p, 0) * w;
                }
            }
            let q = |v: f32| v.round().clamp(0.0, 255.0) as u32;
            out[(y * t + x) as usize] = (q(acc[0]) << 24) | (q(acc[1]) << 16) | (q(acc[2]) << 8) | q(acc[3]);
        }
    }
    out
}

/// Ícone do Windows pronto para desenhar no tamanho pedido, liso (sem serrilhado).
pub fn icone(h: isize, tam: i32) -> Option<Rc<Vec<u32>>> {
    if h == 0 || tam <= 0 {
        return None;
    }
    limpar_esquecidos();
    if let Some(v) = ICONES.with(|c| c.borrow().get(&(h, tam)).cloned()) {
        return Some(v);
    }
    let n = tamanho_nativo(h).max(1);
    let cru = icone_cru(h, n)?;
    let v = Rc::new(redimensionar(&cru, n, tam));
    ICONES.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 400 {
            c.clear();
        }
        c.insert((h, tam), v.clone());
    });
    Some(v)
}

static ESQUECER: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());

/// Esquece um ícone (o Windows pode reaproveitar o mesmo número para outro ícone depois).
/// Pode ser chamado de qualquer thread: quem desenha limpa na próxima vez.
pub fn esquecer_icone(h: isize) {
    if let Ok(mut v) = ESQUECER.lock() {
        v.push(h);
    }
}

fn limpar_esquecidos() {
    let lista: Vec<isize> = ESQUECER.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
    if !lista.is_empty() {
        ICONES.with(|c| c.borrow_mut().retain(|k, _| !lista.contains(&k.0)));
    }
}

fn texto_cache(s: &str, fonte: HFONT) -> Option<Rc<(i32, i32, Vec<u8>)>> {
    if s.is_empty() || fonte == 0 {
        return None;
    }
    let chave = (s.to_string(), fonte);
    if let Some(v) = TEXTOS.with(|c| c.borrow().get(&chave).cloned()) {
        return Some(v);
    }
    let txt: Vec<u16> = s.encode_utf16().collect();
    unsafe {
        let dc = CreateCompatibleDC(0);
        let ant = SelectObject(dc, fonte);
        let mut sz: SIZE = std::mem::zeroed();
        GetTextExtentPoint32W(dc, txt.as_ptr(), txt.len() as i32, &mut sz);
        SelectObject(dc, ant);
        DeleteDC(dc);
        let (tw, th) = (sz.cx.max(1) + 2, sz.cy.max(1));
        let (dc, b, a, p) = dib(tw, th);
        if p.is_null() {
            return None;
        }
        let px = std::slice::from_raw_parts_mut(p, (tw * th) as usize);
        px.fill(0);
        let antf = SelectObject(dc, fonte);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, 0xffffff);
        TextOutW(dc, 1, 0, txt.as_ptr(), txt.len() as i32);
        SelectObject(dc, antf);
        let m: Vec<u8> = px.iter().map(|v| (((v >> 16) & 0xff).max((v >> 8) & 0xff).max(v & 0xff)) as u8).collect();
        SelectObject(dc, a);
        DeleteObject(b);
        DeleteDC(dc);
        let v = Rc::new((tw, th, m));
        TEXTOS.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() > 300 {
                c.clear();
            }
            c.insert(chave, v.clone());
        });
        Some(v)
    }
}

/// Ao trocar as fontes, os textos guardados não servem mais.
pub fn limpar_textos() {
    TEXTOS.with(|c| c.borrow_mut().clear());
}

pub fn medir(s: &str, fonte: HFONT) -> (i32, i32) {
    texto_cache(s, fonte).map(|t| (t.0, t.1)).unwrap_or((0, 0))
}

/// Janelinha com uma imagem que segue o mouse enquanto você arrasta algo (some sozinha ao destruir).
pub fn fantasma(img: &[u32], s: i32, esc: f32) -> HWND {
    let tam = s + (12.0 * esc) as i32;
    unsafe {
        let inst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        let classe: Vec<u16> = "OrionFantasma2\0".encode_utf16().collect();
        let wc = WNDCLASSW { style: 0, lpfnWndProc: Some(DefWindowProcW), cbClsExtra: 0, cbWndExtra: 0, hInstance: inst, hIcon: 0,
                             hCursor: 0, hbrBackground: 0, lpszMenuName: std::ptr::null(), lpszClassName: classe.as_ptr() };
        RegisterClassW(&wc);
        let f = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                                classe.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, tam, tam, 0, 0, inst, std::ptr::null());
        let mut t = Tela::nova(tam, tam);
        t.caixa(0.0, 0.0, tam as f32, tam as f32, 6.0 * esc, 0x2b2b2b, 0.85);
        t.imagem(img, s, s, (tam - s) / 2, (tam - s) / 2, 1.0);
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        t.mostrar(f, p.x - tam / 2, p.y - tam / 2, 235);
        ShowWindow(f, SW_SHOWNOACTIVATE);
        f
    }
}

pub fn mover_fantasma(f: HWND) {
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(f, &mut r);
        let tam = r.right - r.left;
        SetWindowPos(f, HWND_TOPMOST, p.x - tam / 2, p.y - tam / 2, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

impl Tela {
    /// Copia um fundo pronto (guardado de antes) — bem mais rápido que desenhar a sombra de novo.
    pub fn copiar_de(&mut self, base: &[u32]) {
        let p = self.pixels();
        if p.len() == base.len() {
            p.copy_from_slice(base);
        }
    }
}

// ------------------------------------------------------------------ ritmo de quadros (sincronizado com a tela)
// Em vez do timer do Windows (prioridade baixa: atrasa e "engasga"), uma thread espera cada atualização do
// monitor (DwmFlush = 60/144 Hz, igual ao Windows) e avisa as janelas que estão animando. Se uma janela ainda
// não terminou o quadro anterior, não recebe outro (nunca acumula fila).
pub const WM_QUADRO: u32 = WM_APP + 77;
static QUADROS: std::sync::Mutex<Vec<(isize, bool)>> = std::sync::Mutex::new(Vec::new());
static QUADROS_CV: std::sync::Condvar = std::sync::Condvar::new();
static QUADROS_THREAD: std::sync::Once = std::sync::Once::new();

pub fn quadros_ligar(hwnd: HWND) {
    QUADROS_THREAD.call_once(|| {
        std::thread::spawn(|| loop {
            {
                let mut g = QUADROS.lock().unwrap_or_else(|e| e.into_inner());
                while g.is_empty() {
                    g = QUADROS_CV.wait(g).unwrap_or_else(|e| e.into_inner());
                }
            }
            unsafe {
                if windows_sys::Win32::Graphics::Dwm::DwmFlush() != 0 {
                    std::thread::sleep(std::time::Duration::from_millis(7));
                }
            }
            let mut g = QUADROS.lock().unwrap_or_else(|e| e.into_inner());
            g.retain_mut(|(h, pendente)| {
                if *pendente {
                    return true;
                }
                *pendente = true;
                unsafe { PostMessageW(*h, WM_QUADRO, 0, 0) != 0 } // janela fechou: sai da lista
            });
        });
    });
    let mut g = QUADROS.lock().unwrap_or_else(|e| e.into_inner());
    if !g.iter().any(|(h, _)| *h == hwnd) {
        g.push((hwnd, false));
        QUADROS_CV.notify_one();
    }
}

pub fn quadros_desligar(hwnd: HWND) {
    let mut g = QUADROS.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(h, _)| *h != hwnd);
}

/// A janela recebeu o aviso do quadro: libera o próximo.
pub fn quadro_recebido(hwnd: HWND) {
    let mut g = QUADROS.lock().unwrap_or_else(|e| e.into_inner());
    for (h, p) in g.iter_mut() {
        if *h == hwnd {
            *p = false;
        }
    }
}
