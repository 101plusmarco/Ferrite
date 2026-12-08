//! The notification-area (tray) icon, like Discord's and Vesktop's: click it
//! to bring RustCord up; right-click for Open, About, Reset RustCord,
//! Restart and Quit (in a dark menu). Also: Windows 11's rounded corners for
//! the frameless window.
//!
//! The icon lives on its own thread with a hidden window for its messages
//! (plain Win32: Shell_NotifyIcon, TrackPopupMenu); picks reach the app over a
//! channel and wake it.

#[cfg(not(any(windows, target_os = "linux")))]
use std::sync::mpsc::Receiver;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    About,
    /// Confirmed: log out, clear RustCord's settings and cache, restart.
    Reset,
    Restart,
    Quit,
    /// A notification of ours was clicked.
    Notification,
}

#[cfg(windows)]
pub use win::{
    apply_window_placement, has_taskbar_button, hide_to_tray, is_foreground, notify, on_frame_start, quit_signaled,
    read_window_placement, remove, restore_from_tray, round_corners, set_badge, set_main_window, set_window_icons,
    start, system_animations, system_high_contrast, system_light_theme, take_keyboard_focus, taskbar_restarted,
};
#[cfg(target_os = "linux")]
pub use linux_tray::{remove, start};

#[cfg(not(any(windows, target_os = "linux")))]
pub fn start(_: eframe::egui::Context) -> Option<Receiver<TrayAction>> {
    None
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn remove() {}
#[cfg(not(windows))]
pub fn round_corners(_: isize) {}
#[cfg(not(windows))]
pub fn set_main_window(_: isize, _: &eframe::egui::Context) {}
#[cfg(not(windows))]
pub fn on_frame_start() {}
#[cfg(not(windows))]
pub fn quit_signaled() -> bool {
    false
}
#[cfg(not(windows))]
pub fn hide_to_tray(_: isize, _: bool) {}
#[cfg(not(windows))]
pub fn restore_from_tray() {}
#[cfg(not(windows))]
pub fn read_window_placement(_: isize) -> Option<crate::features::WindowPlacement> {
    None
}
#[cfg(not(windows))]
pub fn apply_window_placement(_: isize, _: crate::features::WindowPlacement) -> bool {
    false
}
#[cfg(not(windows))]
pub fn is_foreground(_: isize) -> Option<bool> {
    None
}
#[cfg(not(windows))]
pub fn take_keyboard_focus(_: isize) {}
#[cfg(not(windows))]
pub fn set_window_icons(_: isize) {}
#[cfg(not(windows))]
pub fn notify(_: &str, _: &str) {}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn set_badge(_: isize, _: Badge) {}
/// (Elsewhere the badge has nothing to lose it.)
#[cfg(not(windows))]
pub fn has_taskbar_button(_: isize) -> bool {
    true
}
#[cfg(not(windows))]
pub fn taskbar_restarted() -> bool {
    false
}

/// macOS: the badge on RustCord's Dock icon, as Discord's app shows it: the
/// mention count, or a dot for unread messages.
#[cfg(target_os = "macos")]
pub fn set_badge(_: isize, badge: Badge) {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSString;
    // The Dock is reached from the main thread, which the UI runs on.
    let Some(mtm) = objc2::MainThreadMarker::new() else { return };
    let label = match badge {
        Badge::None => None,
        Badge::Dot => Some(NSString::from_str("•")),
        Badge::Count(n) => Some(NSString::from_str(&n.to_string())),
    };
    NSApplication::sharedApplication(mtm).dockTile().setBadgeLabel(label.as_deref());
}

/// macOS: an Edit menu (Undo, Redo, Cut, Copy, Paste, Select All) in the
/// menu bar. Web views (the login page, captchas) only get Cmd+C / Cmd+V
/// through one (#21). RustCord's own text fields read those keys
/// themselves: the items are off while nothing in the window answers them,
/// so the keys reach the window as before.
#[cfg(target_os = "macos")]
pub fn add_edit_menu() {
    use objc2::{sel, MainThreadOnly};
    use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
    use objc2_foundation::NSString;
    let Some(mtm) = objc2::MainThreadMarker::new() else { return };
    // winit's menu bar (the app menu) is there once the app has launched.
    let Some(bar) = NSApplication::sharedApplication(mtm).mainMenu() else { return };
    let edit = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Edit"));
    let items = [
        Some(("Undo", sel!(undo:), "z")),
        // An upper-case key means Shift too.
        Some(("Redo", sel!(redo:), "Z")),
        None,
        Some(("Cut", sel!(cut:), "x")),
        Some(("Copy", sel!(copy:), "c")),
        Some(("Paste", sel!(paste:), "v")),
        Some(("Select All", sel!(selectAll:), "a")),
    ];
    for item in items {
        let item = match item {
            // SAFETY: standard responder actions, sent to whatever is focused.
            Some((title, action, key)) => unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(title), Some(action), &NSString::from_str(key))
            },
            None => NSMenuItem::separatorItem(mtm),
        };
        edit.addItem(&item);
    }
    let holder = NSMenuItem::new(mtm);
    holder.setSubmenu(Some(&edit));
    bar.addItem(&holder);
}
#[cfg(not(windows))]
pub fn system_animations() -> bool {
    true
}
#[cfg(not(windows))]
pub fn system_light_theme() -> bool {
    false
}
#[cfg(not(windows))]
pub fn system_high_contrast() -> bool {
    false
}

/// What the taskbar button's badge shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    None,
    /// Unread messages, no mentions.
    Dot,
    /// This many mentions and DMs.
    Count(u32),
}

#[cfg(target_os = "linux")]
mod linux_tray {
    use super::TrayAction;
    use gtk::gdk_pixbuf::prelude::PixbufLoaderExt;
    use gtk::glib::object::ObjectType;
    use gtk::prelude::*;
    use std::cell::RefCell;
    use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};
    use std::sync::mpsc::{Receiver, Sender};

    extern "C" {
        fn gtk_status_icon_new() -> *mut c_void;
        fn gtk_status_icon_set_from_pixbuf(icon: *mut c_void, pixbuf: *mut c_void);
        fn gtk_status_icon_set_tooltip_text(icon: *mut c_void, text: *const c_char);
        fn gtk_status_icon_set_visible(icon: *mut c_void, visible: c_int);
        fn g_object_unref(obj: *mut c_void);
        fn g_signal_connect_data(
            instance: *mut c_void,
            detailed_signal: *const c_char,
            c_handler: *const c_void,
            data: *mut c_void,
            destroy_data: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
            connect_flags: c_uint,
        ) -> c_ulong;
    }

    struct ActivateCtx {
        tx: Sender<TrayAction>,
        ctx: eframe::egui::Context,
    }

    struct TrayHandle {
        icon: *mut c_void,
        _menu: gtk::Menu,
    }

    unsafe extern "C" fn on_activate(_icon: *mut c_void, data: *mut c_void) {
        let cb = &*(data as *const ActivateCtx);
        let _ = cb.tx.send(TrayAction::Open);
        cb.ctx.request_repaint();
    }

    unsafe extern "C" fn on_popup_menu(_icon: *mut c_void, button: c_uint, activate_time: c_uint, data: *mut c_void) {
        let menu = &*(data as *const gtk::Menu);
        menu.popup_easy(button, activate_time);
    }

    unsafe extern "C" fn drop_box<T>(data: *mut c_void, _closure: *mut c_void) {
        drop(Box::from_raw(data as *mut T));
    }

    thread_local! {
        static TRAY: RefCell<Option<TrayHandle>> = const { RefCell::new(None) };
    }

    pub fn start(ctx: eframe::egui::Context) -> Option<Receiver<TrayAction>> {
        if !crate::linux::is_ready() {
            return None;
        }
        let icon = unsafe { gtk_status_icon_new() };
        if icon.is_null() {
            return None;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let send = move |tx: &Sender<TrayAction>, ctx: &eframe::egui::Context, action: TrayAction| {
            let _ = tx.send(action);
            ctx.request_repaint();
        };

        let loader = gtk::gdk_pixbuf::PixbufLoader::new();
        if loader.write(include_bytes!("../assets/icon-256.png")).is_ok() && loader.close().is_ok() {
            if let Some(pb) = loader.pixbuf() {
                unsafe {
                    gtk_status_icon_set_from_pixbuf(icon, ObjectType::as_ptr(&pb) as *mut c_void);
                }
            }
        }
        unsafe {
            gtk_status_icon_set_tooltip_text(icon, b"Ferrite\0".as_ptr() as *const c_char);
            gtk_status_icon_set_visible(icon, 1);
        }

        let menu = gtk::Menu::new();
        let add_item = |label: &str, action: TrayAction| {
            let item = gtk::MenuItem::with_label(label);
            let tx = tx.clone();
            let ctx = ctx.clone();
            item.connect_activate(move |_| send(&tx, &ctx, action));
            menu.append(&item);
        };
        add_item("Open Ferrite", TrayAction::Open);
        add_item("About", TrayAction::About);
        menu.append(&gtk::SeparatorMenuItem::new());
        add_item("Restart", TrayAction::Restart);
        add_item("Reset Ferrite", TrayAction::Reset);
        menu.append(&gtk::SeparatorMenuItem::new());
        add_item("Quit", TrayAction::Quit);
        menu.show_all();

        let activate_data = Box::into_raw(Box::new(ActivateCtx { tx: tx.clone(), ctx: ctx.clone() })) as *mut c_void;
        let popup_data = Box::into_raw(Box::new(menu.clone())) as *mut c_void;
        let activate_fn: unsafe extern "C" fn(*mut c_void, *mut c_void) = on_activate;
        let popup_fn: unsafe extern "C" fn(*mut c_void, c_uint, c_uint, *mut c_void) = on_popup_menu;
        unsafe {
            g_signal_connect_data(
                icon,
                b"activate\0".as_ptr() as *const c_char,
                activate_fn as *const c_void,
                activate_data,
                Some(drop_box::<ActivateCtx>),
                0,
            );
            g_signal_connect_data(
                icon,
                b"popup-menu\0".as_ptr() as *const c_char,
                popup_fn as *const c_void,
                popup_data,
                Some(drop_box::<gtk::Menu>),
                0,
            );
        }

        TRAY.with(|slot| *slot.borrow_mut() = Some(TrayHandle { icon, _menu: menu }));
        Some(rx)
    }

    pub fn remove() {
        TRAY.with(|slot| {
            if let Some(h) = slot.borrow_mut().take() {
                unsafe {
                    gtk_status_icon_set_visible(h.icon, 0);
                    g_object_unref(h.icon);
                }
            }
        });
    }
}

#[cfg(windows)]
mod win {
    use super::TrayAction;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::mpsc::{Receiver, Sender};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromRect, RedrawWindow, MONITORINFO, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, RDW_INTERNALPAINT};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{CancelWaitableTimer, CreateWaitableTimerExW, SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS};
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_NOSOUND, NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const WM_TRAY: u32 = WM_APP + 1;
    const WM_WAKE_REPAINT: u32 = WM_APP + 11;
    const WM_ARM_REPAINT: u32 = WM_APP + 12;
    const ID_OPEN: usize = 1;
    const ID_ABOUT: usize = 2;
    const ID_RESET: usize = 3;
    const ID_RESTART: usize = 4;
    const ID_QUIT: usize = 5;

    static TX: OnceLock<Mutex<Sender<TrayAction>>> = OnceLock::new();
    static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();
    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
    static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
    static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
    static WAKE_POSTED: AtomicBool = AtomicBool::new(false);
    static REPAINT_AT: Mutex<Option<Instant>> = Mutex::new(None);
    static WAS_MAXIMIZED: AtomicBool = AtomicBool::new(false);
    static QUIT_SIGNALED: AtomicBool = AtomicBool::new(false);
    static TASKBAR_CREATED: AtomicIsize = AtomicIsize::new(0);
    /// Explorer restarted since [`taskbar_restarted`] last asked (the badge went with it).
    static TASKBAR_RESTARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    const QUIT_MESSAGE: &str = "FerriteQuit";
    static QUIT: AtomicIsize = AtomicIsize::new(0);

    #[cfg(target_pointer_width = "64")]
    unsafe fn get_wndproc(hwnd: HWND) -> isize {
        GetWindowLongPtrW(hwnd, GWLP_WNDPROC)
    }
    #[cfg(target_pointer_width = "32")]
    unsafe fn get_wndproc(hwnd: HWND) -> isize {
        GetWindowLongW(hwnd, GWLP_WNDPROC) as isize
    }
    #[cfg(target_pointer_width = "64")]
    unsafe fn set_wndproc(hwnd: HWND, proc: isize) {
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc);
    }
    #[cfg(target_pointer_width = "32")]
    unsafe fn set_wndproc(hwnd: HWND, proc: isize) {
        SetWindowLongW(hwnd, GWLP_WNDPROC, proc as i32);
    }

    unsafe extern "system" fn main_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_WAKE_REPAINT => {
                WAKE_POSTED.store(false, Ordering::Release);
                // Windows drops RDW_INTERNALPAINT on hidden/iconic windows, so post
                // WM_PAINT directly to keep eframe ticking while in the tray.
                if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                    RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INTERNALPAINT);
                } else {
                    PostMessageW(hwnd, WM_PAINT, 0, 0);
                }
                return 0;
            }
            WM_NCDESTROY => {
                MAIN_HWND.store(0, Ordering::Release);
            }
            _ => {}
        }
        let prev = ORIG_WNDPROC.load(Ordering::Acquire);
        if prev != 0 {
            let prev: WNDPROC = std::mem::transmute(prev);
            CallWindowProcW(prev, hwnd, msg, wparam, lparam)
        } else {
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }

    fn wake_repaint() {
        let h = MAIN_HWND.load(Ordering::Acquire);
        if h != 0 && !WAKE_POSTED.swap(true, Ordering::AcqRel) {
            unsafe {
                PostMessageW(h as HWND, WM_WAKE_REPAINT, 0, 0);
            }
        }
    }

    fn schedule_repaint(delay: Duration) {
        if delay.is_zero() {
            if let Ok(mut at) = REPAINT_AT.lock() {
                *at = None;
            }
            wake_repaint();
            return;
        }
        let target = Instant::now() + delay;
        let sooner = match REPAINT_AT.lock() {
            Ok(mut at) => match *at {
                Some(prev) if prev <= target => false,
                _ => {
                    *at = Some(target);
                    true
                }
            },
            Err(_) => false,
        };
        if sooner {
            let h = TRAY_HWND.load(Ordering::Acquire);
            if h != 0 {
                unsafe {
                    PostMessageW(h as HWND, WM_ARM_REPAINT, 0, 0);
                }
            }
        }
    }

    pub fn on_frame_start() {
        if let Ok(mut at) = REPAINT_AT.lock() {
            *at = None;
        }
    }

    pub fn set_main_window(hwnd: isize, ctx: &eframe::egui::Context) {
        MAIN_HWND.store(hwnd, Ordering::Release);
        if hwnd == 0 || TX.get().is_none() {
            return;
        }
        unsafe {
            let prev = get_wndproc(hwnd as HWND);
            let hook = main_wndproc as *const () as usize as isize;
            if prev != 0 && prev != hook {
                ORIG_WNDPROC.store(prev, Ordering::Release);
                set_wndproc(hwnd as HWND, hook);
            }
        }
        ctx.set_request_repaint_callback(|info| schedule_repaint(info.delay));
    }

    pub fn quit_signaled() -> bool {
        QUIT_SIGNALED.load(Ordering::Acquire)
    }

    pub fn hide_to_tray(hwnd: isize, maximized: bool) {
        WAS_MAXIMIZED.store(maximized, Ordering::Release);
        if hwnd != 0 {
            unsafe {
                ShowWindow(hwnd as HWND, SW_HIDE);
            }
            // SW_HIDE triggers Focused(false) -> RepaintNext in eframe, which
            // leaves the event loop in Poll unless a WM_PAINT runs to clear it.
            wake_repaint();
        }
    }

    pub fn restore_from_tray() {
        let h = MAIN_HWND.load(Ordering::Acquire);
        if h != 0 {
            let cmd = if WAS_MAXIMIZED.load(Ordering::Acquire) { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL };
            unsafe {
                ShowWindow(h as HWND, cmd);
                SetForegroundWindow(h as HWND);
            }
        }
    }

    /// Read the window's normal (un-maximized) rect and maximized flag.
    pub fn read_window_placement(hwnd: isize) -> Option<crate::features::WindowPlacement> {
        if hwnd == 0 {
            return None;
        }
        unsafe {
            let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
            wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(hwnd as HWND, &mut wp) == 0 {
                return None;
            }
            let r = wp.rcNormalPosition;
            if r.right - r.left < 400 || r.bottom - r.top < 300 {
                return None;
            }
            let maximized = IsZoomed(hwnd as HWND) != 0 || wp.showCmd == SW_SHOWMAXIMIZED as u32;
            Some(crate::features::WindowPlacement {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
                maximized,
            })
        }
    }

    /// Restore the window to its saved position/monitor, or centered on the primary
    /// monitor if the old monitor is no longer connected.
    pub fn apply_window_placement(hwnd: isize, saved: crate::features::WindowPlacement) -> bool {
        if hwnd == 0 {
            return false;
        }
        let w = (saved.right - saved.left).max(940);
        let h = (saved.bottom - saved.top).max(560);
        unsafe {
            let mut rc = RECT { left: saved.left, top: saved.top, right: saved.left + w, bottom: saved.top + h };
            let mon = MonitorFromRect(&rc, MONITOR_DEFAULTTONULL);
            if mon.is_null() {
                // Saved monitor is gone: center on the primary monitor's work area.
                let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if !primary.is_null() && GetMonitorInfoW(primary, &mut mi) != 0 {
                    let wa = mi.rcWork;
                    let rw = w.min((wa.right - wa.left).max(940));
                    let rh = h.min((wa.bottom - wa.top).max(560));
                    let left = wa.left + ((wa.right - wa.left) - rw) / 2;
                    let top = wa.top + ((wa.bottom - wa.top) - rh) / 2;
                    rc = RECT { left, top, right: left + rw, bottom: top + rh };
                } else {
                    return false;
                }
            }
            let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
            wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(hwnd as HWND, &mut wp) == 0 {
                return false;
            }
            wp.rcNormalPosition = rc;
            wp.showCmd = if saved.maximized { SW_SHOWMAXIMIZED as u32 } else { SW_SHOWNORMAL as u32 };
            SetWindowPlacement(hwnd as HWND, &wp) != 0
        }
    }

    fn signal_quit() {
        QUIT_SIGNALED.store(true, Ordering::Release);
        send(TrayAction::Quit);
        // Wake a hidden-in-tray window so eframe exits cleanly and saves settings.
        let h = MAIN_HWND.load(Ordering::Acquire);
        if h != 0 {
            unsafe {
                PostMessageW(h as HWND, WM_CLOSE, 0, 0);
            }
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn send(a: TrayAction) {
        if let Some(tx) = TX.get().and_then(|t| t.lock().ok()) {
            let _ = tx.send(a);
        }
        if let Some(ctx) = CTX.get() {
            ctx.request_repaint();
        }
    }

    /// Start the tray icon. Picks arrive on the returned channel.
    pub fn start(ctx: eframe::egui::Context) -> Option<Receiver<TrayAction>> {
        let (tx, rx) = std::sync::mpsc::channel();
        TX.set(Mutex::new(tx)).ok()?;
        let _ = CTX.set(ctx);
        std::thread::Builder::new().name("rustcord-tray".into()).spawn(|| unsafe { run() }).ok()?;
        Some(rx)
    }

    /// Take the icon away (before exiting, so no "ghost" icon stays behind).
    pub fn remove() {
        let h = TRAY_HWND.load(Ordering::Acquire);
        if h != 0 {
            unsafe {
                PostMessageW(h as HWND, WM_CLOSE, 0, 0);
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
    }

    /// A Windows notification from the tray icon (silent: RustCord plays its
    /// own sound). Clicking it sends [`TrayAction::Notification`].
    pub fn notify(title: &str, text: &str) {
        let h = TRAY_HWND.load(Ordering::Acquire);
        if h == 0 {
            return;
        }
        unsafe {
            let mut nid = icon_data(h as HWND);
            nid.uFlags = NIF_INFO;
            nid.dwInfoFlags = NIIF_USER | NIIF_NOSOUND;
            let put = |text: &str, out: &mut [u16]| {
                let max = out.len() - 1;
                for (i, c) in text.encode_utf16().take(max).enumerate() {
                    out[i] = c;
                }
            };
            put(title, &mut nid.szInfoTitle);
            // An empty text would remove the notification instead of showing it.
            put(if text.is_empty() { " " } else { text }, &mut nid.szInfo);
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    /// Windows' "Animation effects" (Settings → Accessibility → Visual effects).
    pub fn system_animations() -> bool {
        let mut on: i32 = 1;
        unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut i32 as *mut core::ffi::c_void, 0);
        }
        on != 0
    }

    /// A Windows contrast theme is on (Settings → Accessibility → Contrast themes).
    pub fn system_high_contrast() -> bool {
        // HIGHCONTRASTW
        #[repr(C)]
        struct HighContrast {
            size: u32,
            flags: u32,
            scheme: *mut u16,
        }
        let mut hc = HighContrast { size: std::mem::size_of::<HighContrast>() as u32, flags: 0, scheme: std::ptr::null_mut() };
        // SPI_GETHIGHCONTRAST = 0x42, HCF_HIGHCONTRASTON = 1.
        let ok = unsafe { SystemParametersInfoW(0x42, hc.size, &mut hc as *mut HighContrast as *mut core::ffi::c_void, 0) };
        ok != 0 && hc.flags & 1 != 0
    }

    /// Windows' app mode is Light (Settings → Personalisation → Colours).
    pub fn system_light_theme() -> bool {
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let name = wide("AppsUseLightTheme");
        let mut value: u32 = 0;
        let mut size = 4u32;
        let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut value as *mut u32 as *mut core::ffi::c_void, &mut size) };
        ok == 0 && value != 0
    }

    /// Where `text` is inked when Windows draws it in Segoe UI with greyscale
    /// smoothing: an `n`×`n` grid of coverage (0–255), the ink centred, made
    /// smaller until it is at most 3/4 of `n` wide (Discord's "9+"). Regular
    /// at 16 and 20 px, where Discord's strokes are one pixel; Semibold above.
    unsafe fn text_coverage(text: &str, n: usize) -> Vec<u8> {
        use windows_sys::Win32::Graphics::Gdi::*;
        let mut out = vec![0u8; n * n];
        // Drawn on a grid twice the size, so the ink can be found and centred.
        let s = n * 2;
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = s as i32;
        info.bmiHeader.biHeight = -(s as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if dc.is_null() || dib.is_null() || bits.is_null() {
            if !dib.is_null() {
                DeleteObject(dib);
            }
            if !dc.is_null() {
                DeleteDC(dc);
            }
            return out;
        }
        let old = SelectObject(dc, dib);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, 0x00ff_ffff);
        let face = wide("Segoe UI");
        let chars: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: the DIB section is s×s pixels of 4 bytes, alive until DeleteObject below.
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, s * s * 4);
        let weight = if n < 24 { FW_NORMAL } else { FW_SEMIBOLD };
        let mut em = (n as f32 * 0.66).round() as i32;
        let ink = loop {
            px.fill(0);
            let font = CreateFontW(-em, 0, 0, 0, weight as _, 0, 0, 0, DEFAULT_CHARSET as _, OUT_DEFAULT_PRECIS as _, CLIP_DEFAULT_PRECIS as _, ANTIALIASED_QUALITY as _, DEFAULT_PITCH as _, face.as_ptr());
            let prev = SelectObject(dc, font);
            TextOutW(dc, (n / 4) as i32, (n / 4) as i32, chars.as_ptr(), chars.len() as i32);
            GdiFlush();
            SelectObject(dc, prev);
            DeleteObject(font);
            // White text on black: the green channel is the coverage.
            let (mut x0, mut y0, mut x1, mut y1) = (s, s, 0, 0);
            for y in 0..s {
                for x in 0..s {
                    if px[(y * s + x) * 4 + 1] > 0 {
                        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                    }
                }
            }
            if x1 < x0 {
                break None;
            }
            if (x1 - x0 + 1) * 4 <= n * 3 || em <= 6 {
                break Some((x0, y0, (x1 - x0 + 1).min(n), (y1 - y0 + 1).min(n)));
            }
            em -= 1;
        };
        if let Some((x0, y0, w, h)) = ink {
            let (ox, oy) = ((n - w).div_ceil(2), (n - h).div_ceil(2));
            for y in 0..h {
                for x in 0..w {
                    out[(oy + y) * n + ox + x] = px[((y0 + y) * s + x0 + x) * 4 + 1];
                }
            }
        }
        SelectObject(dc, old);
        DeleteObject(dib);
        DeleteDC(dc);
        out
    }

    /// The badge as Discord's taskbar badge: a coral circle 7/8 of the icon
    /// with the count ("9+" past nine) or a dot in it, drawn at the size the
    /// taskbar shows it (16 px at 100 %), so it isn't shrunk and blurred.
    unsafe fn badge_icon(badge: super::Badge) -> HICON {
        use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
        let n = GetSystemMetrics(SM_CXSMICON).clamp(16, 64) as usize;
        let mut px = vec![0u8; n * n * 4];
        let mut put = |x: usize, y: usize, [r, g, b]: [u8; 3], a: f32| {
            let i = (y * n + x) * 4;
            let a = a.clamp(0.0, 1.0);
            let old = px[i + 3] as f32 / 255.0;
            let out = a + old * (1.0 - a);
            if out <= 0.0 {
                return;
            }
            // Premultiplied BGRA, which is what a 32-bit icon wants.
            for (k, c) in [b, g, r].into_iter().enumerate() {
                let prev = px[i + k] as f32;
                px[i + k] = (c as f32 * a + prev * (1.0 - a)).round() as u8;
            }
            px[i + 3] = (out * 255.0).round() as u8;
        };
        let c = n as f32 / 2.0 - 0.5;
        let disc = |put: &mut dyn FnMut(usize, usize, [u8; 3], f32), radius: f32, color: [u8; 3]| {
            for y in 0..n {
                for x in 0..n {
                    let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
                    put(x, y, color, radius + 0.5 - d);
                }
            }
        };
        disc(&mut put, n as f32 * 0.4375, [0xf3, 0x5a, 0x5a]);
        match badge {
            super::Badge::Count(k) => {
                let text = if k > 9 { "9+".to_string() } else { k.max(1).to_string() };
                for (i, cov) in text_coverage(&text, n).into_iter().enumerate() {
                    if cov > 0 {
                        put(i % n, i / n, [255, 255, 255], cov as f32 / 255.0);
                    }
                }
            }
            _ => disc(&mut put, n as f32 * 0.1875, [255, 255, 255]),
        }
        let color = CreateBitmap(n as i32, n as i32, 1, 32, px.as_ptr() as *const core::ffi::c_void);
        // A 1-bit bitmap's rows are padded to 16 bits.
        let mask_bits = vec![0u8; n.div_ceil(16) * 2 * n];
        let mask = CreateBitmap(n as i32, n as i32, 1, 1, mask_bits.as_ptr() as *const core::ffi::c_void);
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info);
        DeleteObject(color as _);
        DeleteObject(mask as _);
        icon
    }

    /// Does the window have a taskbar button now (shown, maybe minimized)?
    /// Not before it's first shown, nor while it's in the tray: a badge set
    /// then is dropped. In the tray the window is still "visible" (minimized
    /// off the screen, see [`to_tray`]) but a tool window, which has no button.
    pub fn has_taskbar_button(hwnd: isize) -> bool {
        // SAFETY: plain queries on RustCord's own window.
        hwnd != 0 && unsafe { IsWindowVisible(hwnd as HWND) != 0 && GetWindowLongW(hwnd as HWND, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as i32 == 0 }
    }

    /// Whether Explorer restarted since this was last asked.
    pub fn taskbar_restarted() -> bool {
        TASKBAR_RESTARTED.swap(false, Ordering::AcqRel)
    }

    /// Put the badge on RustCord's taskbar button (call from the UI thread).
    pub fn set_badge(hwnd: isize, badge: super::Badge) {
        use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
        use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
        thread_local! {
            static TASKBAR: Option<ITaskbarList3> = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok() };
        }
        TASKBAR.with(|tb| {
            let Some(tb) = tb else { return };
            unsafe {
                let h = windows::Win32::Foundation::HWND(hwnd as *mut core::ffi::c_void);
                if badge == super::Badge::None {
                    let _ = tb.SetOverlayIcon(h, windows::Win32::UI::WindowsAndMessaging::HICON::default(), windows::core::PCWSTR::null());
                    return;
                }
                let icon = badge_icon(badge);
                if icon.is_null() {
                    return;
                }
                let text = wide(crate::i18n::tr("Unread messages"));
                let _ = tb.SetOverlayIcon(h, windows::Win32::UI::WindowsAndMessaging::HICON(icon as *mut core::ffi::c_void), windows::core::PCWSTR(text.as_ptr()));
                DestroyIcon(icon);
            }
        });
    }

    /// Is `hwnd` (or a window it owns, like a menu) the one the user is
    /// using? Windows' own answer; None when there is no foreground window
    /// (switching, the lock screen), when nothing can be said.
    pub fn is_foreground(hwnd: isize) -> Option<bool> {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                return None;
            }
            Some(fg as isize == hwnd || GetAncestor(fg, GA_ROOTOWNER) as isize == hwnd)
        }
    }

    /// Give `hwnd` the keyboard back if a child window (an embedded player's
    /// WebView2) has it. Only while RustCord is the foreground window.
    pub fn take_keyboard_focus(hwnd: isize) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
        unsafe {
            let f = GetFocus();
            if f as isize != hwnd {
                SetFocus(hwnd as HWND);
            }
        }
    }

    /// Windows 11 rounds a frameless window's corners only when asked.
    pub fn round_corners(hwnd: isize) {
        use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
        let pref = DWMWCP_ROUND;
        unsafe {
            DwmSetWindowAttribute(hwnd as HWND, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &pref as *const _ as *const core::ffi::c_void, std::mem::size_of_val(&pref) as u32);
        }
    }

    /// The window's taskbar / Alt+Tab (big) and title (small) icons, taken
    /// from the exe's own icon at exactly the sizes Windows asks for: the
    /// one eframe sets is a single 256 px image Windows scales down roughly.
    pub fn set_window_icons(hwnd: isize) {
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            for (kind, cx, cy) in [(ICON_BIG, SM_CXICON, SM_CYICON), (ICON_SMALL, SM_CXSMICON, SM_CYSMICON)] {
                let icon = LoadImageW(hinst, 1 as *const u16, IMAGE_ICON, GetSystemMetrics(cx), GetSystemMetrics(cy), LR_DEFAULTCOLOR);
                if !icon.is_null() {
                    SendMessageW(hwnd as HWND, WM_SETICON, kind as WPARAM, icon as LPARAM);
                }
            }
        }
    }

    unsafe fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid
    }

    unsafe fn add_icon(hwnd: HWND) {
        let hinst = GetModuleHandleW(std::ptr::null());
        // The exe's icon (rustcord.rc: resource 1), at the small-icon size.
        let icon = LoadImageW(hinst, 1 as *const u16, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR);
        let mut nid = icon_data(hwnd);
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = icon as HICON;
        let tip = wide("Ferrite");
        for (i, c) in tip.iter().take(nid.szTip.len() - 1).enumerate() {
            nid.szTip[i] = *c;
        }
        Shell_NotifyIconW(NIM_ADD, &nid);
    }

    unsafe fn show_menu(hwnd: HWND) {
        let menu = CreatePopupMenu();
        let items: [(usize, &str); 5] = [(ID_OPEN, "Open"), (ID_ABOUT, "About"), (ID_RESET, "Reset Ferrite"), (ID_RESTART, "Restart"), (ID_QUIT, "Quit")];
        for (id, label) in items {
            if id == ID_RESTART {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            }
            let w = wide(crate::i18n::tr(label));
            AppendMenuW(menu, MF_STRING, id, w.as_ptr());
        }
        SetMenuDefaultItem(menu, ID_OPEN as u32, 0);
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        // Without this the menu doesn't close when you click elsewhere.
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, std::ptr::null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_TRAY => {
                match (lparam & 0xffff) as u32 {
                    WM_LBUTTONUP => {
                        restore_from_tray();
                        send(TrayAction::Open);
                    }
                    WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                    // NIN_BALLOONUSERCLICK: our notification was clicked.
                    0x0405 => {
                        restore_from_tray();
                        send(TrayAction::Notification);
                    }
                    _ => {}
                }
                0
            }
            WM_COMMAND => {
                match wparam & 0xffff {
                    ID_OPEN => {
                        restore_from_tray();
                        send(TrayAction::Open);
                    }
                    ID_ABOUT => {
                        restore_from_tray();
                        send(TrayAction::About);
                    }
                    ID_RESET => {
                        let text = wide(&crate::i18n::tr("Reset RustCord?\n\nThis logs you out, clears RustCord's cache and resets all of its settings. RustCord restarts afterwards.").replace("RustCord", "Ferrite"));
                        let title = wide(&crate::i18n::tr("Reset RustCord").replace("RustCord", "Ferrite"));
                        if MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND) == IDYES {
                            QUIT_SIGNALED.store(true, Ordering::Release);
                            send(TrayAction::Reset);
                        }
                    }
                    ID_RESTART => {
                        QUIT_SIGNALED.store(true, Ordering::Release);
                        send(TrayAction::Restart);
                    }
                    ID_QUIT => signal_quit(),
                    _ => {}
                }
                0
            }
            WM_CLOSE => {
                let nid = icon_data(hwnd);
                Shell_NotifyIconW(NIM_DELETE, &nid);
                DestroyWindow(hwnd);
                0
            }
            // Polite shutdown signal from a newer Ferrite instance or installer.
            m if m == WM_APP + 10 => {
                signal_quit();
                0
            }
            WM_ARM_REPAINT => 0,
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            m if m != 0 && m as isize == QUIT.load(Ordering::Relaxed) => {
                signal_quit();
                1
            }
            // Explorer restarted: the icon has to be added again, and the badge set again.
            m if m != 0 && m as isize == TASKBAR_CREATED.load(Ordering::Relaxed) => {
                add_icon(hwnd);
                TASKBAR_RESTARTED.store(true, Ordering::Release);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn arm_repaint_timer(timer: HANDLE, last_armed: &mut Option<Instant>) -> Option<u32> {
        let mut wake = false;
        let target = {
            let Ok(mut at) = REPAINT_AT.lock() else { return None };
            match *at {
                Some(t) if Instant::now() >= t => {
                    *at = None;
                    wake = true;
                    None
                }
                other => other,
            }
        };
        if wake {
            if !timer.is_null() && last_armed.is_some() {
                CancelWaitableTimer(timer);
            }
            *last_armed = None;
            wake_repaint();
            return None;
        }
        let Some(target) = target else {
            if !timer.is_null() && last_armed.is_some() {
                CancelWaitableTimer(timer);
            }
            *last_armed = None;
            return None;
        };
        if !timer.is_null() {
            if *last_armed != Some(target) {
                let rem = target.saturating_duration_since(Instant::now());
                let ticks = (rem.as_nanos() / 100).clamp(1, i64::MAX as u128) as i64;
                let due = -ticks;
                SetWaitableTimer(timer, &due, 0, None, std::ptr::null(), 0);
                *last_armed = Some(target);
            }
            Some(INFINITE)
        } else {
            let ms = target.saturating_duration_since(Instant::now()).as_millis();
            Some(ms.clamp(1, u32::MAX as u128 - 1) as u32)
        }
    }

    unsafe fn run() {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("FerriteTrayWindow");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let title = wide("Ferrite tray");
        let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null());
        if hwnd.is_null() {
            log::warn!("tray: couldn't create the tray window");
            return;
        }
        TRAY_HWND.store(hwnd as isize, Ordering::Release);
        let tc = wide("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(tc.as_ptr()) as isize, Ordering::Relaxed);
        let qm = wide(QUIT_MESSAGE);
        QUIT.store(RegisterWindowMessageW(qm.as_ptr()) as isize, Ordering::Relaxed);
        add_icon(hwnd);
        let mut timer = CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
        if timer.is_null() {
            timer = CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 0, TIMER_ALL_ACCESS);
        }
        let mut last_armed: Option<Instant> = None;
        let mut msg: MSG = std::mem::zeroed();
        let mut quit = false;
        while !quit {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    quit = true;
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if quit {
                break;
            }
            let wait = arm_repaint_timer(timer, &mut last_armed);
            let using_timer = !timer.is_null() && wait.is_some();
            let res = if using_timer {
                MsgWaitForMultipleObjectsEx(1, &timer, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
            } else {
                MsgWaitForMultipleObjectsEx(0, std::ptr::null(), wait.unwrap_or(INFINITE), QS_ALLINPUT, MWMO_INPUTAVAILABLE)
            };
            if using_timer && res == WAIT_OBJECT_0 {
                last_armed = None;
                arm_repaint_timer(timer, &mut last_armed);
            }
        }
        if !timer.is_null() {
            CloseHandle(timer);
        }
        TRAY_HWND.store(0, Ordering::Release);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::sync::atomic::AtomicUsize;

        static PAINTS: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "system" fn test_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            if msg == WM_PAINT {
                PAINTS.fetch_add(1, Ordering::SeqCst);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        #[test]
        fn hidden_window_gets_wm_paint_through_wake_hook() {
            unsafe {
                let hinst = GetModuleHandleW(std::ptr::null());
                let class = wide("FerriteHiddenPaintTest");
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(test_wndproc),
                    hInstance: hinst,
                    lpszClassName: class.as_ptr(),
                    ..std::mem::zeroed()
                };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    WS_OVERLAPPED,
                    0,
                    0,
                    100,
                    100,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null(),
                );
                assert!(!hwnd.is_null());
                ShowWindow(hwnd, SW_HIDE);
                assert_eq!(IsWindowVisible(hwnd), 0);

                // Drain any initial creation messages.
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                PAINTS.store(0, Ordering::SeqCst);

                // Plain RedrawWindow does not deliver WM_PAINT to a hidden window.
                RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INTERNALPAINT);
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                assert_eq!(PAINTS.load(Ordering::SeqCst), 0);

                // Install our subclass and wake: WM_PAINT should arrive even while hidden.
                let prev = get_wndproc(hwnd);
                ORIG_WNDPROC.store(prev, Ordering::Release);
                set_wndproc(hwnd, main_wndproc as *const () as usize as isize);
                MAIN_HWND.store(hwnd as isize, Ordering::Release);
                WAKE_POSTED.store(false, Ordering::Release);

                wake_repaint();
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                assert_eq!(PAINTS.load(Ordering::SeqCst), 1);

                // Delayed scheduling coalesces to the earliest deadline and fires via waitable timer.
                PAINTS.store(0, Ordering::SeqCst);
                let timer = CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
                let mut last_armed = None;
                schedule_repaint(Duration::from_secs(5));
                schedule_repaint(Duration::from_millis(25));
                let wait = arm_repaint_timer(timer, &mut last_armed);
                assert!(wait.is_some());
                std::thread::sleep(Duration::from_millis(45));
                let _ = arm_repaint_timer(timer, &mut last_armed);
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                assert_eq!(PAINTS.load(Ordering::SeqCst), 1);

                if !timer.is_null() {
                    CloseHandle(timer);
                }
                DestroyWindow(hwnd);
                ORIG_WNDPROC.store(0, Ordering::Release);
            }
        }

        #[test]
        fn badge_numbers_are_inked_inside_the_circle() {
            for n in [16usize, 24, 32] {
                for text in ["1", "3", "8", "9+"] {
                    // SAFETY: GDI calls on objects the function makes and frees itself.
                    let cov = unsafe { super::text_coverage(text, n) };
                    assert!(cov.iter().any(|&v| v > 160), "{text} at {n} px has no ink");
                    let c = n as f32 / 2.0 - 0.5;
                    for (i, &v) in cov.iter().enumerate() {
                        let d = (((i % n) as f32 - c).powi(2) + ((i / n) as f32 - c).powi(2)).sqrt();
                        assert!(v == 0 || d < n as f32 * 0.4375, "{text} at {n} px inks outside the circle");
                    }
                }
            }
        }
    }
}
