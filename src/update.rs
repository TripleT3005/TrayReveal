use std::ffi::c_void;
use std::ptr;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde_json::Value;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::wide::to_wide;

// Constants
const HOST: &str = "api.github.com";
const GITHUB_PREFIX: &str = "https://github.com/";
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const ACCEPT_HEADER: &str = "Accept: application/vnd.github+json";
pub const RELEASES_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
const RELEASE_URL_PREFIX: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/");
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const FIRST_DELAY: Duration = Duration::from_secs(60);
const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const TIMEOUT_MS: i32 = 15_000;
const MAX_RESPONSE: usize = 512 * 1024;
const STATUS_OK: u32 = 200;

// Types
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub url: String,
}

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

static AVAILABLE: Mutex<Option<Release>> = Mutex::new(None);

// Checking
pub fn spawn(window: HWND, message: u32, enabled: fn() -> bool) {
    let window = window as usize;
    thread::spawn(move || {
        thread::sleep(FIRST_DELAY);
        loop {
            if enabled()
                && let Some(release) =
                    fetch_latest().filter(|release| is_newer(&release.version, CURRENT_VERSION))
            {
                if let Ok(mut available) = AVAILABLE.lock() {
                    *available = Some(release);
                }
                unsafe {
                    PostMessageW(window as HWND, message, 0, 0);
                }
            }
            thread::sleep(INTERVAL);
        }
    });
}

pub fn available() -> Option<Release> {
    AVAILABLE.lock().ok()?.clone()
}

fn fetch_latest() -> Option<Release> {
    parse_release(&request()?)
}

fn request() -> Option<String> {
    let agent = to_wide(&format!("TrayReveal/{CURRENT_VERSION}"));
    let session = Handle(unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        )
    });
    if session.0.is_null() {
        return None;
    }
    unsafe {
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
    }
    let host = to_wide(HOST);
    let connection =
        Handle(unsafe { WinHttpConnect(session.0, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0) });
    if connection.0.is_null() {
        return None;
    }
    let verb = to_wide("GET");
    let path = to_wide(&api_path()?);
    let request = Handle(unsafe {
        WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    if request.0.is_null() {
        return None;
    }
    let header = to_wide(ACCEPT_HEADER);
    let sent = unsafe {
        WinHttpAddRequestHeaders(
            request.0,
            header.as_ptr(),
            u32::MAX,
            WINHTTP_ADDREQ_FLAG_ADD,
        );
        WinHttpSendRequest(request.0, ptr::null(), 0, ptr::null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(request.0, ptr::null_mut()) != 0
    };
    if !sent || status_code(&request)? != STATUS_OK {
        return None;
    }
    let mut body = Vec::new();
    loop {
        let mut available = 0_u32;
        if unsafe { WinHttpQueryDataAvailable(request.0, &raw mut available) } == 0
            || available == 0
        {
            break;
        }
        let start = body.len();
        body.resize(start + available as usize, 0);
        let mut read = 0_u32;
        if unsafe {
            WinHttpReadData(
                request.0,
                body[start..].as_mut_ptr().cast(),
                available,
                &raw mut read,
            )
        } == 0
        {
            return None;
        }
        body.truncate(start + read as usize);
        if body.len() > MAX_RESPONSE {
            return None;
        }
    }
    String::from_utf8(body).ok()
}

fn status_code(request: &Handle) -> Option<u32> {
    let mut status = 0_u32;
    let mut length = u32::try_from(size_of::<u32>()).ok()?;
    let found = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&raw mut status).cast(),
            &raw mut length,
            ptr::null_mut(),
        )
    };
    (found != 0).then_some(status)
}

fn api_path() -> Option<String> {
    let repository = REPOSITORY.strip_prefix(GITHUB_PREFIX)?;
    Some(format!("/repos/{repository}/releases/latest"))
}

// Parsing
fn parse_release(body: &str) -> Option<Release> {
    let release: Value = serde_json::from_str(body).ok()?;
    let version = release.get("tag_name")?.as_str()?;
    let version = version.strip_prefix('v').unwrap_or(version).to_owned();
    let url = release
        .get("html_url")
        .and_then(Value::as_str)
        // Only links to this repository's releases are opened, whatever the response contains.
        .filter(|url| url.starts_with(RELEASE_URL_PREFIX))
        .map_or_else(|| RELEASES_URL.to_owned(), str::to_owned);
    Some(Release { version, url })
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

fn parse_version(version: &str) -> Option<[u32; 3]> {
    if version.contains('-') {
        return None;
    }
    let mut parts = version.split('.').map(str::parse::<u32>);
    let version = [
        parts.next()?.ok()?,
        parts.next().unwrap_or(Ok(0)).ok()?,
        parts.next().unwrap_or(Ok(0)).ok()?,
    ];
    parts.next().is_none().then_some(version)
}

// Tests
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_release_from_the_json() {
        let url = format!("{RELEASE_URL_PREFIX}tag/v1.2.0");
        let json = format!(
            r#"{{"author": {{"html_url": "https://github.com/someone", "tag_name": "v9.9.9"}},
                "html_url" : "{url}", "tag_name":"v1.2.0", "name": "A \"quoted\" é"}}"#
        );
        let expected = Release {
            version: "1.2.0".to_owned(),
            url,
        };
        assert_eq!(parse_release(&json), Some(expected));
    }

    #[test]
    fn falls_back_to_the_releases_page_for_foreign_links() {
        let json = r#"{"tag_name": "1.2.0", "html_url": "https://example.com/releases/"}"#;
        let release = parse_release(json).expect("the release has a tag");
        assert_eq!(release.version, "1.2.0");
        assert_eq!(release.url, RELEASES_URL);
    }

    #[test]
    fn rejects_invalid_or_incomplete_json() {
        assert_eq!(parse_release(""), None);
        assert_eq!(parse_release(r#"{"tag_name": "v1.2.0""#), None);
        assert_eq!(parse_release(r#"{"name": "v1.2.0"}"#), None);
        assert_eq!(parse_release(r#"{"tag_name": 120}"#), None);
        assert_eq!(parse_release(r#"["tag_name", "v1.2.0"]"#), None);
    }

    #[test]
    fn builds_the_api_path_from_the_repository() {
        let path = api_path().expect("the repository is on GitHub");
        assert!(path.starts_with("/repos/"));
        assert!(path.ends_with("/releases/latest"));
        assert_eq!(path.matches('/').count(), 5);
    }

    #[test]
    #[ignore = "needs network access"]
    fn fetches_the_latest_release() {
        let release = fetch_latest().expect("the latest release can be fetched");
        assert!(parse_version(&release.version).is_some());
        assert!(release.url.starts_with(RELEASE_URL_PREFIX));
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("1.1.0", "1.0.0"));
        assert!(is_newer("2.0", "1.9.9"));
        assert!(is_newer("1.0.10", "1.0.9"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("0.9.0", "1.0.0"));
        assert!(!is_newer("1.1.0-beta.1", "1.0.0"));
        assert!(!is_newer("garbage", "1.0.0"));
    }
}
