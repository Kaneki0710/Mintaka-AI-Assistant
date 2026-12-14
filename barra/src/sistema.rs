//! Som (volume do Windows), internet (Wi-Fi/cabo) e bateria.
use windows::core::GUID;
use windows::Win32::Foundation::{BOOL, HANDLE};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager, NLM_CONNECTIVITY_IPV4_INTERNET, NLM_CONNECTIVITY_IPV6_INTERNET};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};

pub fn iniciar_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

thread_local! {
    // o controle de volume é criado uma vez só (criar de novo a cada movimento travava o arrastar)
    static VOLUME: std::cell::RefCell<Option<(IAudioEndpointVolume, std::time::Instant)>> = const { std::cell::RefCell::new(None) };
    static MICROFONE: std::cell::RefCell<Option<(IAudioEndpointVolume, std::time::Instant)>> = const { std::cell::RefCell::new(None) };
}

fn criar_volume(captura: bool) -> Option<IAudioEndpointVolume> {
    use windows::Win32::Media::Audio::eCapture;
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = en.GetDefaultAudioEndpoint(if captura { eCapture } else { eRender }, eConsole).ok()?;
        dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

/// Reaproveita o objeto por até 10 s (assim, se você trocar o fone/caixa de som, ele pega o novo logo).
fn guardado(chave: &'static std::thread::LocalKey<std::cell::RefCell<Option<(IAudioEndpointVolume, std::time::Instant)>>>, captura: bool) -> Option<IAudioEndpointVolume> {
    chave.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((v, t)) = c.as_ref() {
            if t.elapsed().as_secs() < 10 {
                return Some(v.clone());
            }
        }
        let novo = criar_volume(captura);
        *c = novo.clone().map(|v| (v, std::time::Instant::now()));
        novo
    })
}

fn volume_obj() -> Option<IAudioEndpointVolume> {
    guardado(&VOLUME, false)
}

/// (volume 0..1, mudo). None se não tem saída de som.
pub fn volume() -> Option<(f32, bool)> {
    let v = volume_obj()?;
    unsafe {
        let nivel = v.GetMasterVolumeLevelScalar().ok()?;
        let mudo = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        Some((nivel, mudo))
    }
}

pub fn definir_volume(nivel: f32) {
    if let Some(v) = volume_obj() {
        unsafe {
            let _ = v.SetMasterVolumeLevelScalar(nivel.clamp(0.0, 1.0), std::ptr::null());
            if nivel > 0.0 {
                let _ = v.SetMute(BOOL::from(false), std::ptr::null());
            }
        }
    }
}

pub fn alternar_mudo() {
    if let Some(v) = volume_obj() {
        unsafe {
            let m = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let _ = v.SetMute(BOOL::from(!m), std::ptr::null());
        }
    }
}

#[derive(Clone, PartialEq, Default)]
pub struct Rede {
    pub internet: bool,
    pub cabo: bool,    // ligado a alguma rede sem ser pelo Wi-Fi
    pub wifi: bool,
    pub nome: String,  // nome da rede Wi-Fi
    pub sinal: u32,    // 0..100
}

impl Rede {
    /// Conectado (Wi-Fi ou cabo), mas sem chegar na internet.
    pub fn sem_internet(&self) -> bool {
        !self.internet && (self.wifi || self.cabo)
    }
}

fn wifi_atual() -> Option<(String, u32)> {
    unsafe {
        let mut versao = 0u32;
        let mut h = HANDLE::default();
        if WlanOpenHandle(2, None, &mut versao, &mut h) != 0 {
            return None;
        }
        let mut res = None;
        let mut lista: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(h, None, &mut lista) == 0 && !lista.is_null() {
            let n = (*lista).dwNumberOfItems as usize;
            let itens = std::slice::from_raw_parts((*lista).InterfaceInfo.as_ptr(), n);
            for it in itens {
                if it.isState != wlan_interface_state_connected {
                    continue;
                }
                let guid: GUID = it.InterfaceGuid;
                let mut tam = 0u32;
                let mut dados: *mut std::ffi::c_void = std::ptr::null_mut();
                if WlanQueryInterface(h, &guid, wlan_intf_opcode_current_connection, None, &mut tam, &mut dados, None) == 0 && !dados.is_null() {
                    let at = &*(dados as *const WLAN_CONNECTION_ATTRIBUTES);
                    let ssid = &at.wlanAssociationAttributes.dot11Ssid;
                    let nome = String::from_utf8_lossy(&ssid.ucSSID[..(ssid.uSSIDLength as usize).min(32)]).to_string();
                    res = Some((nome, at.wlanAssociationAttributes.wlanSignalQuality));
                    WlanFreeMemory(dados);
                    break;
                }
            }
            WlanFreeMemory(lista as *const std::ffi::c_void);
        }
        WlanCloseHandle(h, None);
        res
    }
}

static REDE: std::sync::Mutex<Option<Rede>> = std::sync::Mutex::new(None);
static VIGIA_REDE: std::sync::Once = std::sync::Once::new();

/// Internet/Wi-Fi: o Windows demora para responder (até ~0,3 s), então isso roda numa thread
/// separada a cada 3 s e a barra só lê o último resultado (sem travar nada).
pub fn rede() -> Rede {
    VIGIA_REDE.call_once(|| {
        std::thread::spawn(|| {
            unsafe {
                let _ = CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            let mut volta = 0u32;
            loop {
                if volta % 5 == 0 {
                    let _ = redes_wifi();
                }
                volta = volta.wrapping_add(1);
                let r = rede_agora();
                if let Ok(mut g) = REDE.lock() {
                    *g = Some(r);
                }
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
        });
    });
    REDE.lock().ok().and_then(|g| g.clone()).unwrap_or(Rede { internet: true, ..Default::default() })
}

fn rede_agora() -> Rede {
    let con = unsafe {
        CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL)
            .ok()
            .and_then(|nlm| nlm.GetConnectivity().ok())
            .map(|c| c.0)
    };
    montar_rede(con, wifi_atual())
}

/// Junta o que o Windows diz da conexão (NLM_CONNECTIVITY; 0 = desconectado, None = não respondeu) com o Wi-Fi atual.
fn montar_rede(con: Option<i32>, wifi: Option<(String, u32)>) -> Rede {
    let internet = con.map(|c| c & (NLM_CONNECTIVITY_IPV4_INTERNET.0 | NLM_CONNECTIVITY_IPV6_INTERNET.0) != 0).unwrap_or(true);
    let cabo = wifi.is_none() && con.unwrap_or(0) != 0;
    match wifi {
        Some((nome, sinal)) => Rede { internet, cabo, wifi: true, nome, sinal },
        None => Rede { internet, cabo, ..Default::default() },
    }
}

/// (porcentagem, carregando). None se não tem bateria (PC de mesa).
pub fn bateria() -> Option<(u8, bool)> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    unsafe {
        let mut st: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut st) == 0 || st.BatteryFlag == 128 || st.BatteryFlag == 255 || st.BatteryLifePercent > 100 {
            return None;
        }
        Some((st.BatteryLifePercent, st.ACLineStatus == 1))
    }
}

// ------------------------------------------------------------------ microfone
fn microfone_obj() -> Option<IAudioEndpointVolume> {
    guardado(&MICROFONE, true)
}

/// Microfone mudo? None = sem microfone.
pub fn microfone_mudo() -> Option<bool> {
    let v = microfone_obj()?;
    unsafe { v.GetMute().ok().map(|b| b.as_bool()) }
}

pub fn alternar_microfone() {
    if let Some(v) = microfone_obj() {
        unsafe {
            let m = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let _ = v.SetMute(BOOL::from(!m), std::ptr::null());
        }
    }
}

// ------------------------------------------------------------------ Wi-Fi e Bluetooth (rádios)
/// Liga/desliga ou consulta um rádio. Roda numa thread própria (o Windows responde devagar).
fn com_radio<R>(wifi: bool, f: impl FnOnce(&windows::Devices::Radios::Radio) -> Option<R>) -> Option<R> {
    use windows::Devices::Radios::{Radio, RadioKind};
    unsafe {
        let _ = CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let alvo = if wifi { RadioKind::WiFi } else { RadioKind::Bluetooth };
    let lista = Radio::GetRadiosAsync().ok()?.get().ok()?;
    for r in &lista {
        if r.Kind().ok()? == alvo {
            return f(&r);
        }
    }
    None
}

/// Estado do rádio: Some(true) ligado, Some(false) desligado, None = o PC não tem.
pub fn radio_ligado(wifi: bool) -> Option<bool> {
    use windows::Devices::Radios::RadioState;
    std::thread::spawn(move || com_radio(wifi, |r| r.State().ok().map(|s| s == RadioState::On)))
        .join().ok().flatten()
}

pub fn definir_radio(wifi: bool, ligar: bool) -> bool {
    use windows::Devices::Radios::{Radio, RadioState};
    std::thread::spawn(move || {
        let _ = Radio::RequestAccessAsync().ok().and_then(|a| a.get().ok());
        com_radio(wifi, |r| {
            r.SetStateAsync(if ligar { RadioState::On } else { RadioState::Off }).ok()?.get().ok()?;
            Some(true)
        }).unwrap_or(false)
    }).join().unwrap_or(false)
}

// ------------------------------------------------------------------ redes Wi-Fi
#[derive(Clone)]
pub struct RedeWifi {
    pub nome: String,
    pub perfil: String,   // vazio = nunca conectou (precisa da senha nas configurações do Windows)
    pub sinal: u32,
    pub conectada: bool,
    pub protegida: bool,
    pub auth: i32,  // DOT11_AUTH_ALGORITHM (para montar o perfil quando precisa da senha)
    pub cifra: i32, // DOT11_CIPHER_ALGORITHM
}

/// O PC tem placa de Wi-Fi? (alguma interface WLAN, mesmo com o rádio desligado)
pub fn tem_wifi() -> bool {
    com_wlan(|_, _| ()).is_some()
}

fn com_wlan<R>(f: impl FnOnce(HANDLE, &GUID) -> R) -> Option<R> {
    unsafe {
        let mut versao = 0u32;
        let mut h = HANDLE::default();
        if WlanOpenHandle(2, None, &mut versao, &mut h) != 0 {
            return None;
        }
        let mut lista: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        let mut r = None;
        if WlanEnumInterfaces(h, None, &mut lista) == 0 && !lista.is_null() {
            if (*lista).dwNumberOfItems > 0 {
                let guid = (*lista).InterfaceInfo[0].InterfaceGuid;
                r = Some(f(h, &guid));
            }
            WlanFreeMemory(lista as *const std::ffi::c_void);
        }
        WlanCloseHandle(h, None);
        r
    }
}

/// Pede uma busca nova de redes (o resultado chega em uns 3 s).
pub fn procurar_redes() {
    com_wlan(|h, g| unsafe { WlanScan(h, g, None, None, None) });
}

static REDES: std::sync::Mutex<Vec<RedeWifi>> = std::sync::Mutex::new(Vec::new());

/// Última lista de redes que já sabemos (na hora, sem perguntar nada ao Windows).
pub fn redes_guardadas() -> Vec<RedeWifi> {
    REDES.lock().map(|g| g.clone()).unwrap_or_default()
}

/// Lista de redes que o Windows já conhece (rápido) — e guarda para a próxima vez.
pub fn redes_wifi() -> Vec<RedeWifi> {
    let v = redes_wifi_ler();
    if let Ok(mut g) = REDES.lock() {
        *g = v.clone();
    }
    v
}

fn redes_wifi_ler() -> Vec<RedeWifi> {
    com_wlan(|h, g| unsafe {
        let mut v: Vec<RedeWifi> = vec![];
        let mut lista: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        if WlanGetAvailableNetworkList(h, g, 0, None, &mut lista) == 0 && !lista.is_null() {
            let n = (*lista).dwNumberOfItems as usize;
            let itens = std::slice::from_raw_parts((*lista).Network.as_ptr(), n);
            for it in itens {
                let ssid = &it.dot11Ssid;
                let nome = String::from_utf8_lossy(&ssid.ucSSID[..(ssid.uSSIDLength as usize).min(32)]).to_string();
                if nome.is_empty() {
                    continue;
                }
                let fim = it.strProfileName.iter().position(|&c| c == 0).unwrap_or(256);
                let perfil = String::from_utf16_lossy(&it.strProfileName[..fim]);
                let conectada = it.dwFlags & 1 != 0;
                if let Some(x) = v.iter_mut().find(|x| x.nome == nome) {
                    // a mesma rede aparece 2x (com e sem perfil): junta
                    x.sinal = x.sinal.max(it.wlanSignalQuality);
                    x.conectada |= conectada;
                    if x.perfil.is_empty() {
                        x.perfil = perfil;
                    }
                    continue;
                }
                v.push(RedeWifi { nome, perfil, sinal: it.wlanSignalQuality, conectada, protegida: it.bSecurityEnabled.as_bool(),
                                 auth: it.dot11DefaultAuthAlgorithm.0, cifra: it.dot11DefaultCipherAlgorithm.0 });
            }
            WlanFreeMemory(lista as *const std::ffi::c_void);
        }
        v.sort_by(|a, b| b.conectada.cmp(&a.conectada).then(b.sinal.cmp(&a.sinal)));
        v.truncate(12);
        v
    }).unwrap_or_default()
}

/// Conecta numa rede que já tem senha salva. false = precisa da senha (abrir as configurações do Windows).
pub fn conectar_wifi(perfil: &str) -> bool {
    if perfil.is_empty() {
        return false;
    }
    let p: Vec<u16> = perfil.encode_utf16().chain(std::iter::once(0)).collect();
    com_wlan(|h, g| unsafe {
        let params = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: windows::core::PCWSTR(p.as_ptr()),
            pDot11Ssid: std::ptr::null_mut(),
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_any,
            dwFlags: 0,
        };
        WlanConnect(h, g, &params, None) == 0
    }).unwrap_or(false)
}

fn xml_escapar(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// Perfil do Windows (XML) para uma rede nova. None = segurança que o painel não faz (WEP, empresa).
fn perfil_xml(nome_perfil: &str, ssid: &str, auth: i32, cifra: i32, senha: &str) -> Option<String> {
    let aes_ou_tkip = if cifra == DOT11_CIPHER_ALGO_TKIP.0 { "TKIP" } else { "AES" };
    let (autent, cript) = match auth {
        1 if cifra == DOT11_CIPHER_ALGO_NONE.0 => ("open", "none"),
        4 => ("WPAPSK", aes_ou_tkip),
        7 => ("WPA2PSK", aes_ou_tkip),
        9 => ("WPA3SAE", "AES"),
        _ => return None,
    };
    let hex: String = ssid.bytes().map(|b| format!("{b:02X}")).collect();
    let chave = if autent == "open" { String::new() } else {
        format!("<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", xml_escapar(senha))
    };
    Some(format!(
        "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{}</name>\
         <SSIDConfig><SSID><hex>{hex}</hex><name>{}</name></SSID></SSIDConfig><connectionType>ESS</connectionType>\
         <connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>{autent}</authentication>\
         <encryption>{cript}</encryption><useOneX>false</useOneX></authEncryption>{chave}</security></MSM></WLANProfile>",
        xml_escapar(nome_perfil), xml_escapar(ssid)))
}

/// (estado da interface, rede atual)
fn estado_wlan(h: HANDLE, g: &GUID) -> (i32, String) {
    unsafe {
        let mut tam = 0u32;
        let mut dados: *mut std::ffi::c_void = std::ptr::null_mut();
        if WlanQueryInterface(h, g, wlan_intf_opcode_current_connection, None, &mut tam, &mut dados, None) == 0 && !dados.is_null() {
            let at = &*(dados as *const WLAN_CONNECTION_ATTRIBUTES);
            let ssid = &at.wlanAssociationAttributes.dot11Ssid;
            let r = (at.isState.0, String::from_utf8_lossy(&ssid.ucSSID[..(ssid.uSSIDLength as usize).min(32)]).to_string());
            WlanFreeMemory(dados);
            return r;
        }
        (wlan_interface_state_disconnected.0, String::new())
    }
}

/// Conecta numa rede nova (sem perfil salvo) com a senha digitada no painel. Demora alguns segundos:
/// chamar fora da thread da interface. Se não conectar, apaga o perfil (senha errada não fica salva).
/// A senha nunca vai para log.
/// O painel sabe criar o perfil dessa rede? (aberta, WPA, WPA2 ou WPA3 pessoal)
pub fn sabe_conectar(r: &RedeWifi) -> bool {
    perfil_xml("x", "x", r.auth, r.cifra, "").is_some()
}

pub fn conectar_com_senha(r: &RedeWifi, senha: &str) -> Result<(), String> {
    conectar_perfil_novo(&r.nome, r, senha)
}

fn conectar_perfil_novo(nome_perfil: &str, r: &RedeWifi, senha: &str) -> Result<(), String> {
    let precisa_senha = !(r.auth == 1 && r.cifra == DOT11_CIPHER_ALGO_NONE.0);
    if precisa_senha && !(8..=63).contains(&senha.chars().count()) {
        return Err("A senha precisa ter de 8 a 63 caracteres".into());
    }
    let xml = perfil_xml(nome_perfil, &r.nome, r.auth, r.cifra, senha)
        .ok_or_else(|| "Esse tipo de rede precisa das configurações do Windows".to_string())?;
    let xml16: Vec<u16> = xml.encode_utf16().chain(std::iter::once(0)).collect();
    let nome16: Vec<u16> = nome_perfil.encode_utf16().chain(std::iter::once(0)).collect();
    com_wlan(|h, g| unsafe {
        let mut motivo = 0u32;
        if WlanSetProfile(h, g, 0, windows::core::PCWSTR(xml16.as_ptr()), windows::core::PCWSTR::null(), BOOL::from(true), None, &mut motivo) != 0 {
            return Err("O Windows não aceitou essa rede".to_string());
        }
        let params = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: windows::core::PCWSTR(nome16.as_ptr()),
            pDot11Ssid: std::ptr::null_mut(),
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_any,
            dwFlags: 0,
        };
        let mut ok = false;
        if WlanConnect(h, g, &params, None) == 0 {
            // espera conectar (até ~20 s); se estava autenticando e caiu, a senha não serviu
            let mut tentou = false;
            for _ in 0..40 {
                std::thread::sleep(std::time::Duration::from_millis(500));
                let (st, ssid) = estado_wlan(h, g);
                if st == wlan_interface_state_connected.0 && ssid == r.nome {
                    ok = true;
                    break;
                }
                if tentou && st == wlan_interface_state_connected.0 {
                    break; // o Windows voltou para outra rede: essa não deu
                }
                if st == wlan_interface_state_associating.0 || st == wlan_interface_state_authenticating.0 {
                    tentou = true;
                } else if tentou && st != wlan_interface_state_discovering.0 {
                    break;
                }
            }
        }
        if ok {
            Ok(())
        } else {
            WlanDeleteProfile(h, g, windows::core::PCWSTR(nome16.as_ptr()), None);
            Err(if precisa_senha { "Senha incorreta (ou a rede recusou)".to_string() } else { "Não consegui conectar".to_string() })
        }
    }).unwrap_or_else(|| Err("Nenhuma placa de Wi-Fi".into()))
}

#[cfg(test)]
mod testes {
    #[test]
    fn perfil_wpa2_escapa_e_tem_hex() {
        let x = super::perfil_xml("A&B", "A&B", 7, 4, "s<e>nha\"").unwrap();
        assert!(x.contains("<name>A&amp;B</name>") && x.contains("<hex>412642</hex>"));
        assert!(x.contains("WPA2PSK") && x.contains("AES") && x.contains("s&lt;e&gt;nha&quot;"));
        assert!(super::perfil_xml("x", "x", 2, 1, "").is_none()); // WEP: não
        assert!(!super::perfil_xml("x", "x", 1, 0, "").unwrap().contains("sharedKey"));
    }

    #[test]
    fn conexao_automatica_muda_so_o_modo() {
        let x = super::perfil_xml("A", "A", 7, 4, "segredo12").unwrap().replace("</connectionMode>", "</connectionMode><autoSwitch>true</autoSwitch>");
        let m = super::xml_com_modo(&x, false).unwrap();
        assert!(m.contains("<connectionMode>manual</connectionMode><autoSwitch>false</autoSwitch>"));
        assert!(super::xml_com_modo(&x, true).is_none()); // já era automática
        assert_eq!(super::xml_com_modo(&m, true).unwrap(), x.replace("<autoSwitch>true", "<autoSwitch>false"));
    }

    #[test]
    fn sem_internet_so_quando_conectado() {
        let wifi = || Some(("Casa".to_string(), 80));
        assert!(super::montar_rede(Some(0x2), wifi()).sem_internet()); // Wi-Fi com rede local só
        assert!(super::montar_rede(Some(0), wifi()).sem_internet());
        assert!(!super::montar_rede(Some(0x40), wifi()).sem_internet());
        assert!(super::montar_rede(Some(0x2), None).sem_internet());   // cabo sem internet
        assert!(!super::montar_rede(Some(0), None).sem_internet());    // desconectado não é "sem internet"
        assert!(!super::montar_rede(None, wifi()).sem_internet());     // o Windows não respondeu: não acusa
    }
}

// ------------------------------------------------------------------ redes salvas (menu do botão direito)
/// O que o menu da rede precisa saber de um perfil salvo.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Perfil {
    pub automatica: bool, // conecta sozinho quando a rede está por perto
    pub fixo: bool,       // veio da política da empresa: o Windows não deixa mudar nem apagar
}

fn ler_perfil_xml(h: HANDLE, g: &GUID, perfil: &str) -> Option<(String, u32)> {
    let p: Vec<u16> = perfil.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut xml = windows::core::PWSTR::null();
        let mut flags = 0u32; // sem pedir a chave aberta: a senha vem (e volta) criptografada pelo Windows
        if WlanGetProfile(h, g, windows::core::PCWSTR(p.as_ptr()), None, &mut xml, Some(&mut flags), None) != 0 || xml.is_null() {
            return None;
        }
        let t = xml.to_string().ok();
        WlanFreeMemory(xml.0 as *const std::ffi::c_void);
        t.map(|t| (t, flags))
    }
}

/// Opções de uma rede salva (None = o perfil não existe mais). Fora da thread da interface.
pub fn perfil_rede(perfil: &str) -> Option<Perfil> {
    com_wlan(|h, g| ler_perfil_xml(h, g, perfil))?
        .map(|(xml, flags)| Perfil { automatica: !xml.contains("<connectionMode>manual<"), fixo: flags & WLAN_PROFILE_GROUP_POLICY != 0 })
}

/// Troca só o "conectar automaticamente" do perfil. None = já está assim ou o XML não tem o campo.
fn xml_com_modo(xml: &str, automatica: bool) -> Option<String> {
    let (de, para) = if automatica { ("manual", "auto") } else { ("auto", "manual") };
    let de = format!("<connectionMode>{de}</connectionMode>");
    if !xml.contains(&de) {
        return None;
    }
    let novo = xml.replacen(&de, &format!("<connectionMode>{para}</connectionMode>"), 1);
    // "trocar sozinho para uma rede melhor" só existe em rede automática
    Some(if automatica { novo } else { novo.replace("<autoSwitch>true</autoSwitch>", "<autoSwitch>false</autoSwitch>") })
}

/// Liga/desliga o "conectar automaticamente" de uma rede salva. Fora da thread da interface.
pub fn definir_automatica(perfil: &str, automatica: bool) -> bool {
    com_wlan(|h, g| {
        let Some((xml, flags)) = ler_perfil_xml(h, g, perfil) else { return false };
        let Some(novo) = xml_com_modo(&xml, automatica) else { return true };
        let xml16: Vec<u16> = novo.encode_utf16().chain(std::iter::once(0)).collect();
        let mut motivo = 0u32;
        unsafe { WlanSetProfile(h, g, flags, windows::core::PCWSTR(xml16.as_ptr()), windows::core::PCWSTR::null(), BOOL::from(true), None, &mut motivo) == 0 }
    }).unwrap_or(false)
}

/// Apaga uma rede salva (a senha vai junto). Fora da thread da interface.
pub fn esquecer_rede(perfil: &str) -> bool {
    let p: Vec<u16> = perfil.encode_utf16().chain(std::iter::once(0)).collect();
    com_wlan(|h, g| unsafe { WlanDeleteProfile(h, g, windows::core::PCWSTR(p.as_ptr()), None) == 0 }).unwrap_or(false)
}

/// Nome da segurança da rede, como o Windows mostra.
pub fn nome_seguranca(auth: i32) -> &'static str {
    match auth {
        1 => "Aberta",
        2 => "WEP",
        3 => "WPA-Empresa",
        4 => "WPA-Pessoal",
        6 => "WPA2-Empresa",
        7 => "WPA2-Pessoal",
        8 | 11 => "WPA3-Empresa",
        9 => "WPA3-Pessoal",
        10 => "Aberta (OWE)",
        _ => "Outra",
    }
}

pub fn desconectar_wifi() {
    com_wlan(|h, g| unsafe { WlanDisconnect(h, g, None) });
}

// ------------------------------------------------------------------ luz noturna (tela mais quente)
static LUZ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn luz_noturna() -> bool {
    LUZ.load(std::sync::atomic::Ordering::Relaxed)
}

/// Deixa as cores da tela mais quentes (menos azul) em todos os monitores. Desliga ao fechar a barra.
pub fn definir_luz_noturna(ligar: bool) {
    use windows_sys::Win32::Graphics::Gdi::*;
    unsafe extern "system" fn cada(mon: HMONITOR, _dc: HDC, _r: *mut windows_sys::Win32::Foundation::RECT, lp: windows_sys::Win32::Foundation::LPARAM) -> windows_sys::Win32::Foundation::BOOL {
        let ligar = lp != 0;
        let mut mi: MONITORINFOEXW = std::mem::zeroed();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(mon, &mut mi as *mut _ as *mut MONITORINFO) == 0 {
            return 1;
        }
        let dc = CreateDCW(mi.szDevice.as_ptr(), mi.szDevice.as_ptr(), std::ptr::null(), std::ptr::null());
        if dc == 0 {
            return 1;
        }
        // tenta forte; se o Windows recusar (limite de segurança), tenta mais leve
        for (g, b) in if ligar { vec![(0.86f32, 0.68f32), (0.9, 0.78), (0.94, 0.86)] } else { vec![(1.0, 1.0)] } {
            let mut rampa = [0u16; 768];
            for i in 0..256 {
                let v = (i * 257) as f32;
                rampa[i] = v as u16;
                rampa[256 + i] = (v * g) as u16;
                rampa[512 + i] = (v * b) as u16;
            }
            if windows_sys::Win32::UI::ColorSystem::SetDeviceGammaRamp(dc, rampa.as_ptr() as *const _) != 0 {
                break;
            }
        }
        DeleteDC(dc);
        1
    }
    unsafe {
        EnumDisplayMonitors(0, std::ptr::null(), Some(cada), ligar as isize);
    }
    LUZ.store(ligar, std::sync::atomic::Ordering::Relaxed);
}

// ------------------------------------------------------------------ economia de energia
const ECONOMIA: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);
const EQUILIBRADO: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
static PLANO_ANTES: std::sync::Mutex<Option<u128>> = std::sync::Mutex::new(None);

fn plano_atual() -> Option<windows_sys::core::GUID> {
    use windows_sys::Win32::System::Power::PowerGetActiveScheme;
    unsafe {
        let mut p: *mut windows_sys::core::GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(0, &mut p) != 0 || p.is_null() {
            return None;
        }
        let g = *p;
        windows_sys::Win32::Foundation::LocalFree(p as _);
        Some(g)
    }
}

fn guid_u128(g: &windows_sys::core::GUID) -> u128 {
    ((g.data1 as u128) << 96) | ((g.data2 as u128) << 80) | ((g.data3 as u128) << 64) | u64::from_be_bytes(g.data4) as u128
}

pub fn economia() -> bool {
    plano_atual().map(|g| guid_u128(&g) == guid_u128(&ECONOMIA)).unwrap_or(false)
}

pub fn alternar_economia() {
    use windows_sys::Win32::System::Power::PowerSetActiveScheme;
    unsafe {
        if economia() {
            let antes = PLANO_ANTES.lock().ok().and_then(|g| *g);
            let volta = antes.map(windows_sys::core::GUID::from_u128).unwrap_or(EQUILIBRADO);
            PowerSetActiveScheme(0, &volta);
        } else {
            if let (Some(g), Ok(mut a)) = (plano_atual(), PLANO_ANTES.lock()) {
                *a = Some(guid_u128(&g));
            }
            PowerSetActiveScheme(0, &ECONOMIA);
        }
    }
}

#[cfg(test)]
mod testes_pc {
    /// Mostra o que este PC tem (rodar com `cargo test -- --ignored --nocapture placas`).
    #[test]
    #[ignore]
    fn placas() {
        super::iniciar_com();
        println!("wifi={} radio_wifi={:?} radio_bt={:?}", super::tem_wifi(), super::radio_ligado(true), super::radio_ligado(false));
        let r = super::rede_agora();
        println!("conectado={} internet={}", r.wifi, r.internet);
    }
}
