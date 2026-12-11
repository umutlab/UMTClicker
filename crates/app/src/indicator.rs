//! Ekran köşesindeki durum noktası: tıklamayı geçiren, odak almayan pencere.
use crate::controls::wide;
use ac_core::settings::Corner;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SPI_GETWORKAREA, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow,
    SystemParametersInfoW, ULW_ALPHA, UpdateLayeredWindow, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// Önceden çarpılmış ARGB: yumuşak kenarlı daire.
pub fn pixels(size: usize, rgb: u32) -> Vec<u32> {
    let centre = size as f32 / 2.0;
    (0..size * size)
        .map(|i| {
            let dx = (i % size) as f32 + 0.5 - centre;
            let dy = (i / size) as f32 + 0.5 - centre;
            let cover = (centre - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            let alpha = (cover * 230.0) as u32;
            let channel = |shift: u32| ((rgb >> shift) & 0xFF) * alpha / 255;
            alpha << 24 | channel(16) << 16 | channel(8) << 8 | channel(0)
        })
        .collect()
}

/// Çalışma alanının istenen köşesindeki sol üst nokta.
pub fn place(corner: Corner, work: (i32, i32, i32, i32), size: i32) -> (i32, i32) {
    let (left, top, right, bottom) = work;
    let margin = 12;
    let (low_x, high_x) = (left + margin, right - size - margin);
    let (low_y, high_y) = (top + margin, bottom - size - margin);
    match corner {
        Corner::TopLeft => (low_x, low_y),
        Corner::TopRight => (high_x, low_y),
        Corner::BottomLeft => (low_x, high_y),
        Corner::BottomRight => (high_x, high_y),
    }
}

#[derive(Default)]
pub struct Indicator {
    window: Option<HWND>,
}

impl Indicator {
    fn window(&mut self) -> HWND {
        *self.window.get_or_insert_with(|| {
            let class = wide("STATIC");
            // SAFETY: hazır sınıf; üst pencere yok.
            unsafe {
                CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_TRANSPARENT
                        | WS_EX_TOPMOST
                        | WS_EX_TOOLWINDOW
                        | WS_EX_NOACTIVATE,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            }
        })
    }

    pub fn show(&mut self, corner: Corner, size: i32, rgb: u32) {
        let window = self.window();
        if window.is_null() || size <= 0 {
            return;
        }
        let image = pixels(size as usize, rgb);
        // SAFETY: bit eşlem `size`×`size` 32 bittir; tüm GDI nesneleri burada
        // oluşturulup burada bırakılır.
        unsafe {
            let mut work = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
            let (x, y) = place(corner, (work.left, work.top, work.right, work.bottom), size);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if !bitmap.is_null() {
                std::ptr::copy_nonoverlapping(image.as_ptr(), bits.cast(), image.len());
                let old = SelectObject(dc, bitmap);
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                UpdateLayeredWindow(
                    window,
                    std::ptr::null_mut(),
                    &POINT { x, y },
                    &SIZE { cx: size, cy: size },
                    dc,
                    &POINT { x: 0, y: 0 },
                    0,
                    &blend,
                    ULW_ALPHA,
                );
                SelectObject(dc, old);
                DeleteObject(bitmap);
                ShowWindow(window, SW_SHOWNOACTIVATE);
            }
            DeleteDC(dc);
        }
    }

    pub fn hide(&self) {
        if let Some(window) = self.window {
            // SAFETY: kendi penceremiz.
            unsafe { ShowWindow(window, SW_HIDE) };
        }
    }
}

impl Drop for Indicator {
    fn drop(&mut self) {
        if let Some(window) = self.window {
            // SAFETY: onu oluşturan iş parçacığında yok ediliyor.
            unsafe { DestroyWindow(window) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_has_clear_corners_and_solid_centre() {
        let image = pixels(32, 0x22_C55E);
        assert_eq!(image[0], 0);
        assert_eq!(image[16 * 32 + 16] >> 24, 230);
    }

    #[test]
    fn sits_in_the_chosen_corner() {
        let work = (0, 0, 1920, 1040);
        assert_eq!(place(Corner::TopRight, work, 32), (1876, 12));
        assert_eq!(place(Corner::BottomLeft, work, 32), (12, 996));
    }
}
