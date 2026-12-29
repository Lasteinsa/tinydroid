//! Dynamic dlopen ABI bindings for libwayland-client, libdecor-0, libxkbcommon, and libpulse-simple.
#![allow(non_camel_case_types, dead_code)]
use std::ffi::{c_char, c_int, c_void, CStr};

extern "C" {
    fn dlopen(n: *const c_char, f: i32) -> *mut c_void;
    fn dlsym(h: *mut c_void, n: *const c_char) -> *mut c_void;
}

unsafe fn open_so(names: &[&CStr]) -> Result<*mut c_void, String> {
    for n in names {
        let h = dlopen(n.as_ptr(), 2); // RTLD_NOW | RTLD_LOCAL
        if !h.is_null() { return Ok(h); }
    }
    Err(format!("missing library {}", names[0].to_string_lossy()))
}
unsafe fn sym<T>(h: *mut c_void, n: &CStr) -> Result<T, String> {
    let p = dlsym(h, n.as_ptr());
    if p.is_null() { return Err(format!("missing symbol {}", n.to_string_lossy())); }
    Ok(std::mem::transmute_copy(&p))
}

#[repr(C)]
#[derive(Copy, Clone)]
pub union WlArg {
    pub i: i32,
    pub u: u32,
    pub f: i32,
    pub s: *const c_char,
    pub o: *mut c_void,
    pub n: u32,
    pub a: *mut c_void,
    pub h: i32,
}

#[repr(C)]
pub struct WlInterface {
    pub name: *const c_char,
    pub version: c_int,
    pub method_count: c_int,
    pub methods: *const c_void,
    pub event_count: c_int,
    pub events: *const c_void,
}

#[repr(C)]
pub struct WlArray { pub size: usize, pub alloc: usize, pub data: *mut c_void }

#[repr(C)]
pub struct WlRegistryListener {
    pub global: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *const c_char, u32),
    pub global_remove: unsafe extern "C" fn(*mut c_void, *mut c_void, u32),
}

#[repr(C)]
pub struct WlSeatListener {
    pub capabilities: unsafe extern "C" fn(*mut c_void, *mut c_void, u32),
    pub name: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char),
}

#[repr(C)]
pub struct WlPointerListener {
    pub enter: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void, i32, i32),
    pub leave: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void),
    pub motion: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, i32, i32),
    pub button: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32, u32, u32),
    pub axis: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32, i32),
    pub frame: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub axis_source: unsafe extern "C" fn(*mut c_void, *mut c_void, u32),
    pub axis_stop: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32),
    pub axis_discrete: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, i32),
    pub axis_value120: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, i32),
    pub axis_relative_direction: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32),
    pub warp: unsafe extern "C" fn(*mut c_void, *mut c_void, i32, i32),
}

#[repr(C)]
pub struct WlKeyboardListener {
    pub keymap: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, i32, u32),
    pub enter: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void, *mut WlArray),
    pub leave: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void),
    pub key: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32, u32, u32),
    pub modifiers: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32, u32, u32, u32),
    pub repeat_info: unsafe extern "C" fn(*mut c_void, *mut c_void, i32, i32),
}

#[repr(C)]
pub struct WlBufferListener { pub release: unsafe extern "C" fn(*mut c_void, *mut c_void) }

#[repr(C)]
pub struct WlCallbackListener { pub done: unsafe extern "C" fn(*mut c_void, *mut c_void, u32) }

#[repr(C)]
pub struct WlDataDeviceListener {
    pub data_offer: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void),
    pub enter: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void, i32, i32, *mut c_void),
    pub leave: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub motion: unsafe extern "C" fn(*mut c_void, *mut c_void, u32, i32, i32),
    pub drop: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub selection: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void),
}

#[repr(C)]
pub struct WlDataOfferListener {
    pub offer: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char),
    pub source_actions: unsafe extern "C" fn(*mut c_void, *mut c_void, u32),
    pub action: unsafe extern "C" fn(*mut c_void, *mut c_void, u32),
}

pub const WL_MARSHAL_FLAG_DESTROY: u32 = 1;
pub const WL_SHM_FORMAT_XRGB8888: u32 = 1;
pub const WL_SEAT_CAP_POINTER: u32 = 1;
pub const WL_SEAT_CAP_KEYBOARD: u32 = 2;

pub struct WaylandLib {
    pub display_connect: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    pub display_disconnect: unsafe extern "C" fn(*mut c_void),
    pub display_get_fd: unsafe extern "C" fn(*mut c_void) -> c_int,
    pub display_flush: unsafe extern "C" fn(*mut c_void) -> c_int,
    pub display_roundtrip: unsafe extern "C" fn(*mut c_void) -> c_int,
    pub display_dispatch_pending: unsafe extern "C" fn(*mut c_void) -> c_int,
    pub proxy_marshal_array_flags: unsafe extern "C" fn(*mut c_void, u32, *const WlInterface, u32, u32, *mut WlArg) -> *mut c_void,
    pub proxy_get_version: unsafe extern "C" fn(*mut c_void) -> u32,
    pub proxy_add_listener: unsafe extern "C" fn(*mut c_void, *const c_void, *mut c_void) -> c_int,
    pub proxy_destroy: unsafe extern "C" fn(*mut c_void),
    pub iface_registry: *const WlInterface,
    pub iface_compositor: *const WlInterface,
    pub iface_shm: *const WlInterface,
    pub iface_shm_pool: *const WlInterface,
    pub iface_buffer: *const WlInterface,
    pub iface_surface: *const WlInterface,
    pub iface_callback: *const WlInterface,
    pub iface_seat: *const WlInterface,
    pub iface_pointer: *const WlInterface,
    pub iface_keyboard: *const WlInterface,
    pub iface_ddm: *const WlInterface,
    pub iface_data_device: *const WlInterface,
    pub iface_data_offer: *const WlInterface,
}

impl WaylandLib {
    pub unsafe fn load() -> Result<Self, String> {
        let h = open_so(&[c"libwayland-client.so.0", c"libwayland-client.so"])?;
        Ok(Self {
            display_connect: sym(h, c"wl_display_connect")?,
            display_disconnect: sym(h, c"wl_display_disconnect")?,
            display_get_fd: sym(h, c"wl_display_get_fd")?,
            display_flush: sym(h, c"wl_display_flush")?,
            display_roundtrip: sym(h, c"wl_display_roundtrip")?,
            display_dispatch_pending: sym(h, c"wl_display_dispatch_pending")?,
            proxy_marshal_array_flags: sym(h, c"wl_proxy_marshal_array_flags")?,
            proxy_get_version: sym(h, c"wl_proxy_get_version")?,
            proxy_add_listener: sym(h, c"wl_proxy_add_listener")?,
            proxy_destroy: sym(h, c"wl_proxy_destroy")?,
            iface_registry: sym(h, c"wl_registry_interface")?,
            iface_compositor: sym(h, c"wl_compositor_interface")?,
            iface_shm: sym(h, c"wl_shm_interface")?,
            iface_shm_pool: sym(h, c"wl_shm_pool_interface")?,
            iface_buffer: sym(h, c"wl_buffer_interface")?,
            iface_surface: sym(h, c"wl_surface_interface")?,
            iface_callback: sym(h, c"wl_callback_interface")?,
            iface_seat: sym(h, c"wl_seat_interface")?,
            iface_pointer: sym(h, c"wl_pointer_interface")?,
            iface_keyboard: sym(h, c"wl_keyboard_interface")?,
            iface_ddm: sym(h, c"wl_data_device_manager_interface")?,
            iface_data_device: sym(h, c"wl_data_device_interface")?,
            iface_data_offer: sym(h, c"wl_data_offer_interface")?,
        })
    }
    pub unsafe fn call(&self, p: *mut c_void, op: u32, iface: *const WlInterface, ver: u32, flags: u32, args: &mut [WlArg]) -> *mut c_void {
        (self.proxy_marshal_array_flags)(p, op, iface, ver, flags, if args.is_empty() { std::ptr::null_mut() } else { args.as_mut_ptr() })
    }
    pub unsafe fn display_get_registry(&self, dpy: *mut c_void) -> *mut c_void {
        self.call(dpy, 1, self.iface_registry, (self.proxy_get_version)(dpy), 0, &mut [WlArg { n: 0 }])
    }
    pub unsafe fn registry_bind(&self, reg: *mut c_void, name: u32, iface: *const WlInterface, ver: u32) -> *mut c_void {
        self.call(reg, 0, iface, ver, 0, &mut [WlArg { u: name }, WlArg { s: (*iface).name }, WlArg { u: ver }, WlArg { n: 0 }])
    }
    pub unsafe fn compositor_create_surface(&self, comp: *mut c_void) -> *mut c_void {
        self.call(comp, 0, self.iface_surface, (self.proxy_get_version)(comp), 0, &mut [WlArg { n: 0 }])
    }
    pub unsafe fn shm_create_pool(&self, shm: *mut c_void, fd: i32, size: i32) -> *mut c_void {
        self.call(shm, 0, self.iface_shm_pool, (self.proxy_get_version)(shm), 0, &mut [WlArg { n: 0 }, WlArg { h: fd }, WlArg { i: size }])
    }
    pub unsafe fn shm_pool_create_buffer(&self, pool: *mut c_void, offset: i32, w: i32, h: i32, stride: i32) -> *mut c_void {
        self.call(pool, 0, self.iface_buffer, (self.proxy_get_version)(pool), 0, &mut [WlArg { n: 0 }, WlArg { i: offset }, WlArg { i: w }, WlArg { i: h }, WlArg { i: stride }, WlArg { u: WL_SHM_FORMAT_XRGB8888 }])
    }
    pub unsafe fn surface_attach(&self, surf: *mut c_void, buf: *mut c_void) {
        self.call(surf, 1, std::ptr::null(), (self.proxy_get_version)(surf), 0, &mut [WlArg { o: buf }, WlArg { i: 0 }, WlArg { i: 0 }]);
    }
    pub unsafe fn surface_damage(&self, surf: *mut c_void, x: i32, y: i32, w: i32, h: i32) {
        let ver = (self.proxy_get_version)(surf);
        let op = if ver >= 4 { 9 } else { 2 }; // damage_buffer (v4+) or damage
        self.call(surf, op, std::ptr::null(), ver, 0, &mut [WlArg { i: x }, WlArg { i: y }, WlArg { i: w }, WlArg { i: h }]);
    }
    pub unsafe fn surface_frame(&self, surf: *mut c_void) -> *mut c_void {
        self.call(surf, 3, self.iface_callback, (self.proxy_get_version)(surf), 0, &mut [WlArg { n: 0 }])
    }
    pub unsafe fn surface_commit(&self, surf: *mut c_void) { self.call(surf, 6, std::ptr::null(), (self.proxy_get_version)(surf), 0, &mut []); }
    pub unsafe fn destroy_req(&self, proxy: *mut c_void, op: u32) {
        if !proxy.is_null() { self.call(proxy, op, std::ptr::null(), (self.proxy_get_version)(proxy), WL_MARSHAL_FLAG_DESTROY, &mut []); }
    }
    pub unsafe fn seat_get_pointer(&self, seat: *mut c_void) -> *mut c_void {
        self.call(seat, 0, self.iface_pointer, (self.proxy_get_version)(seat), 0, &mut [WlArg { n: 0 }])
    }
    pub unsafe fn seat_get_keyboard(&self, seat: *mut c_void) -> *mut c_void {
        self.call(seat, 1, self.iface_keyboard, (self.proxy_get_version)(seat), 0, &mut [WlArg { n: 0 }])
    }
    pub unsafe fn ddm_get_data_device(&self, ddm: *mut c_void, seat: *mut c_void) -> *mut c_void {
        self.call(ddm, 1, self.iface_data_device, (self.proxy_get_version)(ddm), 0, &mut [WlArg { n: 0 }, WlArg { o: seat }])
    }
    pub unsafe fn offer_accept(&self, offer: *mut c_void, serial: u32, mime: *const c_char) {
        self.call(offer, 0, std::ptr::null(), (self.proxy_get_version)(offer), 0, &mut [WlArg { u: serial }, WlArg { s: mime }]);
    }
    pub unsafe fn offer_receive(&self, offer: *mut c_void, mime: *const c_char, fd: i32) {
        self.call(offer, 1, std::ptr::null(), (self.proxy_get_version)(offer), 0, &mut [WlArg { s: mime }, WlArg { h: fd }]);
    }
    pub unsafe fn offer_set_actions(&self, offer: *mut c_void, actions: u32, pref: u32) {
        if unsafe { (self.proxy_get_version)(offer) } >= 3 {
            self.call(offer, 4, std::ptr::null(), (self.proxy_get_version)(offer), 0, &mut [WlArg { u: actions }, WlArg { u: pref }]);
        }
    }
    pub unsafe fn offer_finish(&self, offer: *mut c_void) {
        if unsafe { (self.proxy_get_version)(offer) } >= 3 {
            self.call(offer, 3, std::ptr::null(), (self.proxy_get_version)(offer), 0, &mut []);
        }
    }
}

pub const LIBDECOR_STATE_FULLSCREEN: u32 = 1 << 2;

#[repr(C)]
pub struct LibdecorInterface {
    pub error: unsafe extern "C" fn(*mut c_void, c_int, *const c_char),
    pub reserved: [Option<unsafe extern "C" fn()>; 10],
}

#[repr(C)]
pub struct LibdecorFrameInterface {
    pub configure: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void),
    pub close: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub commit: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub dismiss_popup: unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void),
    pub reserved: [Option<unsafe extern "C" fn()>; 10],
}

pub struct DecorLib {
    pub new: unsafe extern "C" fn(*mut c_void, *mut LibdecorInterface) -> *mut c_void,
    pub unref: unsafe extern "C" fn(*mut c_void),
    pub get_fd: unsafe extern "C" fn(*mut c_void) -> c_int,
    pub dispatch: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    pub decorate: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut LibdecorFrameInterface, *mut c_void) -> *mut c_void,
    pub frame_unref: unsafe extern "C" fn(*mut c_void),
    pub frame_set_title: unsafe extern "C" fn(*mut c_void, *const c_char),
    pub frame_set_app_id: unsafe extern "C" fn(*mut c_void, *const c_char),
    pub frame_set_min_content_size: unsafe extern "C" fn(*mut c_void, c_int, c_int),
    pub frame_map: unsafe extern "C" fn(*mut c_void),
    pub frame_commit: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void),
    pub frame_set_fullscreen: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub frame_unset_fullscreen: unsafe extern "C" fn(*mut c_void),
    pub state_new: unsafe extern "C" fn(c_int, c_int) -> *mut c_void,
    pub state_free: unsafe extern "C" fn(*mut c_void),
    pub cfg_get_content_size: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_int, *mut c_int) -> bool,
    pub cfg_get_window_state: unsafe extern "C" fn(*mut c_void, *mut u32) -> bool,
}

impl DecorLib {
    pub unsafe fn load() -> Result<Self, String> {
        let h = open_so(&[c"libdecor-0.so.0", c"libdecor-0.so"])?;
        Ok(Self {
            new: sym(h, c"libdecor_new")?,
            unref: sym(h, c"libdecor_unref")?,
            get_fd: sym(h, c"libdecor_get_fd")?,
            dispatch: sym(h, c"libdecor_dispatch")?,
            decorate: sym(h, c"libdecor_decorate")?,
            frame_unref: sym(h, c"libdecor_frame_unref")?,
            frame_set_title: sym(h, c"libdecor_frame_set_title")?,
            frame_set_app_id: sym(h, c"libdecor_frame_set_app_id")?,
            frame_set_min_content_size: sym(h, c"libdecor_frame_set_min_content_size")?,
            frame_map: sym(h, c"libdecor_frame_map")?,
            frame_commit: sym(h, c"libdecor_frame_commit")?,
            frame_set_fullscreen: sym(h, c"libdecor_frame_set_fullscreen")?,
            frame_unset_fullscreen: sym(h, c"libdecor_frame_unset_fullscreen")?,
            state_new: sym(h, c"libdecor_state_new")?,
            state_free: sym(h, c"libdecor_state_free")?,
            cfg_get_content_size: sym(h, c"libdecor_configuration_get_content_size")?,
            cfg_get_window_state: sym(h, c"libdecor_configuration_get_window_state")?,
        })
    }
}

pub struct XkbLib {
    pub ctx_new: unsafe extern "C" fn(u32) -> *mut c_void,
    pub ctx_unref: unsafe extern "C" fn(*mut c_void),
    pub keymap_from_str: unsafe extern "C" fn(*mut c_void, *const c_char, u32, u32) -> *mut c_void,
    pub keymap_unref: unsafe extern "C" fn(*mut c_void),
    pub state_new: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub state_unref: unsafe extern "C" fn(*mut c_void),
    pub state_update_mask: unsafe extern "C" fn(*mut c_void, u32, u32, u32, u32, u32, u32) -> u32,
    pub state_key_get_one_sym: unsafe extern "C" fn(*mut c_void, u32) -> u32,
    pub state_key_get_utf8: unsafe extern "C" fn(*mut c_void, u32, *mut c_char, usize) -> c_int,
    pub state_mod_active: unsafe extern "C" fn(*mut c_void, *const c_char, u32) -> c_int,
}

impl XkbLib {
    pub unsafe fn load() -> Result<Self, String> {
        let h = open_so(&[c"libxkbcommon.so.0", c"libxkbcommon.so"])?;
        Ok(Self {
            ctx_new: sym(h, c"xkb_context_new")?,
            ctx_unref: sym(h, c"xkb_context_unref")?,
            keymap_from_str: sym(h, c"xkb_keymap_new_from_string")?,
            keymap_unref: sym(h, c"xkb_keymap_unref")?,
            state_new: sym(h, c"xkb_state_new")?,
            state_unref: sym(h, c"xkb_state_unref")?,
            state_update_mask: sym(h, c"xkb_state_update_mask")?,
            state_key_get_one_sym: sym(h, c"xkb_state_key_get_one_sym")?,
            state_key_get_utf8: sym(h, c"xkb_state_key_get_utf8")?,
            state_mod_active: sym(h, c"xkb_state_mod_name_is_active")?,
        })
    }
}

#[repr(C)]
pub struct PaSampleSpec { pub format: i32, pub rate: u32, pub channels: u8 }
#[repr(C)]
pub struct PaBufferAttr { pub maxlength: u32, pub tlength: u32, pub prebuf: u32, pub minreq: u32, pub fragsize: u32 }

pub struct PulseLib {
    pub new: unsafe extern "C" fn(*const c_char, *const c_char, i32, *const c_char, *const c_char, *const PaSampleSpec, *const c_void, *const PaBufferAttr, *mut c_int) -> *mut c_void,
    pub write: unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_int) -> c_int,
    pub drain: unsafe extern "C" fn(*mut c_void, *mut c_int) -> c_int,
    pub free: unsafe extern "C" fn(*mut c_void),
}

impl PulseLib {
    pub unsafe fn load() -> Option<Self> {
        let h = open_so(&[c"libpulse-simple.so.0", c"libpulse-simple.so"]).ok()?;
        Some(Self { new: sym(h, c"pa_simple_new").ok()?, write: sym(h, c"pa_simple_write").ok()?, drain: sym(h, c"pa_simple_drain").ok()?, free: sym(h, c"pa_simple_free").ok()? })
    }
}
