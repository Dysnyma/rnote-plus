use super::RnAppWindow;
use adw::prelude::*;
use gtk4::{CssProvider, gdk, glib, glib::translate::ToGlibPtr};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR, DwmSetWindowAttribute,
    },
    UI::{
        HiDpi::{
            AdjustWindowRectExForDpi, DPI_AWARENESS_PER_MONITOR_AWARE,
            GetAwarenessFromDpiAwarenessContext, GetDpiForWindow, GetWindowDpiAwarenessContext,
        },
        WindowsAndMessaging::{
            GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetWindowLongW, GetWindowPlacement,
            GetWindowRect, SW_MAXIMIZE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
            ShowWindow, USER_DEFAULT_SCREEN_DPI, WINDOWPLACEMENT, WM_DPICHANGED, WM_NCDESTROY,
        },
    },
};

#[link(name = "gtk-4")]
unsafe extern "C" {
    fn gdk_win32_surface_get_handle(surface: *mut gdk::ffi::GdkSurface) -> HWND;
}

type SubclassProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT;

#[link(name = "comctl32")]
unsafe extern "system" {
    fn SetWindowSubclass(hwnd: HWND, proc: SubclassProc, id: usize, data: usize) -> i32;
    fn RemoveWindowSubclass(hwnd: HWND, proc: SubclassProc, id: usize) -> i32;
    fn DefSubclassProc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
}

// The callers run on GTK's UI thread and keep the surface alive for the
// synchronous operation. Never cache an HWND across unrealize/realize.
fn with_surface<T>(window: &RnAppWindow, f: impl FnOnce(HWND, &gdk::Surface) -> T) -> Option<T> {
    let surface = window.surface()?;
    // SAFETY: this target ships the GDK Win32 backend and owns a live surface.
    let hwnd = unsafe { gdk_win32_surface_get_handle(surface.to_glib_none().0) };
    (!hwnd.is_null()).then(|| f(hwnd, &surface))
}

#[allow(deprecated)] // Attaching to this style context keeps other windows independent.
pub(super) fn attach_interface_font(window: &RnAppWindow, provider: &CssProvider) {
    window
        .style_context()
        .add_provider(provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
}

type FontDpiState = (glib::WeakRef<RnAppWindow>, glib::WeakRef<CssProvider>);

pub(super) fn watch_interface_dpi(window: &RnAppWindow, provider: &CssProvider) {
    with_surface(window, |hwnd, _| {
        let state = Box::into_raw(Box::new((window.downgrade(), provider.downgrade())));
        // SAFETY: GTK owns this HWND on the current thread. This runs once per
        // surface, and WM_NCDESTROY releases the callback data.
        unsafe {
            if SetWindowSubclass(hwnd, handle_interface_dpi, 0, state as usize) == 0 {
                drop(Box::from_raw(state));
                tracing::warn!("Could not watch the Windows interface font DPI");
            }
        }
    });
    sync_interface_font(window, provider);
}

unsafe extern "system" fn handle_interface_dpi(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let state = data as *mut FontDpiState;
    // SAFETY: comctl32 supplies the state for this subclass on the owning
    // thread. The idle callback uses its own weak references.
    unsafe {
        match msg {
            WM_DPICHANGED => {
                let (window, provider) = (*state).clone();
                glib::idle_add_local_once(move || {
                    if let (Some(window), Some(provider)) = (window.upgrade(), provider.upgrade()) {
                        sync_interface_font(&window, &provider);
                    }
                });
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, handle_interface_dpi, id);
                let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                drop(Box::from_raw(state));
                return result;
            }
            _ => (),
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

pub(super) fn sync_interface_font(window: &RnAppWindow, provider: &CssProvider) {
    with_surface(window, |hwnd, surface| {
        // SAFETY: HWND belongs to the current, live GDK surface.
        let (awareness, dpi) = unsafe {
            (
                GetAwarenessFromDpiAwarenessContext(GetWindowDpiAwarenessContext(hwnd)),
                GetDpiForWindow(hwnd),
            )
        };
        if awareness != DPI_AWARENESS_PER_MONITOR_AWARE || dpi == 0 {
            provider.load_from_string("");
            return;
        }
        // The Win32 backend currently uses an integer scale for the surface.
        // Apply just the remaining DPI ratio to the inherited GTK font.
        let scaled_base_dpi =
            f64::from(USER_DEFAULT_SCREEN_DPI) * f64::from(surface.scale_factor().max(1));
        let percent = 100.0 * f64::from(dpi) / scaled_base_dpi;
        provider.load_from_string(&format!(
            "window.native-frame {{ font-size: {percent:.4}%; }}"
        ));
    });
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
