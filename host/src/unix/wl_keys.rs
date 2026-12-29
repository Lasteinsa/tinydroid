//! XKB keysym/UTF-8 translation into Android keycodes, modifier masks, and window hotkeys.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hotkey { ToggleFull, Rotate, Meter, Paste }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction { None, Hotkey(Hotkey), Key(i32, i32), Text(String) }

pub fn android_meta(shift: bool, ctrl: bool, alt: bool, caps: bool) -> i32 {
    (if shift { 0x41 } else { 0 }) | (if ctrl { 0x3000 } else { 0 }) | (if alt { 0x12 } else { 0 }) | (if caps { 0x10_0000 } else { 0 })
}

fn special_code(sym: u32) -> i32 {
    match sym {
        0xff08 => 67, // BackSpace
        0xff09 => 61, // Tab
        0xff0d | 0xff8d => 66, // Return / KP_Enter
        0xff1b => 4,  // Escape
        0xffff => 112, // Delete
        0xff50 => 122, // Home
        0xff51 => 21,  // Left
        0xff52 => 19,  // Up
        0xff53 => 22,  // Right
        0xff54 => 20,  // Down
        0xff55 => 92,  // Page_Up
        0xff56 => 93,  // Page_Down
        0xff57 => 123, // End
        0xff67 => 82,  // Menu
        _ => 0,
    }
}

fn game_code(sym: u32) -> i32 {
    match sym {
        0x0020 => 62,
        0x0030..=0x0039 => (sym - 0x0030 + 7) as i32,
        0x0061..=0x007a => (sym - 0x0061 + 29) as i32,
        0x0041..=0x005a => (sym - 0x0041 + 29) as i32,
        0xffb0..=0xffb9 => (sym - 0xffb0 + 144) as i32,
        0xffe1 => 59, // Shift_L
        0xffe2 => 60, // Shift_R
        0xffe3 => 113, // Control_L
        0xffe4 => 114, // Control_R
        0xffe9 => 57, // Alt_L
        0xffea => 58, // Alt_R
        0xffbe..=0xffc9 => (sym - 0xffbe + 131) as i32, // F1..F12
        0x002c => 55, 0x002e => 56, 0x002d => 69, 0x003d => 70,
        0x003b => 74, 0x0027 => 75, 0x005b => 71, 0x005d => 72,
        0x005c => 73, 0x002f => 76, 0x0060 => 68,
        _ => 0,
    }
}

fn is_printable(utf8: &str) -> bool {
    !utf8.is_empty() && utf8.chars().all(|c| !c.is_control())
}

pub fn classify(sym: u32, down: bool, shift: bool, ctrl: bool, alt: bool, caps: bool, typing: bool, utf8: &str) -> KeyAction {
    if down {
        match sym {
            0xffc8 => return KeyAction::Hotkey(Hotkey::ToggleFull), // F11
            0xffc7 => return KeyAction::Hotkey(Hotkey::Meter),      // F10
            0x0072 | 0x0052 if ctrl && !alt => return KeyAction::Hotkey(Hotkey::Rotate),
            0x0076 | 0x0056 if ctrl && !alt => return KeyAction::Hotkey(Hotkey::Paste),
            _ => {}
        }
    }
    let meta = android_meta(shift, ctrl, alt, caps);
    let sp = special_code(sym);
    if sp != 0 { return KeyAction::Key(sp, meta); }
    if typing {
        return if down && !ctrl && !alt && is_printable(utf8) { KeyAction::Text(utf8.to_string()) } else { KeyAction::None };
    }
    let gc = game_code(sym);
    if gc != 0 { return KeyAction::Key(gc, meta); }
    if down && !ctrl && !alt && is_printable(utf8) { KeyAction::Text(utf8.to_string()) } else { KeyAction::None }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key_classification() {
        assert_eq!(classify(0xffc8, true, false, false, false, false, false, ""), KeyAction::Hotkey(Hotkey::ToggleFull));
        assert_eq!(classify(0xffc7, true, false, false, false, false, true, ""), KeyAction::Hotkey(Hotkey::Meter));
        assert_eq!(classify(b'r' as u32, true, false, true, false, false, true, ""), KeyAction::Hotkey(Hotkey::Rotate));
        assert_eq!(classify(b'V' as u32, true, true, true, false, false, true, ""), KeyAction::Hotkey(Hotkey::Paste));
        assert_eq!(classify(b'a' as u32, true, false, false, false, false, true, "a"), KeyAction::Text("a".into()));
        assert_eq!(classify(b'a' as u32, false, false, false, false, false, true, "a"), KeyAction::None);
        assert_eq!(classify(b'w' as u32, true, false, false, false, false, false, "w"), KeyAction::Key(51, 0));
        assert_eq!(classify(b'w' as u32, false, false, false, false, false, false, "w"), KeyAction::Key(51, 0));
        assert_eq!(classify(0xff08, true, true, false, false, false, true, "\x08"), KeyAction::Key(67, 0x41));
        assert_eq!(classify(0x00e9, true, false, false, false, false, false, "é"), KeyAction::Text("é".into()));
    }
}
