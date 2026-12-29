//! Wayland wl_pointer and wl_keyboard listeners wired to XKB translation.
use super::wl_dnd::read_offer;
use super::wl_draw::{hit_button, to_device};
use super::wl_ffi::{WlArray, WlKeyboardListener, WlPointerListener};
use super::wl_ipc::{FromUi, UiAsk};
use super::wl_keys::{classify, Hotkey, KeyAction};
use super::wl_ui::{st, UiState};
use std::ffi::{c_char, c_void, CStr};

unsafe extern "C" fn on_ptr_enter(
    data: *mut c_void, _: *mut c_void, _: u32, surf: *mut c_void, x: i32, y: i32,
) {
    let s = st(data);
    s.ptr_on_main = surf == s.surface;
    if !s.ptr_on_main {
        return;
    }
    s.ptr_xy = (x as f64 / 256.0, y as f64 / 256.0);
    let h = hit_button(s.win.0, s.win.1, s.current_layout().bar_top, s.ptr_xy.0 as i32, s.ptr_xy.1 as i32);
    if h != s.hover_btn {
        s.hover_btn = h;
        s.dirty = true;
    }
}

unsafe extern "C" fn on_ptr_leave(data: *mut c_void, _: *mut c_void, _: u32, surf: *mut c_void) {
    let s = st(data);
    if surf == s.surface {
        s.ptr_on_main = false;
        if s.hover_btn != -1 {
            s.hover_btn = -1;
            s.dirty = true;
        }
    }
}

unsafe extern "C" fn on_ptr_motion(data: *mut c_void, _: *mut c_void, _: u32, x: i32, y: i32) {
    let s = st(data);
    if !s.ptr_on_main && !s.btn_down {
        return;
    }
    s.ptr_xy = (x as f64 / 256.0, y as f64 / 256.0);
    if s.btn_down {
        let lay = s.current_layout();
        let (gx, gy) = to_device(&lay, s.dev_size, s.ptr_xy.0 as f32, s.ptr_xy.1 as f32);
        s.send(&FromUi::Touch { action: 2, x: gx, y: gy });
    } else {
        let h = hit_button(s.win.0, s.win.1, s.current_layout().bar_top, s.ptr_xy.0 as i32, s.ptr_xy.1 as i32);
        if h != s.hover_btn {
            s.hover_btn = h;
            s.dirty = true;
        }
    }
}

fn bar_button_click(s: &UiState, btn_id: i32) {
    match btn_id {
        0 => {
            s.send(&FromUi::Key { down: true, code: 4, meta: 0 });
            s.send(&FromUi::Key { down: false, code: 4, meta: 0 });
        }
        1 => {
            s.send(&FromUi::Key { down: true, code: 3, meta: 0 });
            s.send(&FromUi::Key { down: false, code: 3, meta: 0 });
        }
        2 => s.send(&FromUi::Ask(UiAsk::Turn)),
        3 => s.send(&FromUi::Ask(UiAsk::Net)),
        4 => unsafe {
            if s.full {
                (s.decor_lib.frame_unset_fullscreen)(s.frame);
            } else {
                (s.decor_lib.frame_set_fullscreen)(s.frame, std::ptr::null_mut());
            }
        },
        _ => {}
    }
}

unsafe extern "C" fn on_ptr_button(
    data: *mut c_void, _: *mut c_void, _: u32, _: u32, btn: u32, state: u32,
) {
    let s = st(data);
    if !s.ptr_on_main && !s.btn_down && s.press_btn < 0 {
        return;
    }
    let down = state == 1;
    let lay = s.current_layout();
    let hb = hit_button(s.win.0, s.win.1, lay.bar_top, s.ptr_xy.0 as i32, s.ptr_xy.1 as i32);
    if btn == 273 && !down && !s.btn_down && hb < 0 {
        s.send(&FromUi::Key { down: true, code: 4, meta: 0 });
        s.send(&FromUi::Key { down: false, code: 4, meta: 0 });
        return;
    }
    if btn != 272 {
        return;
    }
    if down {
        if hb >= 0 {
            s.press_btn = hb;
        } else {
            s.btn_down = true;
            let (gx, gy) = to_device(&lay, s.dev_size, s.ptr_xy.0 as f32, s.ptr_xy.1 as f32);
            s.send(&FromUi::Touch { action: 0, x: gx, y: gy });
        }
    } else {
        let p = std::mem::replace(&mut s.press_btn, -1);
        if std::mem::take(&mut s.btn_down) {
            let (gx, gy) = to_device(&lay, s.dev_size, s.ptr_xy.0 as f32, s.ptr_xy.1 as f32);
            s.send(&FromUi::Touch { action: 1, x: gx, y: gy });
        } else if p >= 0 && p == hb {
            bar_button_click(s, p);
        }
    }
}

unsafe extern "C" fn on_ptr_axis(data: *mut c_void, _: *mut c_void, _: u32, axis: u32, val: i32) {
    let s = st(data);
    let d = -(val as f32 / 256.0).clamp(-120.0, 120.0) * 1.4;
    if axis == 0 { s.axis_d.1 += d; } else if axis == 1 { s.axis_d.0 += d; }
}

unsafe extern "C" fn on_ptr_frame(data: *mut c_void, _: *mut c_void) {
    let s = st(data);
    let (dx, dy) = std::mem::take(&mut s.axis_d);
    let notch = std::mem::take(&mut s.axis_notch);
    if dx != 0.0 || dy != 0.0 {
        let lay = s.current_layout();
        let (gx, gy) = to_device(&lay, s.dev_size, s.ptr_xy.0 as f32, s.ptr_xy.1 as f32);
        s.send(&FromUi::Wheel { x: gx, y: gy, dx, dy, notch });
    }
}

unsafe extern "C" fn on_ptr_discrete(data: *mut c_void, _: *mut c_void, _: u32, _: i32) {
    st(data).axis_notch = true;
}
unsafe extern "C" fn on_ptr_u32(_: *mut c_void, _: *mut c_void, _: u32) {}
unsafe extern "C" fn on_ptr_u32x2(_: *mut c_void, _: *mut c_void, _: u32, _: u32) {}
unsafe extern "C" fn on_ptr_v120(data: *mut c_void, _: *mut c_void, _: u32, _: i32) {
    st(data).axis_notch = true;
}
unsafe extern "C" fn on_ptr_warp(_: *mut c_void, _: *mut c_void, _: i32, _: i32) {}

unsafe extern "C" fn on_kbd_keymap(data: *mut c_void, _: *mut c_void, fmt: u32, fd: i32, size: u32) {
    let s = st(data);
    if fmt == 1 && size > 0 {
        let p = libc::mmap(std::ptr::null_mut(), size as usize, libc::PROT_READ, libc::MAP_PRIVATE, fd, 0);
        if p != libc::MAP_FAILED {
            let km = (s.xkb.keymap_from_str)(s.xkb_ctx, p as *const c_char, 1, 0);
            libc::munmap(p, size as usize);
            if !km.is_null() {
                if !s.xkb_state.is_null() { (s.xkb.state_unref)(s.xkb_state); }
                if !s.xkb_keymap.is_null() { (s.xkb.keymap_unref)(s.xkb_keymap); }
                s.xkb_keymap = km;
                s.xkb_state = (s.xkb.state_new)(km);
            }
        }
    }
    libc::close(fd);
}

unsafe extern "C" fn on_kbd_enter(_: *mut c_void, _: *mut c_void, _: u32, _: *mut c_void, _: *mut WlArray) {}
unsafe extern "C" fn on_kbd_leave(_: *mut c_void, _: *mut c_void, _: u32, _: *mut c_void) {}

unsafe extern "C" fn on_kbd_mods(
    data: *mut c_void, _: *mut c_void, _: u32, dep: u32, lat: u32, lock: u32, grp: u32,
) {
    let s = st(data);
    if s.xkb_state.is_null() {
        return;
    }
    (s.xkb.state_update_mask)(s.xkb_state, dep, lat, lock, 0, 0, grp);
    let m = |n: &CStr| (s.xkb.state_mod_active)(s.xkb_state, n.as_ptr(), 1 << 3) > 0;
    s.shift = m(c"Shift");
    s.ctrl = m(c"Control");
    s.alt = m(c"Mod1");
    s.caps = m(c"Lock");
}

unsafe extern "C" fn on_kbd_key(data: *mut c_void, _: *mut c_void, _: u32, _: u32, key: u32, state: u32) {
    let s = st(data);
    if s.xkb_state.is_null() || state > 1 {
        return;
    }
    let kc = key + 8;
    let sym = (s.xkb.state_key_get_one_sym)(s.xkb_state, kc);
    let mut b = [0u8; 64];
    let n = (s.xkb.state_key_get_utf8)(s.xkb_state, kc, b.as_mut_ptr() as *mut c_char, b.len());
    let utf8 = if n > 0 { std::str::from_utf8(&b[..n as usize]).unwrap_or("") } else { "" };
    match classify(sym, state == 1, s.shift, s.ctrl, s.alt, s.caps, s.typing, utf8) {
        KeyAction::None => {}
        KeyAction::Key(code, meta) => s.send(&FromUi::Key { down: state == 1, code, meta }),
        KeyAction::Text(t) => s.send(&FromUi::Text(t)),
        KeyAction::Hotkey(Hotkey::Rotate) => s.send(&FromUi::Ask(UiAsk::Turn)),
        KeyAction::Hotkey(Hotkey::Meter) => s.send(&FromUi::Ask(UiAsk::Meter)),
        KeyAction::Hotkey(Hotkey::ToggleFull) => {
            if s.full {
                (s.decor_lib.frame_unset_fullscreen)(s.frame);
            } else {
                (s.decor_lib.frame_set_fullscreen)(s.frame, std::ptr::null_mut());
            }
        }
        KeyAction::Hotkey(Hotkey::Paste) => {
            let off = s.selection_offer;
            if let Some(mime) = (!off.is_null())
                .then(|| s.offers.get(&(off as usize)).and_then(|i| i.mime_text.clone()))
                .flatten()
            {
                if let Some(bytes) = read_offer(s, off, &mime) {
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    if !text.is_empty() {
                        s.send(&FromUi::Text(text));
                    }
                }
            }
        }
    }
}

unsafe extern "C" fn on_kbd_repeat(_: *mut c_void, _: *mut c_void, _: i32, _: i32) {}

pub(super) static POINTER_LISTENER: WlPointerListener = WlPointerListener {
    enter: on_ptr_enter,
    leave: on_ptr_leave,
    motion: on_ptr_motion,
    button: on_ptr_button,
    axis: on_ptr_axis,
    frame: on_ptr_frame,
    axis_source: on_ptr_u32,
    axis_stop: on_ptr_u32x2,
    axis_discrete: on_ptr_discrete,
    axis_value120: on_ptr_v120,
    axis_relative_direction: on_ptr_u32x2,
    warp: on_ptr_warp,
};

pub(super) static KEYBOARD_LISTENER: WlKeyboardListener = WlKeyboardListener {
    keymap: on_kbd_keymap,
    enter: on_kbd_enter,
    leave: on_kbd_leave,
    key: on_kbd_key,
    modifiers: on_kbd_mods,
    repeat_info: on_kbd_repeat,
};
