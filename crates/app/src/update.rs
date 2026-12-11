//! GitHub'daki son sürümü sorar. Hiçbir şey indirmez ya da çalıştırmaz;
//! yalnızca sürüm sayfasını tarayıcıda açar.
use crate::controls::wide;
use ac_core::update::{Release, parse_version};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows::Data::Json::JsonObject;
use windows::core::HSTRING;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub const REPOSITORY: &str = "umutlab/UMTClicker";
/// Bundan büyük yanıt okunmaz.
const LIMIT: usize = 256 * 1024;
const TIMEOUT_MS: i32 = 10_000;

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: tutamaç bu yapıya ait.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn parse_response(json: &str) -> Option<Release> {
    let object = JsonObject::Parse(&HSTRING::from(json)).ok()?;
    let text = |name: &str| object.GetNamedString(&HSTRING::from(name)).ok();
    let tag = text("tag_name")?.to_string_lossy();
    // Notsuz sürümde alan `null` gelir.
    let body = text("body").map_or_else(String::new, |b| b.to_string_lossy());
    Release::new(&tag, &body)
}

/// Yalnızca 404 "sürüm yok" demektir; diğer her şey başarısız denetimdir.
fn outcome(status: u32, body: &[u8]) -> Option<Option<Release>> {
    match status {
        200 => std::str::from_utf8(body)
            .ok()
            .and_then(parse_response)
            .map(Some),
        404 => Some(None),
        _ => None,
    }
}

/// `None`: denetlenemedi. `Some(None)`: yayımlanmış sürüm yok.
pub fn fetch(repository: &str) -> Option<Option<Release>> {
    let agent = wide("UMTClicker");
    let host = wide("api.github.com");
    let path = wide(&format!("/repos/{repository}/releases/latest"));
    let verb = wide("GET");
    // GitHub'ın önerdiği başlıklar; sürüm sabitlenince yanıt biçimi değişmez.
    let headers = wide("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28");
    // SAFETY: dizgeler sıfır sonlu ve çağrılar boyunca yaşıyor; tamponlar
    // boyutlarıyla veriliyor.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
        let connection = Handle::new(WinHttpConnect(
            session.0,
            host.as_ptr(),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ))?;
        // Sertifika denetimi varsayılan olarak açıktır ve değiştirilmez.
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        // `u32::MAX`: başlık dizgesi sıfır sonludur.
        if WinHttpSendRequest(request.0, headers.as_ptr(), u32::MAX, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return None;
        }
        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        let read = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        );
        if read == 0 {
            return None;
        }
        let mut body = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let mut count = 0;
            let ok = WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut count,
            );
            if ok == 0 {
                return None;
            }
            if count == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..count as usize]);
            if body.len() > LIMIT {
                return None;
            }
        }
        outcome(status, &body)
    }
}

/// Adres yanıttan alınmaz: sabit depo ve doğrulanmış sürüm adından kurulur.
fn page_url(tag: &str) -> Option<String> {
    parse_version(tag)?;
    Some(format!(
        "https://github.com/{REPOSITORY}/releases/tag/{tag}"
    ))
}

/// Sayfayı Gezgin üzerinden açar: uygulama yönetici olsa da tarayıcı olmaz.
/// Kabuk kendi mesaj döngüsünü çalıştırabilir; arayüzü kilitlememesi için
/// ayrı iş parçacığında çağrılır.
pub fn open_page(tag: &str) {
    let Some(url) = page_url(tag) else {
        return;
    };
    // İş parçacığı açılamazsa düğmeye yeniden basılabilir.
    let _ = std::thread::Builder::new().spawn(move || open(&url));
}

fn open(url: &str) {
    let mut directory = [0u16; 260];
    // SAFETY: tampon boyutu doğru veriliyor.
    let len = unsafe { GetWindowsDirectoryW(directory.as_mut_ptr(), directory.len() as u32) };
    if len == 0 || len as usize >= directory.len() {
        return;
    }
    let explorer = format!(
        "{}\\explorer.exe",
        String::from_utf16_lossy(&directory[..len as usize])
    );
    let (verb, file, parameters) = (wide("open"), wide(&explorer), wide(url));
    // SAFETY: sıfır sonlu dizgeler çağrı boyunca yaşıyor; COM bu iş
    // parçacığında bir kez başlatılır ve iş parçacığıyla sona erer.
    unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_version_and_notes_from_a_github_response() {
        let json = r#"{"tag_name":"v0.3.0","body":"- Yeni \"güncelleme\" bildirimi\r\n- F6","html_url":"https://evil.example"}"#;
        let release = parse_response(json).unwrap();
        assert_eq!(release.tag, "v0.3.0");
        assert_eq!(release.notes, ["• Yeni \"güncelleme\" bildirimi", "• F6"]);
        assert_eq!(
            parse_response(r#"{"tag_name":"v0.3.0","body":null}"#)
                .unwrap()
                .notes
                .len(),
            0
        );
        for bad in [
            "",
            "[]",
            "{}",
            r#"{"tag_name":5}"#,
            r#"{"tag_name":"nightly"}"#,
        ] {
            assert_eq!(parse_response(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_failed_reply_is_not_taken_as_up_to_date() {
        let ok = br#"{"tag_name":"v0.3.0","body":""}"#;
        assert_eq!(outcome(200, ok).unwrap().unwrap().tag, "v0.3.0");
        // Henüz sürüm yok.
        assert_eq!(outcome(404, b""), Some(None));
        // Sınır, sunucu ya da vekil hatası: eldeki bilgi korunur, yeniden denenir.
        for status in [403, 407, 429, 500, 503] {
            assert_eq!(outcome(status, ok), None, "{status}");
        }
        assert_eq!(outcome(200, b"<html>"), None);
        assert_eq!(outcome(200, &[0xFF]), None);
    }

    #[test]
    fn download_page_is_built_from_a_checked_tag_only() {
        assert_eq!(
            page_url("v0.3.0").as_deref(),
            Some("https://github.com/umutlab/UMTClicker/releases/tag/v0.3.0")
        );
        assert_eq!(page_url("v1\" & calc"), None);
    }

    #[test]
    #[ignore = "ağ gerektirir"]
    fn fetches_a_public_release_over_https() {
        let release = fetch("rust-lang/rust").expect("yanıt yok");
        assert!(release.is_some());
    }
}
