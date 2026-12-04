use super::RnAppWindow;
use adw::prelude::*;
use gtk4::{gdk, glib::translate::ToGlibPtr};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
        WindowsAndMessaging::{
            GWL_EXSTYLE, GWL_STYLE, GetWindowLongW, GetWindowPlacement, SW_MAXIMIZE, ShowWindow,
            WINDOWPLACEMENT,
        },
    },
};

#[link(name = "gtk-4")]
unsafe extern "C" {
    fn gdk_win32_surface_get_handle(surface: *mut gdk::ffi::GdkSurface) -> HWND;
}

// Both callers run on GTK's UI thread and keep the surface alive for the
// synchronous operation. Never cache an HWND across unrealize/realize.
fn with_surface<T>(window: &RnAppWindow, f: impl FnOnce(HWND, &gdk::Surface) -> T) -> Option<T> {
    let surface = window.surface()?;
    // SAFETY: this target ships the GDK Win32 backend and owns a live surface.
    let hwnd = unsafe { gdk_win32_surface_get_handle(surface.to_glib_none().0) };
    (!hwnd.is_null()).then(|| f(hwnd, &surface))
}

pub(super) fn maximize_at_startup(window: &RnAppWindow) {
    // Native caption actions update GTK through GDK's WM_WINDOWPOSCHANGED.
    // Use the same path here: a maximized GdkToplevelLayout in GTK 4.24
    // otherwise continues to constrain the next native restore to the work area.
    with_surface(window, |hwnd, _| unsafe { ShowWindow(hwnd, SW_MAXIMIZE) });
}

pub(super) fn normal_size(window: &RnAppWindow) -> Option<(i32, i32)> {
    if window.is_fullscreen() {
        return None;
    }
    with_surface(window, |hwnd, surface| {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let mut frame = RECT::default();
        // SAFETY: the HWND is live and both output structures have valid storage.
        unsafe {
            if GetWindowPlacement(hwnd, &mut placement) == 0
                || AdjustWindowRectExForDpi(
                    &mut frame,
                    GetWindowLongW(hwnd, GWL_STYLE) as u32,
                    0,
                    GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
                    GetDpiForWindow(hwnd),
                ) == 0
            {
                return None;
            }
        }
        let rect = placement.rcNormalPosition;
        let scale = surface.scale_factor();
        let width = (rect.right - rect.left - (frame.right - frame.left)) / scale;
        let height = (rect.bottom - rect.top - (frame.bottom - frame.top)) / scale;
        (width > 0 && height > 0).then_some((width, height))
    })?
}
