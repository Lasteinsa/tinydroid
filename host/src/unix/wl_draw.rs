//! Pixel composition for the native Wayland window (XRGB8888 framebuffer + bottom control bar).

pub const BAR_H: i32 = 36;
pub const BUTTONS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub at: (i32, i32, i32, i32), // x, y, w, h of Android surface inside window
    pub bar_top: i32,
}

pub fn layout(win: (i32, i32), dev: (i32, i32), full: bool) -> Layout {
    let cw = win.0.max(1);
    let ch = win.1.max(1);
    let bar_top = if full { ch } else { (ch - BAR_H).max(0) };
    let avail_h = bar_top.max(1);
    let dw = dev.0.max(1) as f32;
    let dh = dev.1.max(1) as f32;
    let k = (cw as f32 / dw).min(avail_h as f32 / dh);
    let (aw, ah) = if k >= 1.0 && k < 1.02 { (dev.0.min(cw), dev.1.min(avail_h)) } else { ((dw * k).round().max(1.0) as i32, (dh * k).round().max(1.0) as i32) };
    let (aw, ah) = (aw.min(cw), ah.min(avail_h));
    Layout { at: ((cw - aw) / 2, (avail_h - ah) / 2, aw, ah), bar_top }
}

pub fn hit_button(win_w: i32, win_h: i32, bar_top: i32, x: i32, y: i32) -> i32 {
    if y < bar_top || y >= win_h || x < 0 || x >= win_w || win_w <= 0 { return -1; }
    ((x * BUTTONS as i32) / win_w).clamp(0, BUTTONS as i32 - 1)
}

pub fn to_device(lay: &Layout, dev: (i32, i32), x: f32, y: f32) -> (f32, f32) {
    let (ax, ay, aw, ah) = lay.at;
    let gx = (x - ax as f32) * dev.0 as f32 / aw.max(1) as f32;
    let gy = (y - ay as f32) * dev.1 as f32 / ah.max(1) as f32;
    (gx.clamp(0.0, (dev.0 - 1).max(0) as f32), gy.clamp(0.0, (dev.1 - 1).max(0) as f32))
}

fn fill_rect(dst: &mut [u32], stride: usize, win: (i32, i32), x: i32, y: i32, w: i32, h: i32, color: u32) {
    let x0 = x.max(0) as usize;
    let y0 = y.max(0) as usize;
    let x1 = (x + w).min(win.0).max(0) as usize;
    let y1 = (y + h).min(win.1).max(0) as usize;
    if x0 >= x1 || y0 >= y1 { return; }
    for row in y0..y1 {
        let base = row * stride;
        dst[base + x0..base + x1].fill(color);
    }
}

fn glyph(c: u8) -> [u8; 7] {
    match c {
        b'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        b'B' => [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
        b'C' => [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
        b'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        b'F' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        b'H' => [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        b'I' => [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
        b'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        b'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        b'M' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        b'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        b'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        b'R' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        b'T' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        b'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        b'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1b, 0x11],
        _ => [0; 7],
    }
}

fn draw_label(dst: &mut [u32], stride: usize, win: (i32, i32), rx: i32, ry: i32, rw: i32, rh: i32, text: &str, color: u32) {
    let scale = if rw < 70 { 1 } else { 2 };
    let tw = (text.len() as i32 * 6 - 1).max(0) * scale;
    let th = 7 * scale;
    let x0 = rx + (rw - tw) / 2;
    let y0 = ry + (rh - th) / 2;
    for (ci, &b) in text.as_bytes().iter().enumerate() {
        let bits = glyph(b);
        let cx = x0 + ci as i32 * 6 * scale;
        for (ry, row) in bits.iter().enumerate() {
            for px in 0..5 {
                if row & (1 << (4 - px)) != 0 {
                    fill_rect(dst, stride, win, cx + px * scale, y0 + ry as i32 * scale, scale, scale, color);
                }
            }
        }
    }
}

pub fn composite(dst: &mut [u32], win: (i32, i32), src: Option<(&[u32], (i32, i32))>, lay: &Layout, net: bool, full: bool, hover: i32) {
    let stride = win.0.max(0) as usize;
    if stride == 0 || win.1 <= 0 || dst.len() < stride * win.1 as usize { return; }
    let bg = if full { 0xff00_0000 } else { 0xff0a_0f1c };
    let (ax, ay, aw, ah) = lay.at;
    fill_rect(dst, stride, win, 0, 0, win.0, ay, bg);
    fill_rect(dst, stride, win, 0, ay + ah, win.0, lay.bar_top - (ay + ah), bg);
    fill_rect(dst, stride, win, 0, ay, ax, ah, bg);
    fill_rect(dst, stride, win, ax + aw, ay, win.0 - (ax + aw), ah, bg);

    match src {
        Some((px, (dw, dh))) if dw > 0 && dh > 0 && aw > 0 && ah > 0 && px.len() >= (dw * dh) as usize => {
            if aw == dw && ah == dh && ax >= 0 && ay >= 0 && ax + aw <= win.0 && ay + ah <= win.1 {
                for y in 0..ah as usize {
                    let s = y * dw as usize;
                    let d = (ay as usize + y) * stride + ax as usize;
                    dst[d..d + aw as usize].copy_from_slice(&px[s..s + aw as usize]);
                }
            } else {
                let x_map: Vec<usize> = (0..aw as usize).map(|x| ((x * dw as usize) / aw as usize).min(dw as usize - 1)).collect();
                for y in 0..ah as usize {
                    let dy = ay + y as i32;
                    if dy < 0 || dy >= win.1 { continue; }
                    let sy = ((y * dh as usize) / ah as usize).min(dh as usize - 1) * dw as usize;
                    let d_row = dy as usize * stride;
                    for (x, &sx) in x_map.iter().enumerate() {
                        let dx = ax + x as i32;
                        if dx >= 0 && dx < win.0 { dst[d_row + dx as usize] = px[sy + sx]; }
                    }
                }
            }
        }
        _ => fill_rect(dst, stride, win, ax, ay, aw, ah, 0xff0b_2a6f),
    }

    if lay.bar_top < win.1 {
        let bh = win.1 - lay.bar_top;
        let labels = ["BACK", "HOME", "ROTATE", if net { "NET ON" } else { "NET OFF" }, if full { "WIN" } else { "FULL" }];
        for (i, label) in labels.iter().enumerate() {
            let x0 = win.0 * i as i32 / BUTTONS as i32;
            let x1 = win.0 * (i as i32 + 1) / BUTTONS as i32;
            let bg_c = if hover == i as i32 { 0xff22_3052 } else { 0xff12_1826 };
            let fg_c = if i == 3 && !net { 0xff7a_869e } else { 0xffe8_eefc };
            fill_rect(dst, stride, win, x0, lay.bar_top, x1 - x0, bh, bg_c);
            if i > 0 { fill_rect(dst, stride, win, x0, lay.bar_top + 6, 1, (bh - 12).max(1), 0xff27_375f); }
            draw_label(dst, stride, win, x0, lay.bar_top, x1 - x0, bh, label, fg_c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_and_hit_tests() {
        let l = layout((480, 890), (480, 854), false);
        assert_eq!((l.at, l.bar_top), ((0, 0, 480, 854), 854));
        assert_eq!(hit_button(480, 890, l.bar_top, 10, 100), -1);
        assert_eq!(hit_button(480, 890, l.bar_top, 10, 860), 0);
        assert_eq!(hit_button(480, 890, l.bar_top, 470, 880), 4);
        let lf = layout((1920, 1080), (480, 854), true);
        assert_eq!(lf.bar_top, 1080);
        assert_eq!(lf.at.3, 1080);
        let mut dst = vec![0u32; 480 * 890];
        let src = vec![0xff11_2233u32; 480 * 854];
        composite(&mut dst, (480, 890), Some((&src, (480, 854))), &l, true, false, 2);
        assert_eq!(dst[0], 0xff11_2233);
        let g = to_device(&l, (480, 854), 240.0, 427.0);
        assert!((g.0 - 240.0).abs() < 1.0 && (g.1 - 427.0).abs() < 1.0);
    }
}
