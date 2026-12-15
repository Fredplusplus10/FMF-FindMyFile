//! Chromatic identities the backend knows about and the window icon of each one.
//!
//! Windows: title bar, taskbar and Alt+Tab. Linux: the window icon, where the desktop shows one.
//! macOS windows have no icon, and the Dock shows the one in the installed package.
//! The icon of the executable, shortcuts and pinned buttons is never changed.

use tauri::WebviewWindow;

macro_rules! identities {
    ($($id:literal $ico:literal $png:literal),* $(,)?) => {
        /// Identity and the file its window icon comes from.
        #[cfg(not(target_os = "linux"))]
        const ICONS: &[(&str, &[u8])] = &[$(($id, include_bytes!(concat!("../../assets/", $ico)))),*];
        #[cfg(target_os = "linux")]
        const ICONS: &[(&str, tauri::image::Image<'static>)] = &[$(($id, tauri::include_image!($png))),*];
    };
}

identities! {
    "monochrome" "installer/icon.ico" "../assets/installer/icon-128.png",
    "command" "identities/command/icon.ico" "../assets/identities/command/icon-128.png",
    "lime-carbon" "identities/lime-carbon/icon.ico" "../assets/identities/lime-carbon/icon-128.png",
    "cereza-mantequilla" "identities/cereza-mantequilla/icon.ico" "../assets/identities/cereza-mantequilla/icon-128.png",
    "coral-arena" "identities/coral-arena/icon.ico" "../assets/identities/coral-arena/icon-128.png",
    "spotlight" "identities/spotlight/icon.ico" "../assets/identities/spotlight/icon-128.png",
    "sentinel" "identities/sentinel/icon.ico" "../assets/identities/sentinel/icon-128.png",
    "terminal" "identities/terminal/icon.ico" "../assets/identities/terminal/icon-128.png",
    "blacklight" "identities/blacklight/icon.ico" "../assets/identities/blacklight/icon-128.png",
    "titanium" "identities/titanium/icon.ico" "../assets/identities/titanium/icon-128.png",
}

pub fn known(id: &str) -> bool {
    ICONS.iter().any(|(i, _)| *i == id)
}

/// Shows the icon of an identity. Only cosmetic, so a failure leaves the previous one.
#[cfg(windows)]
pub fn apply(window: &WebviewWindow, id: &str) {
    let Some(&(_, ico)) = ICONS.iter().find(|(i, _)| *i == id) else {
        return;
    };
    let w = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(hwnd) = w.hwnd() {
            native::set(hwnd.0, ico);
        }
    });
}

#[cfg(target_os = "linux")]
pub fn apply(window: &WebviewWindow, id: &str) {
    if let Some((_, image)) = ICONS.iter().find(|(i, _)| *i == id) {
        let _ = window.set_icon(image.clone());
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn apply(_: &WebviewWindow, _: &str) {}

/// The image inside an ICO file that is at least `side` pixels wide, or else the largest one.
#[cfg(any(windows, test))]
fn image_for(ico: &[u8], side: u32) -> Option<&[u8]> {
    let number = |at: usize, n: usize| {
        let b = ico.get(at..at + n)?;
        Some(b.iter().rev().fold(0usize, |v, &x| v << 8 | usize::from(x)))
    };
    let images = (0..number(4, 2)?).filter_map(|i| {
        let at = 6 + i * 16;
        let width = match number(at, 1)? {
            0 => 256,
            w => w as u32,
        };
        let (len, from) = (number(at + 8, 4)?, number(at + 12, 4)?);
        Some((width, ico.get(from..from.checked_add(len)?)?))
    });
    let best = images.min_by_key(|(w, _)| (*w < side, w.abs_diff(side)));
    best.map(|(_, bytes)| bytes)
}

#[cfg(windows)]
mod native {
    use super::image_for;
    use std::ffi::c_void;
    use std::sync::Mutex;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, DestroyIcon, HICON, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR,
        SM_CXICON, SM_CXSMICON, SendMessageW, WM_SETICON,
    };

    /// Icons created here and still in use (small, big), so they can be released. The ones the
    /// window had at start belong to the window library and are left alone.
    static OURS: Mutex<[usize; 2]> = Mutex::new([0; 2]);

    pub fn icon(ico: &[u8], side: i32) -> Option<HICON> {
        let image = image_for(ico, u32::try_from(side).ok()?)?;
        let len = u32::try_from(image.len()).ok()?;
        // SAFETY: `image` is valid for `len` bytes; the call copies it and checks its format.
        let icon = unsafe {
            CreateIconFromResourceEx(
                image.as_ptr(),
                len,
                1,
                0x0003_0000,
                side,
                side,
                LR_DEFAULTCOLOR,
            )
        };
        (!icon.is_null()).then_some(icon)
    }

    /// Windows keeps two icons per window: title bar (small), taskbar and Alt+Tab (big).
    pub fn set(hwnd: *mut c_void, ico: &[u8]) {
        let mut ours = OURS.lock().unwrap_or_else(|e| e.into_inner());
        let sizes = [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)];
        for ((kind, metric), slot) in sizes.into_iter().zip(ours.iter_mut()) {
            // SAFETY: `hwnd` is the live main window and this runs on its thread.
            let side = unsafe { GetSystemMetricsForDpi(metric, GetDpiForWindow(hwnd)) };
            let Some(new) = icon(ico, side) else { continue };
            // SAFETY: as above. The window has stopped using the previous icon of this slot
            // when the call returns, and only icons created here are destroyed.
            unsafe {
                SendMessageW(hwnd, WM_SETICON, kind as usize, new as isize);
                if *slot != 0 {
                    DestroyIcon(*slot as HICON);
                }
            }
            *slot = new as usize;
        }
    }

    #[cfg(test)]
    #[test]
    fn windows_accepts_the_icon_of_every_identity() {
        for (id, ico) in super::ICONS {
            for side in [16, 20, 24, 32, 40, 48, 64, 96] {
                let icon = icon(ico, side).unwrap_or_else(|| panic!("{id} at {side}px"));
                // SAFETY: created just above and not used anywhere else.
                assert_ne!(unsafe { DestroyIcon(icon) }, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_are_the_ones_of_the_interface_and_the_default_comes_first() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/identities");
        let names = std::fs::read_dir(dir).unwrap().map(|e| {
            let path = e.unwrap().path();
            path.file_stem().unwrap().to_string_lossy().into_owned()
        });
        let mut files: Vec<_> = names.collect();
        let mut ids: Vec<_> = ICONS.iter().map(|(id, _)| id.to_string()).collect();
        assert_eq!(ids[0], crate::session::DEFAULT_IDENTITY);
        files.sort();
        ids.sort();
        assert_eq!(ids, files);
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn the_sharpest_image_is_chosen_for_each_scale() {
        // Width stored in a PNG header.
        let width = |png: &[u8]| u32::from_be_bytes(png[16..20].try_into().unwrap());
        for (id, ico) in ICONS {
            for (asked, given) in [(16, 16), (24, 24), (32, 32), (40, 48), (64, 64), (999, 256)] {
                assert_eq!(width(image_for(ico, asked).unwrap()), given, "{id}");
            }
        }
    }

    #[test]
    fn a_damaged_icon_file_is_ignored() {
        assert_eq!(image_for(b"", 32), None);
        assert_eq!(image_for(&[0, 0, 1, 0, 9, 0, 1, 2, 3], 32), None);
        let mut out_of_range = vec![0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0];
        out_of_range.extend([255, 255, 255, 255, 255, 255, 255, 255]);
        assert_eq!(image_for(&out_of_range, 32), None);
    }
}
