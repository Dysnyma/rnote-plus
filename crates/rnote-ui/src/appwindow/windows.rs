use super::RnAppWindow;
use adw::prelude::*;
use gtk4::{CssProvider, gdk, gio, glib, glib::translate::ToGlibPtr};
use std::cell::RefCell;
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
        Input::KeyboardAndMouse::SetFocus,
        WindowsAndMessaging::{
            GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetForegroundWindow, GetWindowLongW,
            GetWindowPlacement, GetWindowRect, IsIconic, IsZoomed, SC_MAXIMIZE, SW_SHOWMAXIMIZED,
            SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SendMessageW,
            SetWindowPlacement, SetWindowPos, USER_DEFAULT_SCREEN_DPI, WINDOWPLACEMENT, WINDOWPOS,
            WM_ACTIVATE, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_GETMINMAXINFO,
            WM_MOVE, WM_NCDESTROY, WM_NCLBUTTONDOWN, WM_SHOWWINDOW, WM_SIZE, WM_SYSCOMMAND,
            WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, WPF_RESTORETOMAXIMIZED,
        },
    },
};

/// Temporary window-geometry diagnostics, enabled when `RNPLUS_EXTREME_WINDOW_DIAG` is set.
///
/// Writes to `%TEMP%\rnote-plus-extreme-window-diag.log`. Remove together with the
/// call sites once the reported window-shrink bug is understood.
pub(crate) fn diag_log(line: &str) {
    use std::io::Write;

    if !diag_enabled() {
        return;
    }
    let path = std::env::temp_dir().join("rnote-plus-extreme-window-diag.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{:?} {line}", std::time::SystemTime::now());
    }
}

fn diag_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("RNPLUS_EXTREME_WINDOW_DIAG").is_some())
}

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

pub(super) fn preserve_native_size(toplevel: &gdk::Toplevel) {
    // GTK measures its remembered default size, while Windows owns this frame.
    // GDK Win32 resizes before saving the fullscreen restore rectangle, so using
    // that measurement also shrinks normal windows on each fullscreen roundtrip.
    // Preserve the mapped client allocation. GDK still applies GTK's minimum
    // size and configured sizes from native user resizing.
    toplevel.connect_compute_size(|toplevel, size| {
        let surface = toplevel.dynamic_cast_ref::<gdk::Surface>().unwrap();
        let mut client = RECT::default();
        // SAFETY: compute-size runs on the UI thread for this live surface.
        let hwnd = unsafe { gdk_win32_surface_get_handle(surface.to_glib_none().0) };
        if surface.is_mapped()
            && !hwnd.is_null()
            && unsafe { IsIconic(hwnd) == 0 }
            && unsafe { GetClientRect(hwnd, &mut client) != 0 }
            && client.right > 0
            && client.bottom > 0
        {
            let scale = surface.scale_factor().max(1);
            size.set_size(client.right / scale, client.bottom / scale);
        }
    });
}

pub(super) fn fullscreen_action(window: &RnAppWindow) -> gio::SimpleAction {
    let action =
        gio::SimpleAction::new_stateful("fullscreen", None, &window.is_fullscreen().to_variant());
    let restore = RefCell::new(None);
    action.connect_change_state(glib::clone!(
        #[weak]
        window,
        move |_, value| {
            let Some(fullscreen) = value.and_then(|value| value.get::<bool>()) else {
                return;
            };
            if fullscreen == window.is_fullscreen() {
                return;
            }
            if fullscreen {
                restore.replace(
                    with_surface(&window, |hwnd, _| {
                        let mut placement = WINDOWPLACEMENT {
                            length: size_of::<WINDOWPLACEMENT>() as u32,
                            ..Default::default()
                        };
                        // SAFETY: this HWND is owned by the live surface on the UI thread.
                        (unsafe { GetWindowPlacement(hwnd, &mut placement) } != 0)
                            .then_some((hwnd as usize, placement))
                    })
                    .flatten(),
                );
                window.fullscreen();
            } else {
                window.unfullscreen();
                if let Some((original_hwnd, mut placement)) = restore.borrow_mut().take() {
                    // GDK restores the frame synchronously. Apply the original
                    // placement afterward, including its maximized state.
                    glib::idle_add_local_once(glib::clone!(
                        #[weak]
                        window,
                        move || {
                            with_surface(&window, |hwnd, _| {
                                if hwnd as usize == original_hwnd {
                                    let maximize = placement.showCmd == SW_SHOWMAXIMIZED as u32;
                                    if maximize {
                                        placement.showCmd = SW_SHOWNORMAL as u32;
                                        placement.flags &= !WPF_RESTORETOMAXIMIZED;
                                    }
                                    // SAFETY: revalidated against the current live surface.
                                    if unsafe { SetWindowPlacement(hwnd, &placement) } == 0 {
                                        tracing::warn!(
                                            "Could not restore the window after fullscreen"
                                        );
                                    } else if maximize {
                                        // GDK must observe SC_MAXIMIZE so its configure
                                        // bookkeeping preserves the normal restore size.
                                        unsafe {
                                            SendMessageW(
                                                hwnd,
                                                WM_SYSCOMMAND,
                                                SC_MAXIMIZE as WPARAM,
                                                0,
                                            );
                                        }
                                    }
                                }
                            });
                        }
                    ));
                }
            }
        }
    ));
    window.connect_fullscreened_notify(glib::clone!(
        #[weak]
        action,
        move |window| action.set_state(&window.is_fullscreen().to_variant())
    ));
    action
}

pub(super) fn watch_fullscreen_focus(window: &RnAppWindow) {
    window.connect_fullscreened_notify(|window| {
        let focus = gtk4::prelude::GtkWindowExt::focus(window).map(|widget| widget.downgrade());
        // GDK emits the notification before changing the native frame. Restore
        // focus after the frame, placement restoration and GTK allocations.
        glib::idle_add_local_full(
            glib::Priority::LOW,
            glib::clone!(
                #[weak]
                window,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    with_surface(&window, |hwnd, _| {
                        // SAFETY: this surface owns the live HWND on the UI thread.
                        // Only refocus a window that is already in the foreground.
                        if unsafe { GetForegroundWindow() } != hwnd {
                            return;
                        }
                        // GDK's focus API calls SW_SHOWMAXIMIZED even for an
                        // already-maximized window, leaving its maximizing flag
                        // set until the next restore. SetFocus avoids that resize.
                        unsafe { SetFocus(hwnd) };
                        gtk4::prelude::GtkWindowExt::set_focus(&window, None::<&gtk4::Widget>);
                        if let Some(widget) = focus.as_ref().and_then(|focus| focus.upgrade())
                            && widget.is_mapped()
                            && widget.is_sensitive()
                        {
                            widget.grab_focus();
                        } else if let Some(canvas) = window.active_tab_canvas() {
                            canvas.grab_focus();
                        }
                        diag_log(&format!(
                            "fullscreen focus restored to {:?}",
                            gtk4::prelude::GtkWindowExt::focus(&window)
                                .map(|widget| widget.type_().name())
                        ));
                    });
                    glib::ControlFlow::Break
                }
            ),
        );
    });
}

/// Logs the window messages that can change geometry or the maximized state.
unsafe fn log_window_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
    if !diag_enabled() {
        return;
    }
    let zoomed = unsafe { IsZoomed(hwnd) };
    match msg {
        WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED => {
            let pos = unsafe { &*(lparam as *const WINDOWPOS) };
            diag_log(&format!(
                "msg=WINDOWPOS{} x={} y={} cx={} cy={} flags=0x{:08x} zoomed={zoomed}",
                if msg == WM_WINDOWPOSCHANGING {
                    "CHANGING"
                } else {
                    "CHANGED"
                },
                pos.x,
                pos.y,
                pos.cx,
                pos.cy,
                pos.flags
            ));
        }
        WM_SIZE => diag_log(&format!(
            "msg=WM_SIZE w={} h={} zoomed={zoomed}",
            (lparam as u32) & 0xffff,
            ((lparam as u32) >> 16) & 0xffff
        )),
        WM_MOVE => diag_log(&format!("msg=WM_MOVE zoomed={zoomed}")),
        WM_SYSCOMMAND => diag_log(&format!(
            "msg=WM_SYSCOMMAND cmd=0x{:04x} zoomed={zoomed}",
            wparam & 0xfff0
        )),
        WM_NCLBUTTONDOWN => diag_log(&format!(
            "msg=WM_NCLBUTTONDOWN hit=0x{:x} zoomed={zoomed}",
            wparam
        )),
        WM_ENTERSIZEMOVE => diag_log("msg=WM_ENTERSIZEMOVE"),
        WM_EXITSIZEMOVE => diag_log(&format!("msg=WM_EXITSIZEMOVE zoomed={zoomed}")),
        WM_DPICHANGED => diag_log(&format!("msg=WM_DPICHANGED zoomed={zoomed}")),
        WM_ACTIVATE => diag_log(&format!("msg=WM_ACTIVATE wparam={wparam}")),
        WM_SHOWWINDOW => diag_log(&format!("msg=WM_SHOWWINDOW wparam={wparam}")),
        WM_GETMINMAXINFO => diag_log("msg=WM_GETMINMAXINFO"),
        _ => (),
    }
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
        log_window_message(hwnd, msg, wparam, lparam);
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
        diag_log(&format!(
            "sync_interface_font dpi={dpi} scale={} percent={percent:.4}",
            surface.scale_factor()
        ));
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
    diag_log(&format!(
        "restore_at_startup width={width} height={height} maximized={maximized} is_maximized={}",
        window.is_maximized()
    ));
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
            // Use the same system command as the native caption. GDK's Win32
            // backend observes SC_MAXIMIZE before the window position changes.
            // Windows can then keep the normal placement for a later restore.
            if maximized && !window.is_fullscreen() && IsZoomed(hwnd) == 0 && IsIconic(hwnd) == 0 {
                SendMessageW(hwnd, WM_SYSCOMMAND, SC_MAXIMIZE as WPARAM, 0);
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
