//! Mouse-only raw input for the panel HWND. No global hook, keyboard capture
//! or timer is needed while the pointer is stationary. This app does not use
//! Tao's device events, so the panel can own the process's raw mouse target.

use std::mem::size_of;
use std::ptr::null_mut;

use tauri::WebviewWindow;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    UI::{
        Input::{
            GetRawInputData, RegisterRawInputDevices, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK,
            RIDEV_REMOVE, RID_INPUT, RIM_TYPEMOUSE,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetCursorPos, RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_DOWN, WM_DISPLAYCHANGE, WM_INPUT,
            WM_NCDESTROY, WM_SETTINGCHANGE,
        },
    },
};

use super::Input;

pub struct MouseListener(usize);

struct Handler(Box<dyn Fn(Input) + Send>);

impl MouseListener {
    /// Called once on the window thread in Tauri setup. The subclass remains
    /// installed for display changes even when mouse tracking is turned off.
    pub fn install(window: &WebviewWindow, notify: impl Fn(Input) + Send + 'static) -> Option<Self> {
        let hwnd = window.hwnd().ok()?.0;
        let handler = Box::into_raw(Box::new(Handler(Box::new(notify))));
        // SAFETY: exactly one window owns the handler until WM_NCDESTROY.
        // SetWindowSubclass never invokes the callback from a different thread.
        unsafe {
            if SetWindowSubclass(hwnd, Some(subclass), 1, handler as usize) == 0 {
                drop(Box::from_raw(handler));
                return None;
            }
        }
        Some(Self(hwnd as usize))
    }

    pub fn enable(&self, enabled: bool) -> bool {
        let mouse = RAWINPUTDEVICE {
            usUsagePage: 1, // Generic desktop controls
            usUsage: 2,     // Mouse
            dwFlags: if enabled { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if enabled { self.0 as HWND } else { null_mut() },
        };
        // SAFETY: the single descriptor is valid for this synchronous call.
        unsafe { RegisterRawInputDevices(&mouse, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 }
    }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let handler = data as *mut Handler;
    match message {
        WM_INPUT => {
            if let Some(event) = mouse_event(lparam) {
                ((*handler).0)(event);
            }
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => ((*handler).0)(Input::DisplayChanged),
        WM_NCDESTROY => {
            RemoveWindowSubclass(hwnd, Some(subclass), id);
            drop(Box::from_raw(handler));
        }
        _ => {}
    }
    // Let DefWindowProc clean up the raw input and process normal mouse messages.
    DefSubclassProc(hwnd, message, wparam, lparam)
}

unsafe fn mouse_event(handle: LPARAM) -> Option<Input> {
    let mut raw: RAWINPUT = std::mem::zeroed();
    let mut bytes = size_of::<RAWINPUT>() as u32;
    let read = GetRawInputData(
        handle as _,
        RID_INPUT,
        std::ptr::addr_of_mut!(raw).cast(),
        &mut bytes,
        size_of::<RAWINPUTHEADER>() as u32,
    );
    if read == u32::MAX || read == 0 || raw.header.dwType != RIM_TYPEMOUSE {
        return None;
    }
    let buttons = u32::from(raw.data.mouse.Anonymous.Anonymous.usButtonFlags);
    let pressed = buttons & (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN) != 0;
    let mut point = POINT { x: 0, y: 0 };
    (GetCursorPos(&mut point) != 0).then_some(Input::Pointer {
        x: point.x as f64,
        y: point.y as f64,
        pressed,
    })
}
