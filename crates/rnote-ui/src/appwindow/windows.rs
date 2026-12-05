use super::RnAppWindow;
use adw::prelude::*;
use gtk4::{gdk, glib, glib::translate::ToGlibPtr};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR, DwmSetWindowAttribute,
    },
    UI::{
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
        WindowsAndMessaging::{
            GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetWindowLongW, GetWindowPlacement,
            GetWindowRect, SW_MAXIMIZE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
            ShowWindow, WINDOWPLACEMENT,
        },
    },
};

#[link(name = "gtk-4")]
unsafe extern "C" {
    fn gdk_win32_surface_get_handle(surface: *mut gdk::ffi::GdkSurface) -> HWND;
}

// The callers run on GTK's UI thread and keep the surface alive for the
// synchronous operation. Never cache an HWND across unrealize/realize.
fn with_surface<T>(window: &RnAppWindow, f: impl FnOnce(HWND, &gdk::Surface) -> T) -> Option<T> {
    let surface = window.surface()?;
    // SAFETY: this target ships the GDK Win32 backend and owns a live surface.
    let hwnd = unsafe { gdk_win32_surface_get_handle(surface.to_glib_none().0) };
    (!hwnd.is_null()).then(|| f(hwnd, &surface))
}

pub(super) fn watch_caption_colors(window: &RnAppWindow) {
    window.connect_is_active_notify(sync_caption_colors);
    let style_manager = adw::StyleManager::for_display(&WidgetExt::display(window));
    for detail in ["notify::dark", "notify::high-contrast"] {
        style_manager.connect_closure(
            detail,
            false,
            glib::closure_local!(
                #[watch]
                window,
                move |_: adw::StyleManager, _: glib::ParamSpec| sync_caption_colors(&window)
            ),
        );
    }
}

pub(super) fn sync_caption_colors(window: &RnAppWindow) {
    with_surface(window, |hwnd, _| {
        let (background, text) =
            caption_colors(window).unwrap_or((DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT));

        // SAFETY: HWND belongs to the live surface and each COLORREF remains
        // valid for the call. Systems without these attributes retain their defaults.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR as u32,
                (&background as *const u32).cast(),
                size_of::<u32>() as u32,
            );
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_TEXT_COLOR as u32,
                (&text as *const u32).cast(),
                size_of::<u32>() as u32,
            );
        }
    });
}

#[allow(deprecated)] // GTK's widget color API does not expose the background color.
fn caption_colors(window: &RnAppWindow) -> Option<(u32, u32)> {
    if adw::StyleManager::for_display(&WidgetExt::display(window)).is_high_contrast() {
        return None;
    }

    // Adwaita exposes these named colors for the raised toolbar on either
    // side of the focus transition. DWM COLORREF values must be opaque.
    let context = window.main_header().headerbar().style_context();
    let background = context.lookup_color(if window.is_active() {
        "headerbar_bg_color"
    } else {
        "headerbar_backdrop_color"
    })?;
    let foreground = context.lookup_color("headerbar_fg_color")?;
    Some((
        colorref(&background, &background),
        colorref(&foreground, &background),
    ))
}

fn colorref(color: &gdk::RGBA, background: &gdk::RGBA) -> u32 {
    let channel = |foreground: f32, background: f32| {
        ((foreground * color.alpha() + background * (1.0 - color.alpha())) * 255.0).round() as u32
    };
    channel(color.red(), background.red())
        | (channel(color.green(), background.green()) << 8)
        | (channel(color.blue(), background.blue()) << 16)
}

pub(super) fn restore_at_startup(window: &RnAppWindow, width: i32, height: i32, maximized: bool) {
    with_surface(window, |hwnd, surface| {
        let scale = surface.scale_factor();
        let mut client = RECT::default();
        let mut outer = RECT::default();
        // SAFETY: the mapped window owns this HWND and both output buffers live through the calls.
        unsafe {
            if width > 0
                && height > 0
                && !window.is_maximized()
                && !window.is_fullscreen()
                && GetClientRect(hwnd, &mut client) != 0
                && GetWindowRect(hwnd, &mut outer) != 0
            {
                let dx = width.saturating_mul(scale) - client.right;
                let dy = height.saturating_mul(scale) - client.bottom;
                if dx != 0 || dy != 0 {
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        0,
                        0,
                        (outer.right - outer.left).saturating_add(dx),
                        (outer.bottom - outer.top).saturating_add(dy),
                        SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
            }
            // Follow the native caption path so a maximized GdkToplevelLayout
            // does not constrain the next restore to the work area (GTK 4.24).
            if maximized {
                ShowWindow(hwnd, SW_MAXIMIZE);
            }
        }
    });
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
