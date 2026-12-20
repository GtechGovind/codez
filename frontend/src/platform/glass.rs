//! The glass look: the desktop shows through the window, blurred.
//!
//! - macOS: the system's own glass view on macOS 26 and later, GPUI's blur before.
//! - Windows: GPUI's blur, which is the system's acrylic on Windows 11 22H2 and later and the accent blur
//!   of Windows 10 before. GPUI does nothing before Windows 10 1809. Mica is not used: it shows only the
//!   wallpaper, not the windows behind.
//! - Linux: GPUI's blur on Wayland, where the compositor has the background effect or the KDE blur
//!   protocol. Elsewhere the window would only be transparent, which leaves the chat hard to read over
//!   other windows: X11 has no glass.

use gpui_kit::WindowBackgroundAppearance;

/// GPUI can show this kind of system as glass.
pub const IS_AVAILABLE: bool =
    cfg!(any(target_os = "macos", windows, target_os = "linux", target_os = "freebsd"));

/// Why this system cannot show glass, where it cannot.
pub fn unavailable() -> Option<&'static str> {
    if !IS_AVAILABLE {
        return Some("This system cannot show glass.");
    }
    #[cfg(windows)]
    if windows::build() < windows::FIRST_BLUR_BUILD {
        return Some("Glass needs Windows 10 version 1809 or later.");
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Some("Glass needs a Wayland session: X11 cannot blur what is behind a window.");
    }
    None
}

/// Why glass is off although the user wants it: the user asked the system for less transparency.
pub fn reduced() -> Option<&'static str> {
    reduce_transparency().then_some(if cfg!(windows) {
        "Off while Transparency effects are off in the Windows settings."
    } else {
        "Off while Reduce transparency is on in the macOS settings."
    })
}

/// Glass is shown when the user wants it, the system can, and the user did not ask the system for less
/// transparency.
pub fn is_shown(wanted: bool) -> bool {
    wanted && unavailable().is_none() && !reduce_transparency()
}

/// What lies behind the window's content. With the system's own glass the window is only transparent, and
/// the glass view does the blur: GPUI's blur draws flat grey on macOS 27. Without blur the window is only
/// transparent, and no glass view is put behind it.
pub fn background(glass: bool, blur: bool) -> WindowBackgroundAppearance {
    match (glass, blur, has_native_glass()) {
        (false, _, _) => WindowBackgroundAppearance::Opaque,
        (true, false, _) | (true, true, true) => WindowBackgroundAppearance::Transparent,
        (true, true, false) => WindowBackgroundAppearance::Blurred,
    }
}

#[cfg(windows)]
mod windows {
    use std::sync::OnceLock;

    use windows_sys::{
        Wdk::System::SystemServices::RtlGetVersion,
        Win32::System::{
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
            SystemInformation::OSVERSIONINFOW,
        },
    };

    /// The first build where GPUI blurs: Windows 10 1809.
    pub const FIRST_BLUR_BUILD: u32 = 17763;

    /// The build of Windows, asked once. `RtlGetVersion` tells the truth, where `GetVersionEx` tells what
    /// the program's manifest names.
    pub fn build() -> u32 {
        static BUILD: OnceLock<u32> = OnceLock::new();
        *BUILD.get_or_init(|| {
            let mut version = OSVERSIONINFOW {
                dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
                ..unsafe { std::mem::zeroed() }
            };
            // SAFETY: the function only writes to `version`, whose size it is given.
            let status = unsafe { RtlGetVersion(&mut version) };
            if status >= 0 { version.dwBuildNumber } else { 0 }
        })
    }

    /// "Transparency effects" in the Windows settings, under Personalization > Colors. On when unset.
    pub fn transparency_effects() -> bool {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide("EnableTransparency");
        let mut value = 1u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: the strings end with a zero, and `value` has the size given for a DWORD.
        let error = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&raw mut value).cast(),
                &mut size,
            )
        };
        error != 0 || value != 0
    }
}

#[cfg(target_os = "macos")]
mod native {
    use std::ffi::{c_char, c_void};

    use gpui_kit::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    type Object = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    }

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Object;
        fn sel_registerName(name: *const c_char) -> Object;
        fn objc_msgSend();
        /// On Intel a struct as large as `NSRect` comes back through memory, which `objc_msgSend` cannot do.
        #[cfg(target_arch = "x86_64")]
        fn objc_msgSend_stret();
    }

    /// The name the glass view goes by among the views of the window, to find it again.
    const NAME: &std::ffi::CStr = c"codez-glass";
    /// `NSViewWidthSizable | NSViewHeightSizable`.
    const FOLLOWS_SIZE: usize = 2 | 16;
    /// `NSWindowBelow`.
    const BELOW: isize = -1;

    fn sel(name: &std::ffi::CStr) -> Object {
        // SAFETY: registering a selector name has no conditions.
        unsafe { sel_registerName(name.as_ptr()) }
    }

    /// `objc_msgSend` with the given signature.
    macro_rules! send {
        ($($arg:ty),* => $ret:ty) => {
            // Used in `unsafe` blocks only, whose calls pass the arguments that the message takes.
            std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Object, Object $(, $arg)*) -> $ret>(
                objc_msgSend,
            )
        };
    }

    pub fn has_glass() -> bool {
        // SAFETY: looking a class up by name has no conditions.
        !unsafe { objc_getClass(c"NSGlassEffectView".as_ptr()) }.is_null()
    }

    /// Puts the system's glass behind everything in the window, or takes it away.
    pub fn set_glass(window: &Window, on: bool) {
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
        let view = handle.ns_view.as_ptr();
        // SAFETY: `view` is the window's live view, and these messages take no arguments.
        let object = unsafe { send!(=> Object) };
        let ns_window = unsafe { object(view, sel(c"window")) };
        if ns_window.is_null() {
            return;
        }
        let content = unsafe { object(ns_window, sel(c"contentView")) };
        if content.is_null() {
            return;
        }
        let found = find(content);
        match (on, found) {
            (true, None) => add(content),
            (false, Some(glass)) => unsafe { send!(=> ())(glass, sel(c"removeFromSuperview")) },
            _ => {}
        }
    }

    fn name() -> Object {
        let class = unsafe { objc_getClass(c"NSString".as_ptr()) };
        unsafe { send!(*const c_char => Object)(class, sel(c"stringWithUTF8String:"), NAME.as_ptr()) }
    }

    fn find(content: Object) -> Option<Object> {
        let views = unsafe { send!(=> Object)(content, sel(c"subviews")) };
        let count = unsafe { send!(=> usize)(views, sel(c"count")) };
        let name = name();
        (0..count).map(|index| unsafe { send!(usize => Object)(views, sel(c"objectAtIndex:"), index) }).find(
            |view| {
                let id = unsafe { send!(=> Object)(*view, sel(c"identifier")) };
                !id.is_null() && unsafe { send!(Object => i8)(id, sel(c"isEqualToString:"), name) } != 0
            },
        )
    }

    /// `[view bounds]`. The compiler passes the place for the `NSRect` as the ABI wants; only the
    /// function differs on Intel.
    fn bounds(view: Object) -> Rect {
        #[cfg(target_arch = "x86_64")]
        let function = objc_msgSend_stret;
        #[cfg(not(target_arch = "x86_64"))]
        let function = objc_msgSend;
        // SAFETY: `bounds` takes no arguments and returns an `NSRect`, which `Rect` lays out the same.
        unsafe {
            std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Object, Object) -> Rect>(
                function,
            )(view, sel(c"bounds"))
        }
    }

    fn add(content: Object) {
        let class = unsafe { objc_getClass(c"NSGlassEffectView".as_ptr()) };
        if class.is_null() {
            return;
        }
        let bounds = bounds(content);
        let glass = unsafe { send!(=> Object)(class, sel(c"alloc")) };
        let glass = unsafe { send!(Rect => Object)(glass, sel(c"initWithFrame:"), bounds) };
        if glass.is_null() {
            return;
        }
        unsafe {
            send!(usize => ())(glass, sel(c"setAutoresizingMask:"), FOLLOWS_SIZE);
            send!(Object => ())(glass, sel(c"setIdentifier:"), name());
            send!(Object, isize, Object => ())(
                content,
                sel(c"addSubview:positioned:relativeTo:"),
                glass,
                BELOW,
                std::ptr::null_mut(),
            );
            // The window holds it now.
            send!(=> ())(glass, sel(c"release"));
        }
    }
}

/// The system has a glass view of its own: macOS 26 and later.
pub fn has_native_glass() -> bool {
    #[cfg(target_os = "macos")]
    return native::has_glass();
    #[cfg(not(target_os = "macos"))]
    false
}

/// Shows the system's glass behind the window's content, where it has one.
pub fn set_native_glass(window: &gpui_kit::Window, on: bool) {
    #[cfg(target_os = "macos")]
    if has_native_glass() {
        native::set_glass(window, on);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (window, on);
}

/// "Reduce transparency" in the accessibility settings of macOS. Asked through the Objective-C runtime,
/// which GPUI has linked already, so that no other crate is needed.
#[cfg(target_os = "macos")]
pub fn reduce_transparency() -> bool {
    use std::ffi::{c_char, c_void};

    type Object = *mut c_void;
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Object;
        fn sel_registerName(name: *const c_char) -> Object;
        fn objc_msgSend();
    }
    // SAFETY: both messages exist since macOS 10.10, take no arguments and return an object and a BOOL.
    unsafe {
        let send = std::mem::transmute::<
            unsafe extern "C" fn(),
            unsafe extern "C" fn(Object, Object) -> Object,
        >(objc_msgSend);
        let ask = std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Object, Object) -> i8>(
            objc_msgSend,
        );
        let class = objc_getClass(c"NSWorkspace".as_ptr());
        if class.is_null() {
            return false;
        }
        let workspace = send(class, sel_registerName(c"sharedWorkspace".as_ptr()));
        !workspace.is_null()
            && ask(workspace, sel_registerName(c"accessibilityDisplayShouldReduceTransparency".as_ptr())) != 0
    }
}

/// "Transparency effects" off in the Windows settings.
#[cfg(windows)]
pub fn reduce_transparency() -> bool {
    !windows::transparency_effects()
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn reduce_transparency() -> bool {
    false
}
