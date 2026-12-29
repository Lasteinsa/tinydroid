//! Persistent Wayland UI parent process using libdecor (CSD), wl_shm, xkbcommon, and PulseAudio.
use super::wl_audio::WlAudio;
use super::wl_dnd::{destroy_offer, OfferInfo, DATA_DEVICE_LISTENER};
use super::wl_draw::{composite, layout, BAR_H, Layout};
use super::wl_ffi::{
    DecorLib, LibdecorFrameInterface, LibdecorInterface, WaylandLib, WlBufferListener,
    WlCallbackListener, WlRegistryListener, WlSeatListener, XkbLib, LIBDECOR_STATE_FULLSCREEN,
    WL_SEAT_CAP_KEYBOARD, WL_SEAT_CAP_POINTER,
};
use super::wl_input::{KEYBOARD_LISTENER, POINTER_LISTENER};
use super::wl_ipc::{create_memfd, decode_to_ui, encode_from_ui, recv_msg, send_msg, FromUi, ToUi, UiAsk, MAX_MSG};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::os::fd::RawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static STOP_SIG: AtomicBool = AtomicBool::new(false);

extern "C" fn on_stop_sig(_: c_int) { STOP_SIG.store(true, Ordering::Relaxed); }

fn install_stop_signals() {
    STOP_SIG.store(false, Ordering::Relaxed);
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = on_stop_sig as *const () as usize;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGTERM, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
    }
}

pub(super) struct DevShm { ptr: *const u32, len: usize, w: i32, h: i32, cur: u8 }
pub(super) struct WinBuf { buf: *mut c_void, busy: bool }
pub(super) struct WinPool { memfd: RawFd, ptr: *mut u32, len: usize, w: i32, h: i32, pool: *mut c_void, bufs: [WinBuf; 2] }

pub(super) struct UiState {
    pub(super) wl: WaylandLib,
    pub(super) decor_lib: DecorLib,
    pub(super) xkb: XkbLib,
    audio: WlAudio,
    ipc_fd: RawFd,
    pub(super) display: *mut c_void,
    compositor: *mut c_void,
    shm: *mut c_void,
    seat: *mut c_void,
    ddm: *mut c_void,
    pointer: *mut c_void,
    keyboard: *mut c_void,
    data_device: *mut c_void,
    pub(super) surface: *mut c_void,
    decor: *mut c_void,
    pub(super) frame: *mut c_void,
    pub(super) xkb_ctx: *mut c_void,
    pub(super) xkb_keymap: *mut c_void,
    pub(super) xkb_state: *mut c_void,
    pub(super) shift: bool,
    pub(super) ctrl: bool,
    pub(super) alt: bool,
    pub(super) caps: bool,
    pub(super) win: (i32, i32),
    pub(super) dev_size: (i32, i32),
    dev_shm: Option<DevShm>,
    win_pool: Option<WinPool>,
    frame_cb: *mut c_void,
    frame_at: Option<Instant>,
    configured: bool,
    pub(super) dirty: bool,
    pub(super) full: bool,
    net: bool,
    pub(super) typing: bool,
    pub(super) ptr_on_main: bool,
    pub(super) ptr_xy: (f64, f64),
    pub(super) btn_down: bool,
    pub(super) hover_btn: i32,
    pub(super) press_btn: i32,
    pub(super) axis_d: (f32, f32),
    pub(super) axis_notch: bool,
    pub(super) offers: HashMap<usize, OfferInfo>,
    pub(super) selection_offer: *mut c_void,
    pub(super) dnd_offer: *mut c_void,
    pub(super) dnd_serial: u32,
    closing_at: Option<Instant>,
    running: bool,
    quit_requested: bool,
}

impl UiState {
    pub(super) fn send(&self, msg: &FromUi) {
        let mut b = [0u8; MAX_MSG];
        let n = encode_from_ui(msg, &mut b);
        let _ = send_msg(self.ipc_fd, &b[..n], None);
    }

    pub(super) fn current_layout(&self) -> Layout { layout(self.win, self.dev_size, self.full) }

    unsafe fn free_dev_shm(&mut self) {
        if let Some(s) = self.dev_shm.take() { libc::munmap(s.ptr as *mut c_void, s.len); }
    }

    unsafe fn free_win_pool(&mut self) {
        if let Some(p) = self.win_pool.take() {
            for b in p.bufs { self.wl.destroy_req(b.buf, 0); }
            self.wl.destroy_req(p.pool, 1);
            libc::munmap(p.ptr as *mut c_void, p.len);
            libc::close(p.memfd);
        }
    }

    unsafe fn destroy_ver(&self, proxy: *mut c_void, op: u32, min_ver: u32) {
        if proxy.is_null() { return; }
        if (self.wl.proxy_get_version)(proxy) >= min_ver { self.wl.destroy_req(proxy, op); } else { (self.wl.proxy_destroy)(proxy); }
    }

    unsafe fn ensure_win_pool(&mut self, w: i32, h: i32) -> bool {
        if w <= 0 || h <= 0 || self.shm.is_null() { return false; }
        if self.win_pool.as_ref().is_some_and(|p| (p.w, p.h) == (w, h)) { return true; }
        self.free_win_pool();
        let Some(stride) = w.checked_mul(4) else { return false };
        let Some(half) = (stride as usize).checked_mul(h as usize) else { return false };
        let Some(total) = half.checked_mul(2) else { return false };
        if total > i32::MAX as usize { return false; }
        let Ok(memfd) = create_memfd(c"td-win-shm", total) else { return false };
        let ptr = libc::mmap(std::ptr::null_mut(), total, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, memfd, 0);
        if ptr == libc::MAP_FAILED { libc::close(memfd); return false; }
        let pool = self.wl.shm_create_pool(self.shm, memfd, total as i32);
        let b0 = self.wl.shm_pool_create_buffer(pool, 0, w, h, stride);
        let b1 = self.wl.shm_pool_create_buffer(pool, half as i32, w, h, stride);
        let self_ptr = self as *mut UiState as *mut c_void;
        (self.wl.proxy_add_listener)(b0, &BUFFER_LISTENER as *const _ as *const c_void, self_ptr);
        (self.wl.proxy_add_listener)(b1, &BUFFER_LISTENER as *const _ as *const c_void, self_ptr);
        self.win_pool = Some(WinPool { memfd, ptr: ptr as *mut u32, len: total, w, h, pool, bufs: [WinBuf { buf: b0, busy: false }, WinBuf { buf: b1, busy: false }] });
        true
    }

    unsafe fn draw_into_free_buffer(&mut self) -> Option<(*mut c_void, i32, i32)> {
        let (w, h) = self.win;
        if !self.ensure_win_pool(w, h) { return None; }
        let lay = self.current_layout();
        let src_info = self.dev_shm.as_ref().map(|d| (d.ptr, d.w, d.h, d.cur as usize));
        let p = self.win_pool.as_mut()?;
        let idx = if !p.bufs[0].busy { 0 } else if !p.bufs[1].busy { 1 } else { return None };
        let px_count = (w as usize) * (h as usize);
        let dst = std::slice::from_raw_parts_mut(p.ptr.add(idx * px_count), px_count);
        let src_slice = src_info.map(|(ptr, dw, dh, cur)| {
            let n = (dw as usize) * (dh as usize);
            (std::slice::from_raw_parts(ptr.add(cur * n), n), (dw, dh))
        });
        composite(dst, (w, h), src_slice, &lay, self.net, self.full, self.hover_btn);
        p.bufs[idx].busy = true;
        Some((p.bufs[idx].buf, w, h))
    }

    unsafe fn present(&mut self) {
        if !self.configured { return; }
        let Some((buf, w, h)) = self.draw_into_free_buffer() else { return };
        self.dirty = false;
        self.wl.surface_attach(self.surface, buf);
        self.wl.surface_damage(self.surface, 0, 0, w, h);
        if self.frame_cb.is_null() {
            self.frame_cb = self.wl.surface_frame(self.surface);
            (self.wl.proxy_add_listener)(self.frame_cb, &CALLBACK_LISTENER as *const _ as *const c_void, self as *mut UiState as *mut c_void);
            self.frame_at = Some(Instant::now());
        }
        self.wl.surface_commit(self.surface);
    }
}

pub(super) unsafe fn st(data: *mut c_void) -> &'static mut UiState { &mut *(data as *mut UiState) }

unsafe extern "C" fn on_reg_global(data: *mut c_void, reg: *mut c_void, name: u32, iface: *const c_char, ver: u32) {
    let s = st(data);
    match CStr::from_ptr(iface).to_str().unwrap_or("") {
        "wl_compositor" => s.compositor = s.wl.registry_bind(reg, name, s.wl.iface_compositor, ver.min(4)),
        "wl_shm" => s.shm = s.wl.registry_bind(reg, name, s.wl.iface_shm, ver.min(1)),
        "wl_seat" => {
            s.seat = s.wl.registry_bind(reg, name, s.wl.iface_seat, ver.min(5));
            (s.wl.proxy_add_listener)(s.seat, &SEAT_LISTENER as *const _ as *const c_void, data);
        }
        "wl_data_device_manager" => s.ddm = s.wl.registry_bind(reg, name, s.wl.iface_ddm, ver.min(3)),
        _ => {}
    }
}
unsafe extern "C" fn on_reg_remove(_: *mut c_void, _: *mut c_void, _: u32) {}

unsafe extern "C" fn on_seat_caps(data: *mut c_void, seat: *mut c_void, caps: u32) {
    let s = st(data);
    if caps & WL_SEAT_CAP_POINTER != 0 && s.pointer.is_null() {
        s.pointer = s.wl.seat_get_pointer(seat);
        (s.wl.proxy_add_listener)(s.pointer, &POINTER_LISTENER as *const _ as *const c_void, data);
    } else if caps & WL_SEAT_CAP_POINTER == 0 && !s.pointer.is_null() {
        let p = std::mem::replace(&mut s.pointer, std::ptr::null_mut());
        s.destroy_ver(p, 1, 3);
    }
    if caps & WL_SEAT_CAP_KEYBOARD != 0 && s.keyboard.is_null() {
        s.keyboard = s.wl.seat_get_keyboard(seat);
        (s.wl.proxy_add_listener)(s.keyboard, &KEYBOARD_LISTENER as *const _ as *const c_void, data);
    } else if caps & WL_SEAT_CAP_KEYBOARD == 0 && !s.keyboard.is_null() {
        let k = std::mem::replace(&mut s.keyboard, std::ptr::null_mut());
        s.destroy_ver(k, 0, 3);
    }
}
unsafe extern "C" fn on_seat_name(_: *mut c_void, _: *mut c_void, _: *const c_char) {}

unsafe extern "C" fn on_buf_release(data: *mut c_void, buf: *mut c_void) {
    if let Some(p) = &mut st(data).win_pool {
        for b in &mut p.bufs { if b.buf == buf { b.busy = false; } }
    }
}
unsafe extern "C" fn on_cb_done(data: *mut c_void, cb: *mut c_void, _: u32) {
    let s = st(data);
    if s.frame_cb == cb { s.frame_cb = std::ptr::null_mut(); s.frame_at = None; }
    (s.wl.proxy_destroy)(cb);
}
unsafe extern "C" fn on_decor_err(_: *mut c_void, _: c_int, msg: *const c_char) {
    eprintln!("libdecor: {}", CStr::from_ptr(msg).to_string_lossy());
}
unsafe extern "C" fn on_frame_configure(frame: *mut c_void, cfg: *mut c_void, data: *mut c_void) {
    let s = st(data);
    let mut ws = 0u32;
    if (s.decor_lib.cfg_get_window_state)(cfg, &mut ws) {
        let now_full = ws & LIBDECOR_STATE_FULLSCREEN != 0;
        if now_full != s.full { s.full = now_full; s.send(&FromUi::Ask(UiAsk::Full(now_full))); }
    }
    let (mut w, mut h) = (0, 0);
    if (s.decor_lib.cfg_get_content_size)(cfg, frame, &mut w, &mut h) && w > 0 && h > 0 { s.win = (w, h); }
    s.configured = true;
    if let Some((buf, bw, bh)) = s.draw_into_free_buffer() {
        s.dirty = false;
        s.wl.surface_attach(s.surface, buf);
        s.wl.surface_damage(s.surface, 0, 0, bw, bh);
    }
    let state = (s.decor_lib.state_new)(s.win.0, s.win.1);
    (s.decor_lib.frame_commit)(frame, state, cfg);
    (s.decor_lib.state_free)(state);
}
unsafe extern "C" fn on_frame_close(_: *mut c_void, data: *mut c_void) {
    let s = st(data);
    if s.closing_at.is_some() { s.running = false; } else { s.closing_at = Some(Instant::now()); s.send(&FromUi::Ask(UiAsk::Close)); }
}
unsafe extern "C" fn on_frame_commit(_: *mut c_void, data: *mut c_void) { let s = st(data); s.wl.surface_commit(s.surface); }
unsafe extern "C" fn on_frame_dismiss(_: *mut c_void, _: *const c_char, _: *mut c_void) {}

static REG_LISTENER: WlRegistryListener = WlRegistryListener { global: on_reg_global, global_remove: on_reg_remove };
static SEAT_LISTENER: WlSeatListener = WlSeatListener { capabilities: on_seat_caps, name: on_seat_name };
static BUFFER_LISTENER: WlBufferListener = WlBufferListener { release: on_buf_release };
static CALLBACK_LISTENER: WlCallbackListener = WlCallbackListener { done: on_cb_done };
static mut DECOR_IFACE: LibdecorInterface = LibdecorInterface { error: on_decor_err, reserved: [None; 10] };
static mut FRAME_IFACE: LibdecorFrameInterface = LibdecorFrameInterface { configure: on_frame_configure, close: on_frame_close, commit: on_frame_commit, dismiss_popup: on_frame_dismiss, reserved: [None; 10] };

fn drain_ipc(s: &mut UiState) -> bool {
    let mut buf = [0u8; MAX_MSG];
    loop {
        match recv_msg(s.ipc_fd, &mut buf) {
            Ok(None) => return true,
            Ok(Some((n, opt_fd))) => match decode_to_ui(&buf[..n], opt_fd) {
                Some(ToUi::AttachShm { fd, w, h }) => unsafe {
                    s.free_dev_shm();
                    let len = (w > 0 && h > 0).then(|| (w as usize).checked_mul(h as usize)?.checked_mul(8)).flatten();
                    if let Some(len) = len {
                        let p = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_SHARED, fd, 0);
                        if p != libc::MAP_FAILED { s.dev_shm = Some(DevShm { ptr: p as *const u32, len, w, h, cur: 0 }); s.dev_size = (w, h); }
                    }
                    libc::close(fd);
                },
                Some(ToUi::Present { buf_idx, w, h, .. }) => {
                    if let Some(d) = &mut s.dev_shm { d.cur = buf_idx.min(1); }
                    s.dev_size = (w, h);
                    s.dirty = true;
                }
                Some(ToUi::Title(t)) => if let Ok(c) = CString::new(t) { unsafe { (s.decor_lib.frame_set_title)(s.frame, c.as_ptr()); } },
                Some(ToUi::State { net, full, typing, .. }) => {
                    if s.net != net { s.net = net; s.dirty = true; }
                    s.typing = typing;
                    if full != s.full { unsafe { if full { (s.decor_lib.frame_set_fullscreen)(s.frame, std::ptr::null_mut()); } else { (s.decor_lib.frame_unset_fullscreen)(s.frame); } } }
                }
                Some(ToUi::Audio(pcm)) => s.audio.play(pcm),
                Some(ToUi::Quit) => { s.quit_requested = true; return false; }
                None => if let Some(fd) = opt_fd { unsafe { libc::close(fd); } },
            },
            Err(_) => return false,
        }
    }
}

#[allow(static_mut_refs)]
pub fn run_ui(ipc_fd: RawFd, child_pid: libc::pid_t, init_w: i32, init_h: i32, net: bool) -> i32 {
    let kill_child = |msg: Option<&str>| -> i32 {
        if let Some(m) = msg { eprintln!("tinydroid window error: {m}"); }
        unsafe { libc::kill(child_pid, libc::SIGTERM); }
        for _ in 0..20 { if unsafe { libc::waitpid(child_pid, std::ptr::null_mut(), libc::WNOHANG) } == child_pid { break; } std::thread::sleep(Duration::from_millis(50)); }
        unsafe { libc::kill(child_pid, libc::SIGKILL); libc::waitpid(child_pid, std::ptr::null_mut(), 0); libc::close(ipc_fd); }
        1
    };
    let (wl, decor_lib, xkb) = match unsafe { (WaylandLib::load(), DecorLib::load(), XkbLib::load()) } {
        (Ok(w), Ok(d), Ok(x)) => (w, d, x),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return kill_child(Some(&e)),
    };
    unsafe {
        let display = (wl.display_connect)(std::ptr::null());
        if display.is_null() { return kill_child(Some("cannot connect to Wayland display")); }
        install_stop_signals();
        let xkb_ctx = (xkb.ctx_new)(0);
        let mut s = Box::new(UiState {
            wl, decor_lib, xkb, audio: WlAudio::new(), ipc_fd, display,
            compositor: std::ptr::null_mut(), shm: std::ptr::null_mut(), seat: std::ptr::null_mut(), ddm: std::ptr::null_mut(),
            pointer: std::ptr::null_mut(), keyboard: std::ptr::null_mut(), data_device: std::ptr::null_mut(),
            surface: std::ptr::null_mut(), decor: std::ptr::null_mut(), frame: std::ptr::null_mut(),
            xkb_ctx, xkb_keymap: std::ptr::null_mut(), xkb_state: std::ptr::null_mut(),
            shift: false, ctrl: false, alt: false, caps: false,
            win: (init_w, init_h + BAR_H), dev_size: (init_w, init_h), dev_shm: None, win_pool: None,
            frame_cb: std::ptr::null_mut(), frame_at: None, configured: false, dirty: true, full: false, net, typing: false,
            ptr_on_main: false, ptr_xy: (0.0, 0.0), btn_down: false, hover_btn: -1, press_btn: -1, axis_d: (0.0, 0.0), axis_notch: false,
            offers: HashMap::new(), selection_offer: std::ptr::null_mut(), dnd_offer: std::ptr::null_mut(), dnd_serial: 0,
            closing_at: None, running: true, quit_requested: false,
        });
        let s_ptr = (&mut *s as *mut UiState) as *mut c_void;
        let reg = s.wl.display_get_registry(display);
        (s.wl.proxy_add_listener)(reg, &REG_LISTENER as *const _ as *const c_void, s_ptr);
        (s.wl.display_roundtrip)(display);
        if s.compositor.is_null() || s.shm.is_null() { (s.wl.proxy_destroy)(reg); (s.wl.display_disconnect)(display); return kill_child(Some("compositor missing wl_compositor or wl_shm")); }
        if !s.ddm.is_null() && !s.seat.is_null() {
            s.data_device = s.wl.ddm_get_data_device(s.ddm, s.seat);
            (s.wl.proxy_add_listener)(s.data_device, &DATA_DEVICE_LISTENER as *const _ as *const c_void, s_ptr);
        }
        (s.wl.display_roundtrip)(display);
        s.surface = s.wl.compositor_create_surface(s.compositor);
        s.decor = (s.decor_lib.new)(display, &raw mut DECOR_IFACE);
        s.frame = (s.decor_lib.decorate)(s.decor, s.surface, &raw mut FRAME_IFACE, s_ptr);
        if s.decor.is_null() || s.frame.is_null() { (s.wl.proxy_destroy)(reg); (s.wl.display_disconnect)(display); return kill_child(Some("libdecor_decorate failed")); }
        (s.decor_lib.frame_set_app_id)(s.frame, c"tinydroid".as_ptr());
        (s.decor_lib.frame_set_title)(s.frame, c"Tinydroid".as_ptr());
        (s.decor_lib.frame_set_min_content_size)(s.frame, 240, 320);
        (s.decor_lib.frame_map)(s.frame);

        let wl_fd = (s.decor_lib.get_fd)(s.decor);
        while s.running && !STOP_SIG.load(Ordering::Relaxed) {
            if (s.decor_lib.dispatch)(s.decor, 0) < 0 { break; }
            if !drain_ipc(&mut s) { break; }
            if s.frame_at.is_some_and(|t| t.elapsed() > Duration::from_millis(250)) { s.frame_cb = std::ptr::null_mut(); s.frame_at = None; }
            if s.dirty && s.configured && s.frame_cb.is_null() { s.present(); }
            if (s.wl.display_flush)(s.display) < 0 && *libc::__errno_location() != libc::EAGAIN { break; }
            if s.closing_at.is_some_and(|t| t.elapsed() > Duration::from_secs(3)) { break; }
            let mut pfds = [libc::pollfd { fd: wl_fd, events: libc::POLLIN, revents: 0 }, libc::pollfd { fd: ipc_fd, events: libc::POLLIN, revents: 0 }];
            libc::poll(pfds.as_mut_ptr(), 2, 100);
            if pfds[0].revents & (libc::POLLERR | libc::POLLHUP) != 0 { break; }
            let mut status = 0;
            if libc::waitpid(child_pid, &mut status, libc::WNOHANG) == child_pid { let _ = drain_ipc(&mut s); s.quit_requested = true; break; }
        }
        let exit_code = if s.quit_requested {
            let mut st = 0;
            let _ = libc::waitpid(child_pid, &mut st, 0);
            if libc::WIFEXITED(st) { libc::WEXITSTATUS(st) } else { 0 }
        } else { let _ = kill_child(None); 0 };
        let sel = std::mem::replace(&mut s.selection_offer, std::ptr::null_mut());
        destroy_offer(&mut s, sel);
        let dnd = std::mem::replace(&mut s.dnd_offer, std::ptr::null_mut());
        destroy_offer(&mut s, dnd);
        s.free_win_pool();
        s.free_dev_shm();
        if !s.frame_cb.is_null() { (s.wl.proxy_destroy)(s.frame_cb); }
        (s.decor_lib.frame_unref)(s.frame);
        (s.decor_lib.unref)(s.decor);
        s.wl.destroy_req(s.surface, 0);
        s.destroy_ver(s.data_device, 2, 2);
        s.destroy_ver(s.pointer, 1, 3);
        s.destroy_ver(s.keyboard, 0, 3);
        s.destroy_ver(s.seat, 3, 5);
        if !s.ddm.is_null() { (s.wl.proxy_destroy)(s.ddm); }
        if !s.shm.is_null() { (s.wl.proxy_destroy)(s.shm); }
        if !s.compositor.is_null() { (s.wl.proxy_destroy)(s.compositor); }
        (s.wl.proxy_destroy)(reg);
        if !s.xkb_state.is_null() { (s.xkb.state_unref)(s.xkb_state); }
        if !s.xkb_keymap.is_null() { (s.xkb.keymap_unref)(s.xkb_keymap); }
        if !s.xkb_ctx.is_null() { (s.xkb.ctx_unref)(s.xkb_ctx); }
        (s.wl.display_disconnect)(s.display);
        if s.quit_requested { libc::close(ipc_fd); }
        exit_code
    }
}
