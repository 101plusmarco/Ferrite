//! Push-to-Talk shortcut handling (global on Windows via Raw Input, registered
//! only while Push-to-Talk is enabled, and recorded from focused egui events).

use eframe::egui::{self, Key, PointerButton};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::Once;

/// The Push-to-Talk key (a Windows virtual-key code); 0 = voice activity.
static PTT_KEY: AtomicU32 = AtomicU32::new(0);
#[cfg(windows)]
static WATCHER: Once = Once::new();
#[cfg(windows)]
static INPUT_HWND: AtomicIsize = AtomicIsize::new(0);

/// How long you keep sending after letting go (Discord's default release delay).
#[cfg(windows)]
const RELEASE_MS: u32 = 20;

/// The middle mouse button's code.
pub const MIDDLE_BUTTON: u32 = 4;

/// Whether `vk` is the Push-to-Talk key right now.
pub fn is_push_to_talk(vk: u32) -> bool {
    vk != 0 && PTT_KEY.load(Ordering::Acquire) == vk
}

/// Record a Push-to-Talk key or extra mouse button from focused egui input.
pub fn record_from_egui(ctx: &egui::Context) -> Option<u32> {
    ctx.input(|i| {
        for event in &i.events {
            match event {
                egui::Event::PointerButton { button, pressed: true, .. } => match button {
                    PointerButton::Middle => return Some(MIDDLE_BUTTON),
                    PointerButton::Extra1 => return Some(5),
                    PointerButton::Extra2 => return Some(6),
                    _ => {}
                },
                egui::Event::Key { key, pressed: true, repeat: false, .. } => {
                    if let Some(vk) = egui_key_to_vk(*key) {
                        return Some(vk);
                    }
                }
                _ => {}
            }
        }
        if i.modifiers.shift {
            return Some(0xa0);
        }
        if i.modifiers.ctrl {
            return Some(0xa2);
        }
        if i.modifiers.alt {
            return Some(0xa4);
        }
        None
    })
}

fn egui_key_to_vk(key: Key) -> Option<u32> {
    Some(match key {
        Key::Backspace => 0x08,
        Key::Tab => 0x09,
        Key::Enter => 0x0d,
        Key::Space => 0x20,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::End => 0x23,
        Key::Home => 0x24,
        Key::ArrowLeft => 0x25,
        Key::ArrowUp => 0x26,
        Key::ArrowRight => 0x27,
        Key::ArrowDown => 0x28,
        Key::Insert => 0x2d,
        Key::Delete => 0x2e,
        Key::Num0 => 0x30,
        Key::Num1 => 0x31,
        Key::Num2 => 0x32,
        Key::Num3 => 0x33,
        Key::Num4 => 0x34,
        Key::Num5 => 0x35,
        Key::Num6 => 0x36,
        Key::Num7 => 0x37,
        Key::Num8 => 0x38,
        Key::Num9 => 0x39,
        Key::A => 0x41,
        Key::B => 0x42,
        Key::C => 0x43,
        Key::D => 0x44,
        Key::E => 0x45,
        Key::F => 0x46,
        Key::G => 0x47,
        Key::H => 0x48,
        Key::I => 0x49,
        Key::J => 0x4a,
        Key::K => 0x4b,
        Key::L => 0x4c,
        Key::M => 0x4d,
        Key::N => 0x4e,
        Key::O => 0x4f,
        Key::P => 0x50,
        Key::Q => 0x51,
        Key::R => 0x52,
        Key::S => 0x53,
        Key::T => 0x54,
        Key::U => 0x55,
        Key::V => 0x56,
        Key::W => 0x57,
        Key::X => 0x58,
        Key::Y => 0x59,
        Key::Z => 0x5a,
        Key::F1 => 0x70,
        Key::F2 => 0x71,
        Key::F3 => 0x72,
        Key::F4 => 0x73,
        Key::F5 => 0x74,
        Key::F6 => 0x75,
        Key::F7 => 0x76,
        Key::F8 => 0x77,
        Key::F9 => 0x78,
        Key::F10 => 0x79,
        Key::F11 => 0x7a,
        Key::F12 => 0x7b,
        Key::F13 => 0x7c,
        Key::F14 => 0x7d,
        Key::F15 => 0x7e,
        Key::F16 => 0x7f,
        Key::F17 => 0x80,
        Key::F18 => 0x81,
        Key::F19 => 0x82,
        Key::F20 => 0x83,
        Key::F21 => 0x84,
        Key::F22 => 0x85,
        Key::F23 => 0x86,
        Key::F24 => 0x87,
        Key::Semicolon => 0xba,
        Key::Equals => 0xbb,
        Key::Comma => 0xbc,
        Key::Minus => 0xbd,
        Key::Period => 0xbe,
        Key::Slash => 0xbf,
        Key::Backtick => 0xc0,
        Key::OpenBracket => 0xdb,
        Key::Backslash => 0xdc,
        Key::CloseBracket => 0xdd,
        Key::Quote => 0xde,
        _ => return None,
    })
}

/// What to call a key in the settings.
pub fn name(vk: u32) -> String {
    match vk {
        0 => crate::i18n::tr("None").into(),
        MIDDLE_BUTTON => crate::i18n::tr("Middle Mouse").into(),
        5 => crate::i18n::tr("Mouse 4").into(),
        6 => crate::i18n::tr("Mouse 5").into(),
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0d => "Enter".into(),
        0x13 => "Pause".into(),
        0x14 => "Caps Lock".into(),
        0x1b => "Esc".into(),
        0x20 => crate::i18n::tr("Space").into(),
        0x21 => "Page Up".into(),
        0x22 => "Page Down".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2d => "Insert".into(),
        0x2e => "Delete".into(),
        0x30..=0x39 | 0x41..=0x5a => char::from_u32(vk).map(String::from).unwrap_or_default(),
        0x60..=0x69 => crate::i18n::trf("Numpad {n}", &[("n", &(vk - 0x60))]),
        0x6a => "Numpad *".into(),
        0x6b => "Numpad +".into(),
        0x6d => "Numpad -".into(),
        0x6e => "Numpad .".into(),
        0x6f => "Numpad /".into(),
        0x70..=0x87 => format!("F{}", vk - 0x6f),
        0x90 => "Num Lock".into(),
        0x91 => "Scroll Lock".into(),
        0xa0 => "Left Shift".into(),
        0xa1 => "Right Shift".into(),
        0xa2 => "Left Ctrl".into(),
        0xa3 => "Right Ctrl".into(),
        0xa4 => "Left Alt".into(),
        0xa5 => "Right Alt".into(),
        0xba => ";".into(),
        0xbb => "=".into(),
        0xbc => ",".into(),
        0xbd => "-".into(),
        0xbe => ".".into(),
        0xbf => "/".into(),
        0xc0 => "`".into(),
        0xdb => "[".into(),
        0xdc => "\\".into(),
        0xdd => "]".into(),
        0xde => "'".into(),
        other => crate::i18n::trf("Key {code}", &[("code", &format_args!("{other:#04x}"))]),
    }
}

/// Voice & Video → Input Mode: `Some(key)` sends your microphone only while
/// that key is held; `None` goes back to voice activity.
pub fn set_push_to_talk(key: Option<u32>) {
    let key = key.filter(|k| *k != 0);
    let before = PTT_KEY.swap(key.unwrap_or(0), Ordering::AcqRel);
    if key.is_none() {
        voice::set_push_to_talk(None);
        #[cfg(windows)]
        win_raw::notify_change();
        return;
    }
    if before == 0 {
        voice::set_push_to_talk(Some(false));
    }
    #[cfg(windows)]
    {
        WATCHER.call_once(win_raw::start);
        win_raw::notify_change();
    }
}

#[cfg(windows)]
mod win_raw {
    use super::{INPUT_HWND, MIDDLE_BUTTON, PTT_KEY, RELEASE_MS};
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VSC_TO_VK_EX};
    use windows_sys::Win32::UI::Input::{
        GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
        RAWINPUTHEADER, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, KillTimer, PostMessageW,
        RegisterClassW, SetTimer, HWND_MESSAGE, MSG, RI_KEY_BREAK, RI_KEY_E0,
        RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP, RI_MOUSE_BUTTON_5_DOWN,
        RI_MOUSE_BUTTON_5_UP, RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_UP, WM_INPUT,
        WM_TIMER, WM_USER, WNDCLASSW,
    };

    const WM_SYNC_PTT: u32 = WM_USER + 1;
    const RELEASE_TIMER: usize = 1;
    const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
    const HID_USAGE_GENERIC_MOUSE: u16 = 0x02;
    const HID_USAGE_GENERIC_KEYBOARD: u16 = 0x06;

    pub fn start() {
        let _ = std::thread::Builder::new().name("rustcord-ptt".into()).spawn(|| unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let class: Vec<u16> = "FerritePttInput\0".encode_utf16().collect();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinst,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return;
            }
            INPUT_HWND.store(hwnd as isize, Ordering::Release);
            sync_registration(hwnd);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
            INPUT_HWND.store(0, Ordering::Release);
        });
    }

    pub fn notify_change() {
        let hwnd = INPUT_HWND.load(Ordering::Acquire);
        if hwnd != 0 {
            unsafe { PostMessageW(hwnd as HWND, WM_SYNC_PTT, 0, 0) };
        }
    }

    unsafe fn sync_registration(hwnd: HWND) {
        let vk = PTT_KEY.load(Ordering::Acquire);
        let want_mouse = matches!(vk, MIDDLE_BUTTON | 5 | 6);
        let want_kbd = vk >= 8;
        let devices = [
            RAWINPUTDEVICE {
                usUsagePage: HID_USAGE_PAGE_GENERIC,
                usUsage: HID_USAGE_GENERIC_MOUSE,
                dwFlags: if want_mouse { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
                hwndTarget: if want_mouse { hwnd } else { std::ptr::null_mut() },
            },
            RAWINPUTDEVICE {
                usUsagePage: HID_USAGE_PAGE_GENERIC,
                usUsage: HID_USAGE_GENERIC_KEYBOARD,
                dwFlags: if want_kbd { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
                hwndTarget: if want_kbd { hwnd } else { std::ptr::null_mut() },
            },
        ];
        RegisterRawInputDevices(
            devices.as_ptr(),
            devices.len() as u32,
            std::mem::size_of::<RAWINPUTDEVICE>() as u32,
        );
    }

    unsafe fn handle_raw_input(hwnd: HWND, lparam: LPARAM) {
        let target = PTT_KEY.load(Ordering::Acquire);
        if target == 0 {
            return;
        }
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        let copied = GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            (&mut raw as *mut RAWINPUT).cast(),
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        );
        if copied == u32::MAX {
            return;
        }
        let state = match raw.header.dwType {
            RIM_TYPEKEYBOARD => {
                let k = raw.data.keyboard;
                let vk = match k.VKey {
                    0x10 => MapVirtualKeyW(k.MakeCode as u32, MAPVK_VSC_TO_VK_EX),
                    0x11 => if k.Flags & RI_KEY_E0 as u16 != 0 { 0xa3 } else { 0xa2 },
                    0x12 => if k.Flags & RI_KEY_E0 as u16 != 0 { 0xa5 } else { 0xa4 },
                    other => other as u32,
                };
                (vk == target).then_some(k.Flags & RI_KEY_BREAK as u16 == 0)
            }
            RIM_TYPEMOUSE => {
                let flags = raw.data.mouse.Anonymous.Anonymous.usButtonFlags as u32;
                let (down_mask, up_mask) = match target {
                    MIDDLE_BUTTON => (RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_UP),
                    5 => (RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP),
                    6 => (RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_BUTTON_5_UP),
                    _ => (0, 0),
                };
                if flags & down_mask != 0 {
                    Some(true)
                } else if flags & up_mask != 0 {
                    Some(false)
                } else {
                    None
                }
            }
            _ => None,
        };
        match state {
            Some(true) => {
                KillTimer(hwnd, RELEASE_TIMER);
                voice::set_push_to_talk(Some(true));
            }
            Some(false) => {
                SetTimer(hwnd, RELEASE_TIMER, RELEASE_MS, None);
            }
            None => {}
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_SYNC_PTT => {
                KillTimer(hwnd, RELEASE_TIMER);
                sync_registration(hwnd);
                0
            }
            WM_INPUT => {
                handle_raw_input(hwnd, lparam);
                0
            }
            WM_TIMER if wparam == RELEASE_TIMER => {
                KillTimer(hwnd, RELEASE_TIMER);
                if PTT_KEY.load(Ordering::Acquire) != 0 {
                    voice::set_push_to_talk(Some(false));
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
