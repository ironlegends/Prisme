//! Keycap labels follow the editor's Windows input locale. No key state is read.
use super::*;
use std::{cell::RefCell, rc::Rc};

// Report indices, not consecutive virtual keys. Two extra positions depend on
// the physical variant and deliberately keep their one-based LED number.
const KEYS: [&str; 112] = [
    "M1", "Esc", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "Prt",
    "Scr", "Brk", "M2", "`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=", "⌫",
    "Ins", "↖", "⇞", "Num", "/", "×", "−", "M3", "Tab", "Q", "W", "E", "R", "T", "Y", "U", "I",
    "O", "P", "[", "]", "\\", "Del", "↘", "⇟", "7", "8", "9", "+", "M4", "⇪", "A", "S", "D", "F",
    "G", "H", "J", "K", "L", ";", "'", "#75", "↵", "4", "5", "6", "M5", "⇧", "Z", "X", "C", "V",
    "B", "N", "M", ",", ".", "/", "#92", "⇧", "↑", "1", "2", "3", "↵", "M6", "Ctrl", "Win", "Alt",
    "Espace", "Alt", "Fn", "☰", "Ctrl", "←", "↓", "→", "0", ".",
];

pub(super) fn scan_code(index: usize) -> Option<u32> {
    Some(match index {
        18 => 0x29,
        19..=30 => 0x02 + (index - 19) as u32,
        41..=52 => 0x10 + (index - 41) as u32,
        53 => 0x2b,
        63..=73 => 0x1e + (index - 63) as u32,
        81..=90 => 0x2c + (index - 81) as u32,
        _ => return None,
    })
}

fn character(layout: HKL, scan: u32) -> Option<String> {
    let mut name = [0u16; 8];
    // SAFETY: Windows consumes a zeroed 256-byte state, the UI thread's layout
    // and a bounded UTF-16 buffer. Bit 2 leaves the keyboard state untouched.
    let n = unsafe {
        let key = MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, layout);
        if key == 0 {
            return None;
        }
        ToUnicodeEx(
            key,
            scan,
            [0u8; 256].as_ptr(),
            name.as_mut_ptr(),
            name.len() as i32,
            4,
            layout,
        )
    };
    if n == 0 {
        return None;
    }
    let text = String::from_utf16(name.get(..n.unsigned_abs() as usize)?).ok()?;
    let mut chars = text.chars();
    let ch = chars.next()?;
    if chars.next().is_some() || ch.is_control() || ch.is_whitespace() {
        return None;
    }
    Some(ch.to_uppercase().collect())
}

struct Cache {
    layout: HKL,
    language: usize,
    labels: Rc<[String; 112]>,
}

pub(super) fn current() -> Rc<[String; 112]> {
    thread_local! { static LABELS:RefCell<Option<Cache>>=const {RefCell::new(None)}; }
    // SAFETY: zero selects this UI thread. The layout handle is borrowed.
    let layout = unsafe { GetKeyboardLayout(0) };
    let language = crate::i18n::current();
    LABELS.with_borrow_mut(|store| {
        if let Some(cache) = store
            .as_ref()
            .filter(|c| c.layout == layout && c.language == language)
        {
            return cache.labels.clone();
        }
        let labels = Rc::new(std::array::from_fn(|i| {
            if i == 102 {
                return crate::i18n::text(KEYS[i]);
            }
            scan_code(i)
                .and_then(|scan| character(layout, scan))
                .unwrap_or_else(|| KEYS[i].into())
        }));
        *store = Some(Cache {
            layout,
            language,
            labels: labels.clone(),
        });
        labels
    })
}
