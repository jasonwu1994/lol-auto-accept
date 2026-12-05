use crate::augment::geometry::{CAPTURE_BAND_BOTTOM_RATIO, CAPTURE_BAND_TOP_RATIO};
use image::RgbImage;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameWindowRect {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForegroundWindowKind {
    LeagueGame,
    LeagueClient,
    /// One of this app's own augment windows (hero guide or OCR overlay). Treated as "still in
    /// game" so showing our own topmost windows can never hide them again.
    OwnWindow,
    Other,
}

#[derive(Clone, Debug)]
pub struct CapturedBand {
    pub window: GameWindowRect,
    pub band_top_px: u32,
    pub image: RgbImage,
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::{
            Foundation::{HWND, POINT, RECT},
            Graphics::Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, ClientToScreen,
                CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject,
                GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
            },
            UI::{
                Controls::Dialogs::{
                    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
                    OPENFILENAMEW,
                },
                WindowsAndMessaging::{
                    FindWindowW, GWL_EXSTYLE, GetClassNameW, GetClientRect, GetForegroundWindow,
                    GetWindowLongW, GetWindowTextW, HWND_TOPMOST, IsIconic, IsWindowVisible,
                    SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                    SetWindowDisplayAffinity, SetWindowLongW, SetWindowPos, ShowWindow,
                    WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                    WS_EX_TOPMOST, WS_EX_TRANSPARENT,
                },
            },
        },
        core::{PCWSTR, PWSTR},
    };

    const GAME_WINDOW_TITLE: &str = "League of Legends (TM) Client";
    const CLIENT_WINDOW_TITLE: &str = "League of Legends";

    pub fn foreground_window_kind(own_hwnds: &[isize]) -> ForegroundWindowKind {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return ForegroundWindowKind::Other;
            }
            if own_hwnds.contains(&(fg.0 as isize)) {
                return ForegroundWindowKind::OwnWindow;
            }
            let mut title_buf = [0u16; 256];
            let tlen = GetWindowTextW(fg, &mut title_buf);
            let title = String::from_utf16_lossy(&title_buf[..tlen.max(0) as usize]);
            if title == GAME_WINDOW_TITLE {
                return ForegroundWindowKind::LeagueGame;
            }
            let mut class_buf = [0u16; 128];
            let clen = GetClassNameW(fg, &mut class_buf);
            let class_name = String::from_utf16_lossy(&class_buf[..clen.max(0) as usize]);
            if class_name == "RiotWindowClass" {
                return ForegroundWindowKind::LeagueGame;
            }
            if title == CLIENT_WINDOW_TITLE || class_name == "RCLIENT" {
                return ForegroundWindowKind::LeagueClient;
            }
            ForegroundWindowKind::Other
        }
    }

    pub fn find_game_window() -> Option<GameWindowRect> {
        let wide: Vec<u16> = OsStr::new(GAME_WINDOW_TITLE)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let hwnd = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())).ok()?;
            if hwnd.0.is_null() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return None;
            }
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client).ok()?;
            let width = client.right.saturating_sub(client.left);
            let height = client.bottom.saturating_sub(client.top);
            if !(400..=16384).contains(&width) || !(300..=16384).contains(&height) {
                return None;
            }
            let mut origin = POINT { x: 0, y: 0 };
            if !ClientToScreen(hwnd, &mut origin).as_bool() {
                return None;
            }
            Some(GameWindowRect {
                left: origin.x,
                top: origin.y,
                width: width as u32,
                height: height as u32,
            })
        }
    }

    /// Captures ONLY the horizontal augment card band (`0.36H..0.54H`) from the screen DC
    /// using Win32 `BitBlt`. Copying ~18% of the window height keeps capture around ~1-2ms.
    pub fn capture_game_card_band(rect: GameWindowRect) -> Option<CapturedBand> {
        let band_top = ((rect.height as f32) * CAPTURE_BAND_TOP_RATIO).floor() as u32;
        let band_bottom = ((rect.height as f32) * CAPTURE_BAND_BOTTOM_RATIO)
            .ceil()
            .min(rect.height as f32) as u32;
        let band_h = band_bottom.saturating_sub(band_top).max(1);
        let band_w = rect.width.max(1);

        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.is_invalid() {
                return None;
            }
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            if mem_dc.is_invalid() {
                let _ = ReleaseDC(None, screen_dc);
                return None;
            }
            let bmp = CreateCompatibleBitmap(screen_dc, band_w as i32, band_h as i32);
            if bmp.is_invalid() {
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(None, screen_dc);
                return None;
            }

            let old = SelectObject(mem_dc, bmp.into());
            let blt_ok = BitBlt(
                mem_dc,
                0,
                0,
                band_w as i32,
                band_h as i32,
                Some(screen_dc),
                rect.left,
                rect.top + band_top as i32,
                SRCCOPY,
            )
            .is_ok();

            let mut result = None;
            if blt_ok {
                let mut bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: band_w as i32,
                        biHeight: -(band_h as i32), // top-down DIB
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bgra = vec![0u8; (band_w as usize) * (band_h as usize) * 4];
                let lines = GetDIBits(
                    mem_dc,
                    bmp,
                    0,
                    band_h,
                    Some(bgra.as_mut_ptr().cast()),
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                if lines > 0 {
                    let mut rgb = vec![0u8; (band_w as usize) * (band_h as usize) * 3];
                    for (px_bgra, px_rgb) in bgra
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(rgb.as_chunks_mut::<3>().0.iter_mut())
                    {
                        px_rgb[0] = px_bgra[2];
                        px_rgb[1] = px_bgra[1];
                        px_rgb[2] = px_bgra[0];
                    }
                    if let Some(img) = RgbImage::from_raw(band_w, band_h, rgb) {
                        result = Some(CapturedBand {
                            window: rect,
                            band_top_px: band_top,
                            image: img,
                        });
                    }
                }
            }

            SelectObject(mem_dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            result
        }
    }

    /// Configures the overlay HWND to stay topmost, never appear in Alt-Tab,
    /// optionally avoid focus activation (`no_activate`), optionally exclude from
    /// screen capture (`WDA_EXCLUDEFROMCAPTURE` vs `WDA_NONE`), and optionally pass
    /// mouse clicks through (`WS_EX_TRANSPARENT`).
    pub fn configure_overlay_hwnd(
        raw_hwnd: isize,
        click_through: bool,
        exclude_from_capture: bool,
        no_activate: bool,
    ) {
        let hwnd = HWND(raw_hwnd as *mut core::ffi::c_void);
        unsafe {
            let affinity = if exclude_from_capture {
                WDA_EXCLUDEFROMCAPTURE
            } else {
                WDA_NONE
            };
            let _ = SetWindowDisplayAffinity(hwnd, affinity);
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let mut next = ex | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0;
            if no_activate {
                next |= WS_EX_NOACTIVATE.0;
            } else {
                next &= !WS_EX_NOACTIVATE.0;
            }
            if click_through {
                next |= WS_EX_TRANSPARENT.0;
            } else {
                next &= !WS_EX_TRANSPARENT.0;
            }
            SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
            let flags = if no_activate {
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE
            } else {
                SWP_NOMOVE | SWP_NOSIZE
            };
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
    }

    /// Shows a window with `SW_SHOWNOACTIVATE`. Tauri's `show()` uses `SW_SHOW` after creation,
    /// which activates the window and steals the foreground from the game whenever Windows'
    /// foreground-lock rules allow it (typically right after a match loads).
    pub fn show_window_no_activate(raw_hwnd: isize) {
        let hwnd = HWND(raw_hwnd as *mut core::ffi::c_void);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }

    pub fn hide_window_native(raw_hwnd: isize) {
        let hwnd = HWND(raw_hwnd as *mut core::ffi::c_void);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }

    /// Opens the native Windows file picker filtered to image files.
    pub fn pick_image_file_dialog(owner_hwnd: isize) -> Option<String> {
        // Double-null-terminated UTF-16 filter string for Win32 GetOpenFileNameW.
        let filter: Vec<u16> = OsStr::new("圖片檔案 (*.png;*.jpg;*.jpeg;*.webp)\0*.png;*.jpg;*.jpeg;*.webp\0所有檔案 (*.*)\0*.*\0\0")
            .encode_wide()
            .collect();
        let title: Vec<u16> = OsStr::new("選擇要辨識的遊戲截圖")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut buf = vec![0u16; 4096];
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: HWND(owner_hwnd as *mut core::ffi::c_void),
            lpstrFilter: PCWSTR(filter.as_ptr()),
            nFilterIndex: 1,
            lpstrFile: PWSTR(buf.as_mut_ptr()),
            nMaxFile: buf.len() as u32,
            lpstrTitle: PCWSTR(title.as_ptr()),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };
        let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
        if !ok {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let path = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
}

#[cfg(windows)]
pub use win_impl::{
    capture_game_card_band, configure_overlay_hwnd, find_game_window, foreground_window_kind,
    hide_window_native, pick_image_file_dialog, show_window_no_activate,
};

#[cfg(not(windows))]
pub fn foreground_window_kind(_own_hwnds: &[isize]) -> ForegroundWindowKind {
    ForegroundWindowKind::Other
}

#[cfg(not(windows))]
pub fn find_game_window() -> Option<GameWindowRect> {
    None
}

#[cfg(not(windows))]
pub fn capture_game_card_band(_rect: GameWindowRect) -> Option<CapturedBand> {
    None
}

#[cfg(not(windows))]
pub fn configure_overlay_hwnd(
    _raw_hwnd: isize,
    _click_through: bool,
    _exclude_from_capture: bool,
    _no_activate: bool,
) {
}

#[cfg(not(windows))]
pub fn pick_image_file_dialog(_owner_hwnd: isize) -> Option<String> {
    None
}
