//! Coisas do Explorer: a lista de TODOS os apps (igual ao "Todos os apps" do Windows, inclusive os da
//! Microsoft Store, como WhatsApp e Calculadora) e o ícone de verdade de qualquer coisa, no tamanho certo.

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::SIZE;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::Shell::*;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Um app ou atalho como o Explorer mostra. `alvo` = "programa|argumentos" em minúsculas ("" = não dá para saber).
#[derive(Clone)]
pub struct Bruto {
    pub nome: String,
    pub caminho: String,
    pub alvo: String,
}

const ALVO: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25), pid: 2 };
const ARGUMENTOS: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x436F2667_14E2_4FEB_B30A_146C53B5B674), pid: 100 };

unsafe fn texto_com(t: windows::core::Result<windows::core::PWSTR>) -> String {
    let Ok(p) = t else { return String::new() };
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as _));
    s
}

unsafe fn alvo_de(it: &IShellItem) -> String {
    let Ok(i2) = it.cast::<IShellItem2>() else { return String::new() };
    let a = texto_com(i2.GetString(&ALVO));
    if a.is_empty() { a } else { format!("{a}|{}", texto_com(i2.GetString(&ARGUMENTOS))).to_lowercase() }
}

/// Lê um atalho (.lnk, .url): nome no idioma do Windows e para onde ele aponta.
pub fn atalho(caminho: &std::path::Path) -> Option<Bruto> {
    let c = caminho.to_string_lossy().to_string();
    let nome = caminho.file_stem()?.to_string_lossy().to_string();
    if caminho.extension().is_some_and(|e| e.eq_ignore_ascii_case("url")) {
        let txt = String::from_utf8_lossy(&std::fs::read(caminho).ok()?).to_string();
        let alvo = txt.lines().find_map(|l| l.trim().strip_prefix("URL=").map(|u| u.trim().to_lowercase()))?;
        return Some(Bruto { nome, caminho: c, alvo });
    }
    unsafe {
        let p = w(&c);
        let it = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(p.as_ptr()), None).ok()?;
        let local = texto_com(it.GetDisplayName(SIGDN_NORMALDISPLAY));
        // com as extensões à mostra no Explorer o nome vem com ".lnk"
        let local = local.strip_suffix(".lnk").unwrap_or(&local).to_string();
        Some(Bruto { nome: if local.is_empty() { nome } else { local }, caminho: c, alvo: alvo_de(&it) })
    }
}

/// "shell:Desktop" vira a pasta de verdade (mesmo que ela tenha mudado de disco).
pub fn caminho_real(p: &str) -> Option<std::path::PathBuf> {
    if !p.starts_with("shell:") {
        return (!p.trim().is_empty()).then(|| p.trim().into());
    }
    unsafe {
        let p = w(p);
        let it = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(p.as_ptr()), None).ok()?;
        let c = texto_com(it.GetDisplayName(SIGDN_FILESYSPATH));
        (!c.is_empty()).then(|| c.into())
    }
}

/// Todos os apps do Windows (a mesma lista do "Todos os apps", com os da Microsoft Store).
pub fn todos_os_apps() -> Vec<Bruto> {
    let mut v = vec![];
    unsafe {
        let pasta = w("shell:AppsFolder");
        let Ok(raiz) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(pasta.as_ptr()), None) else { return v };
        let Ok(en) = raiz.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return v };
        loop {
            let mut itens: [Option<IShellItem>; 16] = Default::default();
            let mut n = 0u32;
            if en.Next(&mut itens, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            for it in itens.iter().take(n as usize).flatten() {
                let (nome, id) = (texto_com(it.GetDisplayName(SIGDN_NORMALDISPLAY)), texto_com(it.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)));
                if nome.is_empty() || id.is_empty() || id.starts_with("http") {
                    continue;
                }
                // sem o alvo, o próprio endereço já diz se é manual (.chm, .pdf) ou desinstalador
                let alvo = match alvo_de(it) { a if a.is_empty() => id.to_lowercase(), a => a };
                v.push(Bruto { nome, caminho: format!("shell:AppsFolder\\{id}"), alvo });
            }
        }
    }
    v
}

/// Ícone de verdade (arquivo, atalho ou app da Store) já no tamanho pedido, liso. 0 se não achar.
pub fn icone(caminho: &str, tam: i32) -> isize {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};
    unsafe {
        let p = w(caminho);
        let Ok(it) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(p.as_ptr()), None) else { return 0 };
        let Ok(f) = it.cast::<IShellItemImageFactory>() else { return 0 };
        let Ok(hb) = f.GetImage(SIZE { cx: tam, cy: tam }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK) else { return 0 };
        let hb = hb.0 as isize;
        let mut bm: BITMAP = std::mem::zeroed();
        GetObjectW(hb, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _);
        let (bw, bh) = (bm.bmWidth.max(1), bm.bmHeight.abs().max(1));
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = bw;
        bi.bmiHeader.biHeight = -bh;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut px = vec![0u32; (bw * bh) as usize];
        let dc = GetDC(0);
        GetDIBits(dc, hb, 0, bh as u32, px.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS);
        DeleteObject(hb);
        // o ícone do Windows quer a cor "normal" (não pré-multiplicada); sem alfa nenhum = tudo opaco
        let tem_alfa = px.iter().any(|v| v >> 24 != 0);
        let pre = tem_alfa && px.iter().all(|v| {
            let a = v >> 24;
            ((v >> 16) & 0xff) <= a && ((v >> 8) & 0xff) <= a && (v & 0xff) <= a
        });
        for v in px.iter_mut() {
            let a = if tem_alfa { *v >> 24 } else { 255 };
            if pre && a > 0 && a < 255 {
                let d = |s: u32| ((((*v >> s) & 0xff) * 255 / a).min(255)) << s;
                *v = (a << 24) | d(16) | d(8) | d(0);
            } else {
                *v = (a << 24) | (*v & 0xffffff);
            }
        }
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let cor = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, 0, 0);
        ReleaseDC(0, dc);
        if cor == 0 || bits.is_null() {
            return 0;
        }
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
        let mascara = CreateBitmap(bw, bh, 1, 1, std::ptr::null());
        let ii = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mascara, hbmColor: cor };
        let h = CreateIconIndirect(&ii);
        DeleteObject(cor);
        DeleteObject(mascara);
        h
    }
}
