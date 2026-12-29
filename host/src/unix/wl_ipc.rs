//! Framing and SCM_RIGHTS shared-memory transport between the Wayland UI parent and runtime child.
use std::ffi::CStr;
use std::os::fd::RawFd;

pub const MAX_MSG: usize = 16384;
pub const MAX_RECTS: usize = 4;

#[derive(Debug, Clone, PartialEq)]
pub enum UiAsk { Close, Turn, Full(bool), Fps(u32), Meter, Net }

#[derive(Debug, Clone, PartialEq)]
pub enum ToUi {
    AttachShm { fd: RawFd, w: i32, h: i32 },
    Present { buf_idx: u8, w: i32, h: i32, rects: [(i32, i32, i32, i32); MAX_RECTS], count: u8 },
    Title(String),
    State { net: bool, fps: u32, full: bool, typing: bool },
    Audio(Vec<i16>),
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FromUi {
    Touch { action: i32, x: f32, y: f32 },
    Wheel { x: f32, y: f32, dx: f32, dy: f32, notch: bool },
    Key { down: bool, code: i32, meta: i32 },
    Text(String),
    DropFile(String),
    Ask(UiAsk),
}

#[repr(C, align(8))]
struct CmsgBuf([u8; 64]);

pub fn create_memfd(name: &CStr, size: usize) -> Result<RawFd, String> {
    unsafe {
        let fd = libc::syscall(libc::SYS_memfd_create, name.as_ptr(), libc::MFD_CLOEXEC) as i32;
        if fd < 0 { return Err(format!("memfd_create: {}", std::io::Error::last_os_error())); }
        if libc::ftruncate(fd, size as libc::off_t) != 0 {
            let e = std::io::Error::last_os_error();
            libc::close(fd);
            return Err(format!("ftruncate: {e}"));
        }
        Ok(fd)
    }
}

pub fn socket_pair() -> Result<(RawFd, RawFd), String> {
    let mut fds = [-1i32; 2];
    if unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_SEQPACKET | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC, 0, fds.as_mut_ptr()) } != 0 {
        return Err(format!("socketpair: {}", std::io::Error::last_os_error()));
    }
    Ok((fds[0], fds[1]))
}

pub fn send_msg(fd: RawFd, payload: &[u8], opt_fd: Option<RawFd>) -> Result<(), i32> {
    let mut iov = libc::iovec { iov_base: payload.as_ptr() as *mut _, iov_len: payload.len() };
    let mut cbuf = CmsgBuf([0u8; 64]);
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    unsafe {
        if let Some(sfd) = opt_fd {
            let space = libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as u32) as usize;
            msg.msg_control = cbuf.0.as_mut_ptr() as *mut _;
            msg.msg_controllen = space as _;
            let ch = libc::CMSG_FIRSTHDR(&msg);
            (*ch).cmsg_level = libc::SOL_SOCKET;
            (*ch).cmsg_type = libc::SCM_RIGHTS;
            (*ch).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as u32) as _;
            std::ptr::copy_nonoverlapping(&sfd as *const RawFd as *const u8, libc::CMSG_DATA(ch), std::mem::size_of::<RawFd>());
        }
        let r = libc::sendmsg(fd, &msg, libc::MSG_NOSIGNAL);
        if r < 0 { Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO)) } else { Ok(()) }
    }
}

pub fn recv_msg(fd: RawFd, buf: &mut [u8]) -> Result<Option<(usize, Option<RawFd>)>, i32> {
    let mut iov = libc::iovec { iov_base: buf.as_mut_ptr() as *mut _, iov_len: buf.len() };
    let mut cbuf = CmsgBuf([0u8; 64]);
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = cbuf.0.as_mut_ptr() as *mut _;
    msg.msg_controllen = cbuf.0.len() as _;
    unsafe {
        let r = libc::recvmsg(fd, &mut msg, libc::MSG_CMSG_CLOEXEC);
        if r == 0 { return Err(0); }
        if r < 0 {
            let e = std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO);
            return if e == libc::EAGAIN || e == libc::EWOULDBLOCK { Ok(None) } else { Err(e) };
        }
        let mut recvd_fd = None;
        let mut ch = libc::CMSG_FIRSTHDR(&msg);
        while !ch.is_null() {
            if (*ch).cmsg_level == libc::SOL_SOCKET && (*ch).cmsg_type == libc::SCM_RIGHTS && (*ch).cmsg_len as usize >= libc::CMSG_LEN(4) as usize {
                let mut f = -1i32;
                std::ptr::copy_nonoverlapping(libc::CMSG_DATA(ch), &mut f as *mut RawFd as *mut u8, std::mem::size_of::<RawFd>());
                recvd_fd = Some(f);
            }
            ch = libc::CMSG_NXTHDR(&msg, ch);
        }
        Ok(Some((r as usize, recvd_fd)))
    }
}

fn put_u32(out: &mut [u8], o: &mut usize, v: u32) { out[*o..*o + 4].copy_from_slice(&v.to_le_bytes()); *o += 4; }
fn put_i32(out: &mut [u8], o: &mut usize, v: i32) { put_u32(out, o, v as u32); }
fn put_f32(out: &mut [u8], o: &mut usize, v: f32) { put_u32(out, o, v.to_bits()); }
fn get_u32(d: &[u8], o: &mut usize) -> Option<u32> { let b = d.get(*o..*o + 4)?; *o += 4; Some(u32::from_le_bytes(b.try_into().ok()?)) }
fn get_i32(d: &[u8], o: &mut usize) -> Option<i32> { get_u32(d, o).map(|v| v as i32) }
fn get_f32(d: &[u8], o: &mut usize) -> Option<f32> { get_u32(d, o).map(f32::from_bits) }
fn put_str(out: &mut [u8], o: &mut usize, s: &str, max: usize) { let b = s.as_bytes(); let n = b.len().min(max).min(out.len().saturating_sub(*o + 2)); out[*o..*o + 2].copy_from_slice(&(n as u16).to_le_bytes()); *o += 2; out[*o..*o + n].copy_from_slice(&b[..n]); *o += n; }
fn get_str(d: &[u8], o: &mut usize) -> Option<String> { let n = u16::from_le_bytes(d.get(*o..*o + 2)?.try_into().ok()?) as usize; *o += 2; Some(String::from_utf8_lossy(d.get(*o..*o + n)?).into_owned()) }

pub fn encode_to_ui(msg: &ToUi, out: &mut [u8]) -> (usize, Option<RawFd>) {
    let mut o = 1;
    match msg {
        ToUi::AttachShm { fd, w, h } => { out[0] = 1; put_i32(out, &mut o, *w); put_i32(out, &mut o, *h); (o, Some(*fd)) }
        ToUi::Present { buf_idx, w, h, rects, count } => {
            out[0] = 2; out[o] = *buf_idx; out[o + 1] = (*count as usize).min(MAX_RECTS) as u8; o += 2;
            put_i32(out, &mut o, *w); put_i32(out, &mut o, *h);
            for r in &rects[..(*count as usize).min(MAX_RECTS)] { for x in [r.0, r.1, r.2, r.3] { put_i32(out, &mut o, x); } }
            (o, None)
        }
        ToUi::Title(s) => { out[0] = 3; put_str(out, &mut o, s, 256); (o, None) }
        ToUi::State { net, fps, full, typing } => { out[0] = 4; out[o] = *net as u8 | ((*full as u8) << 1) | ((*typing as u8) << 2); o += 1; put_u32(out, &mut o, *fps); (o, None) }
        ToUi::Audio(pcm) => { out[0] = 5; let max = ((out.len() - 3) / 2).min(pcm.len()); put_str_len(out, &mut o, max); for s in &pcm[..max] { out[o..o + 2].copy_from_slice(&s.to_le_bytes()); o += 2; } (o, None) }
        ToUi::Quit => { out[0] = 6; (1, None) }
    }
}
fn put_str_len(out: &mut [u8], o: &mut usize, n: usize) { out[*o..*o + 2].copy_from_slice(&(n as u16).to_le_bytes()); *o += 2; }

pub fn decode_to_ui(d: &[u8], fd: Option<RawFd>) -> Option<ToUi> {
    let mut o = 1;
    match *d.first()? {
        1 => Some(ToUi::AttachShm { fd: fd?, w: get_i32(d, &mut o)?, h: get_i32(d, &mut o)? }),
        2 => {
            let (buf_idx, count) = (*d.get(1)?, (*d.get(2)?).min(MAX_RECTS as u8)); o = 3;
            let (w, h) = (get_i32(d, &mut o)?, get_i32(d, &mut o)?);
            let mut rects = [(0, 0, 0, 0); MAX_RECTS];
            for r in &mut rects[..count as usize] { *r = (get_i32(d, &mut o)?, get_i32(d, &mut o)?, get_i32(d, &mut o)?, get_i32(d, &mut o)?); }
            Some(ToUi::Present { buf_idx, w, h, rects, count })
        }
        3 => Some(ToUi::Title(get_str(d, &mut o)?)),
        4 => { let f = *d.get(1)?; o = 2; Some(ToUi::State { net: f & 1 != 0, full: f & 2 != 0, typing: f & 4 != 0, fps: get_u32(d, &mut o)? }) }
        5 => { let n = u16::from_le_bytes(d.get(1..3)?.try_into().ok()?) as usize; let b = d.get(3..3 + n * 2)?; Some(ToUi::Audio(b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect())) }
        6 => Some(ToUi::Quit),
        _ => None,
    }
}

pub fn encode_from_ui(msg: &FromUi, out: &mut [u8]) -> usize {
    let mut o = 1;
    match msg {
        FromUi::Touch { action, x, y } => { out[0] = 1; put_i32(out, &mut o, *action); put_f32(out, &mut o, *x); put_f32(out, &mut o, *y); }
        FromUi::Wheel { x, y, dx, dy, notch } => { out[0] = 2; put_f32(out, &mut o, *x); put_f32(out, &mut o, *y); put_f32(out, &mut o, *dx); put_f32(out, &mut o, *dy); out[o] = *notch as u8; o += 1; }
        FromUi::Key { down, code, meta } => { out[0] = 3; out[o] = *down as u8; o += 1; put_i32(out, &mut o, *code); put_i32(out, &mut o, *meta); }
        FromUi::Text(s) => { out[0] = 4; put_str(out, &mut o, s, 4096); }
        FromUi::DropFile(s) => { out[0] = 5; put_str(out, &mut o, s, 4096); }
        FromUi::Ask(a) => { out[0] = 6; match a { UiAsk::Close => out[1] = 1, UiAsk::Turn => out[1] = 2, UiAsk::Full(b) => { out[1] = 3; out[2] = *b as u8; o = 3; return o; } UiAsk::Fps(n) => { out[1] = 4; o = 2; put_u32(out, &mut o, *n); return o; } UiAsk::Meter => out[1] = 5, UiAsk::Net => out[1] = 6 } o = 2; }
    }
    o
}

pub fn decode_from_ui(d: &[u8]) -> Option<FromUi> {
    let mut o = 1;
    match *d.first()? {
        1 => Some(FromUi::Touch { action: get_i32(d, &mut o)?, x: get_f32(d, &mut o)?, y: get_f32(d, &mut o)? }),
        2 => Some(FromUi::Wheel { x: get_f32(d, &mut o)?, y: get_f32(d, &mut o)?, dx: get_f32(d, &mut o)?, dy: get_f32(d, &mut o)?, notch: *d.get(o)? != 0 }),
        3 => { let down = *d.get(1)? != 0; o = 2; Some(FromUi::Key { down, code: get_i32(d, &mut o)?, meta: get_i32(d, &mut o)? }) }
        4 => Some(FromUi::Text(get_str(d, &mut o)?)),
        5 => Some(FromUi::DropFile(get_str(d, &mut o)?)),
        6 => Some(FromUi::Ask(match *d.get(1)? {
            1 => UiAsk::Close, 2 => UiAsk::Turn, 3 => UiAsk::Full(*d.get(2)? != 0),
            4 => { o = 2; UiAsk::Fps(get_u32(d, &mut o)?) }
            5 => UiAsk::Meter, 6 => UiAsk::Net, _ => return None,
        })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_and_scm_rights() {
        let mut buf = [0u8; MAX_MSG];
        let mut r = [(0, 0, 0, 0); MAX_RECTS]; r[0] = (1, 2, 100, 200);
        for m in [
            ToUi::Present { buf_idx: 1, w: 480, h: 854, rects: r, count: 1 },
            ToUi::Title("Tinydroid, 42 MB RAM".into()),
            ToUi::State { net: true, fps: 60, full: false, typing: true },
            ToUi::Audio(vec![123, -456, 789, -10]),
            ToUi::Quit,
        ] {
            let (n, fd) = encode_to_ui(&m, &mut buf);
            assert_eq!(decode_to_ui(&buf[..n], fd), Some(m));
        }
        for m in [
            FromUi::Touch { action: 0, x: 12.5, y: 34.25 },
            FromUi::Wheel { x: 10., y: 20., dx: 0., dy: -42., notch: true },
            FromUi::Key { down: true, code: 66, meta: 0x41 },
            FromUi::Text("halo".into()),
            FromUi::DropFile("/tmp/app.apk".into()),
            FromUi::Ask(UiAsk::Full(true)),
            FromUi::Ask(UiAsk::Fps(90)),
        ] {
            let n = encode_from_ui(&m, &mut buf);
            assert_eq!(decode_from_ui(&buf[..n]), Some(m));
        }
        let (a, b) = socket_pair().unwrap();
        let mfd = create_memfd(c"td-test", 4096).unwrap();
        unsafe {
            let p = libc::mmap(std::ptr::null_mut(), 4096, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, mfd, 0);
            *(p as *mut u32) = 0x1234_5678;
            libc::munmap(p, 4096);
        }
        let (n, sfd) = encode_to_ui(&ToUi::AttachShm { fd: mfd, w: 32, h: 32 }, &mut buf);
        send_msg(a, &buf[..n], sfd).unwrap();
        unsafe { libc::close(mfd); }
        let (rn, rfd) = recv_msg(b, &mut buf).unwrap().unwrap();
        let ToUi::AttachShm { fd: got_fd, w, h } = decode_to_ui(&buf[..rn], rfd).unwrap() else { panic!() };
        assert_eq!((w, h), (32, 32));
        unsafe {
            let p = libc::mmap(std::ptr::null_mut(), 4096, libc::PROT_READ, libc::MAP_SHARED, got_fd, 0);
            assert_eq!(*(p as *const u32), 0x1234_5678);
            libc::munmap(p, 4096); libc::close(got_fd); libc::close(a); libc::close(b);
        }
    }
}
