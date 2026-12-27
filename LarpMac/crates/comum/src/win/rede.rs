//! Minimal HTTP(S) GET over WinHTTP (no external crates): returns the raw
//! body bytes. Used by Weather (Open-Meteo), Maps (OpenStreetMap tiles /
//! Nominatim). Signatures verified against windows 0.58 bindings — note
//! WinHttpOpen/Connect/OpenRequest return raw HINTERNET pointers there.

use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_INTERNET_SCHEME_HTTPS, WINHTTP_OPEN_REQUEST_FLAGS, URL_COMPONENTS,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn puxar(url: &str) -> Option<Vec<u8>> {
    unsafe {
        let agente = wide("LarpMac/1.0");
        let sessao = WinHttpOpen(PCWSTR(agente.as_ptr()), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        if sessao.is_null() {
            return None;
        }
        let resultado = (|| -> Option<Vec<u8>> {
            // crack the URL into host / path / extra
            let urlw = wide(url);
            let url_slice = &urlw[..urlw.len().saturating_sub(1)];
            let mut comp = URL_COMPONENTS::default();
            comp.dwStructSize = std::mem::size_of::<URL_COMPONENTS>() as u32;
            let mut host_buf = vec![0u16; 512];
            let mut path_buf = vec![0u16; 4096];
            comp.lpszHostName = windows::core::PWSTR(host_buf.as_mut_ptr());
            comp.dwHostNameLength = host_buf.len() as u32;
            comp.lpszUrlPath = windows::core::PWSTR(path_buf.as_mut_ptr());
            comp.dwUrlPathLength = path_buf.len() as u32;
            if WinHttpCrackUrl(url_slice, 0, &mut comp).is_err() {
                return None;
            }
            let seco = comp.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS || url.to_ascii_lowercase().starts_with("https://");
            let porta: u16 = if comp.nPort != 0 { comp.nPort } else if seco { 443 } else { 80 };
            let host = String::from_utf16_lossy(&host_buf[..(comp.dwHostNameLength as usize).min(host_buf.len())]);
            let hostw = wide(&host);
            let conn = WinHttpConnect(sessao, PCWSTR(hostw.as_ptr()), porta, 0);
            if conn.is_null() {
                return None;
            }
            let verbo = wide("GET");
            let path = String::from_utf16_lossy(&path_buf[..(comp.dwUrlPathLength as usize).min(path_buf.len())]);
            let mut caminho = if path.is_empty() { "/".to_string() } else { path };
            let extra_len = comp.dwExtraInfoLength as usize;
            if extra_len > 0 && !comp.lpszExtraInfo.0.is_null() {
                let extra = std::slice::from_raw_parts(comp.lpszExtraInfo.0, extra_len);
                caminho.push_str(&String::from_utf16_lossy(extra));
            }
            let camiw = wide(&caminho);
            let flags = if seco { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let req = WinHttpOpenRequest(
                conn,
                PCWSTR(verbo.as_ptr()),
                PCWSTR(camiw.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            );
            if req.is_null() {
                let _ = WinHttpCloseHandle(conn);
                return None;
            }
            let _ = WinHttpSendRequest(req, None, None, 0, 0, 0);
            if WinHttpReceiveResponse(req, std::ptr::null_mut()).is_err() {
                let _ = WinHttpCloseHandle(req);
                let _ = WinHttpCloseHandle(conn);
                return None;
            }
            let mut corpo: Vec<u8> = Vec::new();
            loop {
                let mut disponivel: u32 = 0;
                if WinHttpQueryDataAvailable(req, &mut disponivel).is_err() || disponivel == 0 {
                    break;
                }
                let mut buf = vec![0u8; disponivel as usize];
                let mut lido: u32 = 0;
                if WinHttpReadData(req, buf.as_mut_ptr() as *mut core::ffi::c_void, disponivel, &mut lido).is_err() {
                    break;
                }
                buf.truncate(lido as usize);
                corpo.extend_from_slice(&buf);
                if corpo.len() > 16 * 1024 * 1024 {
                    break;
                }
            }
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            Some(corpo)
        })();
        let _ = WinHttpCloseHandle(sessao);
        resultado
    }
}

pub fn http_get(url: &str) -> Option<Vec<u8>> {
    puxar(url).filter(|b| !b.is_empty())
}

/// Raw-body alias used by the Maps tile fetcher.
pub fn http_get_binario(url: &str) -> Option<Vec<u8>> {
    http_get(url)
}

pub fn http_get_texto(url: &str) -> Option<String> {
    http_get(url).map(|b| String::from_utf8_lossy(&b).into_owned())
}
