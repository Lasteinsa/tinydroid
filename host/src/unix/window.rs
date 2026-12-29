//! Runtime-side native Wayland window client talking to the persistent wl_ui parent over SOCK_SEQPACKET.
use super::wl_ipc::{create_memfd, decode_from_ui, encode_to_ui, recv_msg, send_msg, socket_pair, FromUi, ToUi, MAX_MSG, MAX_RECTS};
pub use super::wl_ipc::UiAsk;
use std::ffi::c_void;
use std::os::fd::RawFd;
use tinydroid_core::gfx::fit::{turn, widen};
use tinydroid_core::gfx::geom::IRect;
use tinydroid_core::machine::Machine;
use tinydroid_core::tr;
use tinydroid_core::vm::Sheets;

pub fn available() -> bool { std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) }
pub fn fit() -> (i32, i32, i32) { (480, 854, 213) }

pub fn launch_ui_and_supervise(w: i32, h: i32, net: bool) -> ! {
    let (ui_fd, child_fd) = match socket_pair() {
        Ok(fds) => fds,
        Err(e) => { eprintln!("wayland ipc setup failed: {e}"); std::process::exit(1); }
    };
    super::inherit(child_fd);
    let mut args: Vec<String> = Vec::new();
    let mut raw = std::env::args().skip(1);
    while let Some(x) = raw.next() {
        if x == "--wl-fd" { raw.next(); } else { args.push(x); }
    }
    args.push("--wl-fd".into());
    args.push(child_fd.to_string());
    let child = match std::process::Command::new("/proc/self/exe").args(&args).spawn() {
        Ok(c) => c,
        Err(e) => { eprintln!("failed to spawn tinydroid runtime: {e}"); unsafe { libc::close(ui_fd); libc::close(child_fd); } std::process::exit(1); }
    };
    unsafe { libc::close(child_fd); }
    let pid = child.id() as libc::pid_t;
    std::mem::forget(child);
    let code = super::wl_ui::run_ui(ui_fd, pid, w, h, net);
    std::process::exit(code);
}

pub struct Window {
    fd: RawFd,
    dev: (i32, i32),
    shm_fd: RawFd,
    shm_ptr: *mut u8,
    shm_len: usize,
    buf_idx: u8,
    whole: bool,
    eof: bool,
    pub open: Option<String>,
    pub data: String,
    net: bool,
    fps: u32,
    full: bool,
    typing: bool,
}

impl Window {
    pub fn resume(fd: RawFd, w: i32, h: i32, data: String, net: bool) -> Result<Window, String> {
        super::sock::alone(fd);
        let mut win = Window {
            fd, dev: (w, h), shm_fd: -1, shm_ptr: std::ptr::null_mut(), shm_len: 0,
            buf_idx: 0, whole: false, eof: false, open: None, data, net, fps: 0, full: false, typing: false,
        };
        win.send_state();
        Ok(win)
    }

    pub fn keep(&self) -> String { super::inherit(self.fd); self.fd.to_string() }
    pub fn turned(&mut self, w: i32, h: i32) { self.dev = (w, h); self.whole = false; }
    pub fn ready(&self) -> bool { !self.eof }

    fn send(&mut self, msg: &ToUi) {
        if self.eof { return; }
        let mut b = [0u8; MAX_MSG];
        let (n, opt_fd) = encode_to_ui(msg, &mut b);
        if let Err(e) = send_msg(self.fd, &b[..n], opt_fd) {
            if e != libc::EAGAIN && e != libc::EWOULDBLOCK { self.eof = true; }
        }
    }

    fn send_state(&mut self) { self.send(&ToUi::State { net: self.net, fps: self.fps, full: self.full, typing: self.typing }); }
    pub fn set_fps(&mut self, fps: u32) { if self.fps != fps { self.fps = fps; self.send_state(); } }
    pub fn set_full(&mut self, full: bool) { if self.full != full { self.full = full; self.send_state(); } }
    pub fn set_typing(&mut self, typing: bool) { if self.typing != typing { self.typing = typing; self.send_state(); } }
    pub fn title(&mut self, s: &str) { self.send(&ToUi::Title(s.to_string())); }
    pub fn quit(&mut self) { self.send(&ToUi::Quit); }

    pub fn hear(&mut self, pcm: &[i16]) {
        for chunk in pcm.chunks(3840) { self.send(&ToUi::Audio(chunk.to_vec())); }
    }

    fn ensure_shm(&mut self, w: i32, h: i32) -> bool {
        if w <= 0 || h <= 0 { return false; }
        let half = (w as usize) * (h as usize) * 4;
        let need = half * 2;
        if !self.shm_ptr.is_null() && self.dev == (w, h) && self.shm_len == need { return true; }
        self.free_shm();
        let Ok(fd) = create_memfd(c"td-dev-shm", need) else { return false };
        let ptr = unsafe { libc::mmap(std::ptr::null_mut(), need, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd, 0) };
        if ptr == libc::MAP_FAILED { unsafe { libc::close(fd); } return false; }
        self.shm_fd = fd;
        self.shm_ptr = ptr as *mut u8;
        self.shm_len = need;
        self.dev = (w, h);
        self.buf_idx = 0;
        self.whole = false;
        self.send(&ToUi::AttachShm { fd, w, h });
        true
    }

    fn buf_ptr(&self, idx: u8) -> *mut u8 {
        let half = self.shm_len / 2;
        unsafe { self.shm_ptr.add((idx as usize & 1) * half) }
    }

    pub fn kept(&mut self, w: i32, h: i32, _moving: bool) -> Option<Sheets> {
        if !self.ensure_shm(w, h) { return None; }
        let to = self.buf_ptr(self.buf_idx);
        let last = self.whole.then(|| self.buf_ptr(1 - self.buf_idx) as *const u8);
        Some(Sheets { to, last, stride: w as usize * 4, turned: true })
    }

    pub fn there(&mut self, changed: &[IRect]) {
        self.whole = true;
        let mut rects = [(0, 0, 0, 0); MAX_RECTS];
        let count = if changed.len() <= MAX_RECTS {
            for (i, r) in changed.iter().enumerate() { rects[i] = (r.l, r.t, r.w(), r.h()); }
            changed.len() as u8
        } else {
            let u = changed.iter().fold(changed[0], |a, o| a.union(o));
            rects[0] = (u.l, u.t, u.w(), u.h());
            1
        };
        let (w, h) = self.dev;
        self.send(&ToUi::Present { buf_idx: self.buf_idx, w, h, rects, count });
        self.buf_idx ^= 1;
    }

    pub fn show(&mut self, all: &IRect, part: &IRect, px: &[u8], stride: usize, more: bool) {
        let (w, h) = (all.w(), all.h());
        if !self.ensure_shm(w, h) { return; }
        let dst = self.buf_ptr(self.buf_idx);
        let pw = part.w().max(0) as usize;
        let short = stride < pw * 4;
        for (row_i, line) in px.chunks_exact(stride).take(part.h().max(0) as usize).enumerate() {
            let dy = part.t + row_i as i32;
            if dy < 0 || dy >= h { continue; }
            let dx = part.l.max(0);
            let n = (pw as i32).min(w - dx).max(0) as usize;
            if n == 0 { continue; }
            unsafe {
                let to = dst.add((dy as usize * w as usize + dx as usize) * 4);
                if short { widen(line.as_ptr(), to, n); } else { turn(line.as_ptr(), to, n); }
            }
        }
        if part.b == all.b && !more {
            let mut rects = [(0, 0, 0, 0); MAX_RECTS];
            rects[0] = (all.l, all.t, w, h);
            self.send(&ToUi::Present { buf_idx: self.buf_idx, w, h, rects, count: 1 });
            self.buf_idx ^= 1;
        }
    }

    pub fn pump(&mut self, m: &mut Machine) -> Vec<UiAsk> {
        let mut asks = Vec::new();
        let mut buf = [0u8; MAX_MSG];
        loop {
            match recv_msg(self.fd, &mut buf) {
                Ok(None) => break,
                Ok(Some((n, opt_fd))) => {
                    if let Some(fd) = opt_fd { unsafe { libc::close(fd); } }
                    match decode_from_ui(&buf[..n]) {
                        Some(FromUi::Touch { action, x, y }) => m.touch(action, x, y),
                        Some(FromUi::Wheel { x, y, dx, dy, notch }) => m.wheel(x, y, dx, dy, notch),
                        Some(FromUi::Key { down, code, meta }) => m.key(if down { 0 } else { 1 }, code, meta),
                        Some(FromUi::Text(t)) => m.text(&t),
                        Some(FromUi::DropFile(path)) => self.handle_drop(m, &path),
                        Some(FromUi::Ask(a)) => asks.push(a),
                        None => {}
                    }
                }
                Err(_) => { self.eof = true; asks.push(UiAsk::Close); break; }
            }
        }
        asks
    }

    fn handle_drop(&mut self, m: &mut Machine, path: &str) {
        let p = std::path::Path::new(path);
        let ext = p.extension().map_or(String::new(), |x| x.to_string_lossy().to_lowercase());
        let is_app = !p.is_dir() && (ext == "apk" || crate::parts::archive(p));
        if is_app {
            let dir = format!("{}/data/app", self.data);
            let _ = std::fs::create_dir_all(&dir);
            let stem: String = p.file_stem().map_or("app".into(), |x| x.to_string_lossy().chars().map(|c| if c.is_alphanumeric() || " ._-()".contains(c) { c } else { '_' }).collect());
            let (mut name, mut k) = (stem.trim().to_string(), 2);
            while std::path::Path::new(&format!("{dir}/{name}.{ext}")).exists() { name = format!("{stem}-{k}"); k += 1; }
            let to = format!("{dir}/{name}.{ext}");
            if std::fs::copy(p, &to).is_ok() { self.open = Some(format!("/data/app/{name}.{ext}")); }
        } else if let Some(name) = copy_to_download(&self.data, p) {
            tinydroid_core::fw::sysui::toast(&mut m.vm, &tr!("Copied to Downloads: {0}", name), 5000);
        } else {
            tinydroid_core::fw::sysui::toast(&mut m.vm, tr!("The file can't be copied"), 5000);
        }
    }

    pub fn sleep(&self, ns: u64, mut more: Vec<(super::sock::Sock, bool)>) {
        if !self.eof { more.push((self.fd, false)); }
        super::sock::wait(&more, ns);
    }

    fn free_shm(&mut self) {
        if !self.shm_ptr.is_null() { unsafe { libc::munmap(self.shm_ptr as *mut c_void, self.shm_len); } self.shm_ptr = std::ptr::null_mut(); self.shm_len = 0; }
        if self.shm_fd >= 0 { unsafe { libc::close(self.shm_fd); } self.shm_fd = -1; }
    }
}

fn copy_to_download(data: &str, f: &std::path::Path) -> Option<String> {
    fn copy_rec(a: &std::path::Path, b: &std::path::Path) -> std::io::Result<()> {
        if !a.is_dir() { return std::fs::copy(a, b).map(|_| ()); }
        std::fs::create_dir_all(b)?;
        for e in std::fs::read_dir(a)? { let e = e?; copy_rec(&e.path(), &b.join(e.file_name()))?; }
        Ok(())
    }
    let to = std::path::PathBuf::from(format!("{data}/storage/emulated/0/Download"));
    std::fs::create_dir_all(&to).ok()?;
    let part = |x: Option<&std::ffi::OsStr>| x.map_or(String::new(), |x| x.to_string_lossy().into_owned());
    let (a, z) = if f.is_dir() { (part(f.file_name()), String::new()) } else { (part(f.file_stem()), f.extension().map_or(String::new(), |x| format!(".{}", x.to_string_lossy()))) };
    let (mut n, mut k) = (format!("{a}{z}"), 1);
    while to.join(&n).exists() { n = format!("{a} ({k}){z}"); k += 1; }
    copy_rec(f, &to.join(&n)).ok()?;
    Some(n)
}

impl Drop for Window {
    fn drop(&mut self) { self.free_shm(); }
}
