//! Wayland data device handling for clipboard paste and APK/file drag-and-drop.
use super::wl_ffi::{WlDataDeviceListener, WlDataOfferListener};
use super::wl_ipc::FromUi;
use super::wl_ui::{st, UiState};
use std::ffi::{c_char, c_void, CStr, CString};
use std::time::{Duration, Instant};

pub(super) struct OfferInfo {
    pub(super) mime_text: Option<CString>,
    pub(super) has_uri: bool,
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn parse_uri_list(data: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(data)
        .lines()
        .filter_map(|l| {
            let t = l.trim();
            if t.is_empty() || t.starts_with('#') {
                return None;
            }
            let p = t.strip_prefix("file://localhost").or_else(|| t.strip_prefix("file://"))?;
            if !p.starts_with('/') {
                return None;
            }
            Some(percent_decode(p))
        })
        .collect()
}

pub(super) unsafe fn destroy_offer(s: &mut UiState, offer: *mut c_void) {
    if offer.is_null() {
        return;
    }
    s.offers.remove(&(offer as usize));
    s.wl.destroy_req(offer, 2);
}

pub(super) unsafe fn read_offer(s: &mut UiState, offer: *mut c_void, mime: &CStr) -> Option<Vec<u8>> {
    let mut fds = [-1i32; 2];
    if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) != 0 {
        return None;
    }
    s.wl.offer_receive(offer, mime.as_ptr(), fds[1]);
    libc::close(fds[1]);
    (s.wl.display_flush)(s.display);
    let mut out = Vec::new();
    let deadline = Instant::now() + Duration::from_millis(150);
    let mut buf = [0u8; 4096];
    loop {
        let mut pfd = libc::pollfd { fd: fds[0], events: libc::POLLIN, revents: 0 };
        let left = deadline.saturating_duration_since(Instant::now()).as_millis() as i32;
        if left <= 0 || libc::poll(&mut pfd, 1, left) <= 0 {
            break;
        }
        let n = libc::read(fds[0], buf.as_mut_ptr() as *mut c_void, buf.len());
        if n <= 0 || out.len() + n as usize > 65536 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    libc::close(fds[0]);
    (!out.is_empty()).then_some(out)
}

unsafe extern "C" fn on_dd_offer(data: *mut c_void, _: *mut c_void, offer: *mut c_void) {
    let s = st(data);
    s.offers.insert(offer as usize, OfferInfo { mime_text: None, has_uri: false });
    (s.wl.proxy_add_listener)(offer, &DATA_OFFER_LISTENER as *const _ as *const c_void, data);
}

unsafe extern "C" fn on_offer_mime(data: *mut c_void, offer: *mut c_void, mime: *const c_char) {
    let s = st(data);
    let m = CStr::from_ptr(mime).to_str().unwrap_or("");
    if let Some(info) = s.offers.get_mut(&(offer as usize)) {
        if m == "text/uri-list" {
            info.has_uri = true;
        }
        if matches!(m, "text/plain;charset=utf-8" | "UTF8_STRING" | "text/plain") && info.mime_text.is_none() {
            info.mime_text = CString::new(m).ok();
        }
    }
}

unsafe extern "C" fn on_offer_u32(_: *mut c_void, _: *mut c_void, _: u32) {}

unsafe extern "C" fn on_dd_enter(
    data: *mut c_void, _: *mut c_void, serial: u32, _: *mut c_void, _: i32, _: i32, offer: *mut c_void,
) {
    let s = st(data);
    let old = std::mem::replace(&mut s.dnd_offer, offer);
    if old != offer {
        destroy_offer(s, old);
    }
    s.dnd_serial = serial;
    if !offer.is_null() {
        let ok = s.offers.get(&(offer as usize)).is_some_and(|i| i.has_uri);
        s.wl.offer_accept(offer, serial, if ok { c"text/uri-list".as_ptr() } else { std::ptr::null() });
        if ok {
            s.wl.offer_set_actions(offer, 1, 1);
        }
    }
}

unsafe extern "C" fn on_dd_leave(data: *mut c_void, _: *mut c_void) {
    let s = st(data);
    let old = std::mem::replace(&mut s.dnd_offer, std::ptr::null_mut());
    destroy_offer(s, old);
}

unsafe extern "C" fn on_dd_motion(_: *mut c_void, _: *mut c_void, _: u32, _: i32, _: i32) {}

unsafe extern "C" fn on_dd_drop(data: *mut c_void, _: *mut c_void) {
    let s = st(data);
    let off = std::mem::replace(&mut s.dnd_offer, std::ptr::null_mut());
    if off.is_null() {
        return;
    }
    if s.offers.get(&(off as usize)).is_some_and(|i| i.has_uri) {
        if let Some(bytes) = read_offer(s, off, c"text/uri-list") {
            s.wl.offer_finish(off);
            for path in parse_uri_list(&bytes) {
                if std::path::Path::new(&path).exists() {
                    s.send(&FromUi::DropFile(path));
                }
            }
        }
    }
    destroy_offer(s, off);
}

unsafe extern "C" fn on_dd_sel(data: *mut c_void, _: *mut c_void, offer: *mut c_void) {
    let s = st(data);
    let old = std::mem::replace(&mut s.selection_offer, offer);
    if old != offer {
        destroy_offer(s, old);
    }
}

pub(super) static DATA_DEVICE_LISTENER: WlDataDeviceListener = WlDataDeviceListener {
    data_offer: on_dd_offer,
    enter: on_dd_enter,
    leave: on_dd_leave,
    motion: on_dd_motion,
    drop: on_dd_drop,
    selection: on_dd_sel,
};

static DATA_OFFER_LISTENER: WlDataOfferListener = WlDataOfferListener {
    offer: on_offer_mime,
    source_actions: on_offer_u32,
    action: on_offer_u32,
};

#[cfg(test)]
mod tests {
    use super::parse_uri_list;

    #[test]
    fn parses_file_uris_with_escapes_and_comments() {
        let raw = b"# comment\r\nfile:///tmp/my%20app.apk\r\nfile://localhost/home/a%2Bb.apk\nhttps://example.com/a.apk\n\n";
        assert_eq!(parse_uri_list(raw), vec!["/tmp/my app.apk", "/home/a+b.apk"]);
    }
}
