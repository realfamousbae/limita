//! The few window behaviours Tauri does not cover, per platform.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::WebviewWindow;

#[cfg(windows)]
mod input;
#[cfg(windows)]
pub use input::MouseListener;

/// Input the panel needs even when its native window is hidden.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Input {
    DisplayChanged,
    Pointer { x: f64, y: f64, pressed: bool },
}

#[cfg(not(windows))]
pub struct MouseListener;

#[cfg(not(windows))]
impl MouseListener {
    pub fn install(_: &WebviewWindow, _: impl Fn(Input) + Send + 'static) -> Option<Self> {
        None
    }

    pub fn enable(&self, _: bool) -> bool {
        false
    }
}

/// Explicit invocations can use the keyboard. Hover and a floating dashboard
/// restored at login must leave the foreground app alone.
#[cfg(windows)]
pub fn show(window: &WebviewWindow, takes_focus: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNOACTIVATE,
    };
    let _ = window.set_focusable(takes_focus);
    if takes_focus {
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    match window.hwnd() {
        Ok(hwnd) => {
            let handle = hwnd.0 as usize;
            // Sequence this with Tauri's queued SetFocusable and geometry changes.
            let _ = window.run_on_main_thread(move || unsafe {
                let hwnd = handle as _;
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            });
        }
        Err(_) => {
            let _ = window.show();
        }
    }
}

/// A show via SW_SHOWNOACTIVATE does not update Tao's internal visibility
/// flag. Its hide may be a no-op in that case, leaving a transparent input
/// blocker. Synchronize both the toolkit state and the actual HWND.
pub fn hide(window: &WebviewWindow) {
    let _ = window.hide();
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindowVisible, ShowWindow, SW_HIDE};
        let handle = hwnd.0 as usize;
        let _ = window.run_on_main_thread(move || unsafe {
            if IsWindowVisible(handle as _) != 0 {
                ShowWindow(handle as _, SW_HIDE);
            }
        });
    }
}

/// A window to reactivate when Esc or a shortcut dismisses the dashboard.
/// Validate the window owner once more, since the originating app can exit.
#[cfg(windows)]
pub struct PreviousFocus {
    window: usize,
    thread: u32,
}

#[cfg(windows)]
impl PreviousFocus {
    pub fn capture(panel: &WebviewWindow) -> Option<Self> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        let panel = panel.hwnd().ok()?.0;
        // SAFETY: HWNDs are opaque to us. No application memory is accessed.
        unsafe {
            let window = GetForegroundWindow();
            if window.is_null() || window == panel {
                return None;
            }
            let thread = GetWindowThreadProcessId(window, std::ptr::null_mut());
            (thread != 0).then_some(Self {
                window: window as usize,
                thread,
            })
        }
    }

    pub fn restore(self, panel: &WebviewWindow) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow,
        };
        let Ok(hwnd) = panel.hwnd() else { return };
        let panel_hwnd = hwnd.0 as usize;
        // Check at the time of the operation, before hide, not at the beginning
        // of the close animation. Clicking elsewhere must never steal focus back.
        let _ = panel.run_on_main_thread(move || unsafe {
            let target = self.window as _;
            if GetForegroundWindow() as usize == panel_hwnd
                && GetWindowThreadProcessId(target, std::ptr::null_mut()) == self.thread
                && IsWindowVisible(target) != 0
                && IsIconic(target) == 0
            {
                SetForegroundWindow(target);
            }
        });
    }
}

#[cfg(not(windows))]
pub struct PreviousFocus;

#[cfg(not(windows))]
impl PreviousFocus {
    pub fn capture(_: &WebviewWindow) -> Option<Self> {
        None
    }
    pub fn restore(self, _: &WebviewWindow) {}
}

/// TrySuspend is asynchronous. Its completion may arrive after a new show
/// request, so share the desired state with the callback, separate from the
/// panel lock. All COM calls stay on the WebView2 apartment.
#[derive(Default)]
pub struct WebviewPower(Arc<AtomicBool>);

impl WebviewPower {
    pub fn suspend(&self, window: &WebviewWindow, suspend: bool) {
        if self.0.swap(suspend, Ordering::AcqRel) == suspend {
            return;
        }
        #[cfg(not(windows))]
        let _ = window;
        #[cfg(windows)]
        {
            use webview2_com::{Microsoft::Web::WebView2::Win32::ICoreWebView2_3, TrySuspendCompletedHandler};
            use windows_core::Interface;

            let desired = self.0.clone();
            // SAFETY: with_webview and the completion both run on the controller's STA.
            let _ = window.with_webview(move |webview| unsafe {
                if desired.load(Ordering::Acquire) != suspend {
                    return;
                }
                let controller = webview.controller();
                if !suspend {
                    // SetIsVisible(true) also resumes a suspended WebView2.
                    let _ = controller.SetIsVisible(true);
                }
                let Ok(core) = controller.CoreWebView2().and_then(|v| v.cast::<ICoreWebView2_3>()) else {
                    return;
                };
                if suspend {
                    // The native HWND being hidden alone is insufficient for TrySuspend.
                    if controller.SetIsVisible(false).is_err() {
                        return;
                    }
                    let resume = core.clone();
                    let handler = TrySuspendCompletedHandler::create(Box::new(move |result, stopped| {
                        if result.is_ok() && stopped && !desired.load(Ordering::Acquire) {
                            let _ = resume.Resume();
                        }
                        Ok(())
                    }));
                    let _ = core.TrySuspend(&handler);
                } else {
                    let _ = core.Resume();
                }
            });
        }
    }
}

#[cfg(not(windows))]
pub fn show(window: &WebviewWindow, takes_focus: bool) {
    let _ = window.show();
    if takes_focus {
        let _ = window.set_focus();
    }
}

/// A full-screen app (a game, a video, a presentation) owns the screen: no pill there.
/// That is exclusive full screen, which Windows reports itself, and a window without a
/// title bar covering the whole monitor, which is how borderless games run. A maximized
/// window keeps its title bar, so it never counts, even over an auto-hidden taskbar.
#[cfg(windows)]
pub fn foreground_is_fullscreen(screen: crate::placement::Area) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowLongW, GetWindowRect, IsZoomed,
        GWL_STYLE, WS_CAPTION,
    };
    unsafe {
        let mut state = 0;
        if SHQueryUserNotificationState(&mut state) == 0
            && matches!(state, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)
        {
            return true;
        }
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || hwnd == GetDesktopWindow() || hwnd == GetShellWindow() {
            return false;
        }
        let mut class = [0u16; 64];
        let length = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
        // The desktop behind the icons.
        if class == "WorkerW" || class == "Progman" {
            return false;
        }
        if IsZoomed(hwnd) != 0 || GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION {
            return false;
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return false;
        }
        rect.left as f64 <= screen.x
            && rect.top as f64 <= screen.y
            && rect.right as f64 >= screen.right()
            && rect.bottom as f64 >= screen.bottom()
    }
}

#[cfg(not(windows))]
pub fn foreground_is_fullscreen(_: crate::placement::Area) -> bool {
    false
}

/// Whether a mouse button is down, or was pressed since the last poll.
#[cfg(windows)]
pub fn mouse_button_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    let pressed = |key: u16| unsafe { GetAsyncKeyState(key as i32) as u16 & 0x8001 != 0 };
    pressed(VK_LBUTTON) || pressed(VK_RBUTTON)
}

/// macOS (development only) closes the dashboard on blur.
#[cfg(not(windows))]
pub fn mouse_button_down() -> bool {
    false
}

/// Opens an `https://` link in the default browser. Only links Rust chose are opened
/// (see `open_reset` and `open_link`), never one the webview names.
#[cfg(windows)]
pub fn open_url(url: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    if !url.starts_with("https://") {
        return;
    }
    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, target) = (wide("open"), wide(url));
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// macOS, for development.
#[cfg(not(windows))]
pub fn open_url(url: &str) {
    if url.starts_with("https://") {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
}
