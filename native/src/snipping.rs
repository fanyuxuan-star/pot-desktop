//! One transient, physical-pixel desktop snapshot. Only the selected pixels leave this module.
use crate::plugins::Res;
use std::{
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmFlush, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

pub type Image = arboard::ImageData<'static>;
const CANCEL: u32 = WM_APP + 20;

fn rect(a: POINT, b: POINT) -> RECT {
    RECT {
        left: a.x.min(b.x),
        top: a.y.min(b.y),
        right: a.x.max(b.x),
        bottom: a.y.max(b.y),
    }
}

struct Frame {
    dc: HDC,
    bitmap: HBITMAP,
    pixels: *mut u8,
    width: i32,
    height: i32,
}
impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
        }
    }
}
impl Frame {
    unsafe fn new(src: HDC, width: i32, height: i32) -> Res<Self> {
        if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 100_000_000 {
            return Err("桌面尺寸异常或过大".into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let frame = Self {
            dc: CreateCompatibleDC(src),
            bitmap: CreateDIBSection(src, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0),
            pixels: bits.cast(),
            width,
            height,
        };
        if frame.dc.is_null()
            || frame.bitmap.is_null()
            || bits.is_null()
            || SelectObject(frame.dc, frame.bitmap).is_null()
        {
            return Err("无法分配截图缓冲区".into());
        }
        Ok(frame)
    }

    unsafe fn desktop(x: i32, y: i32) -> Res<Self> {
        DwmFlush();
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return Err("无法访问桌面".into());
        }
        let result = Self::new(
            screen,
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
        .and_then(|f| {
            if BitBlt(
                f.dc,
                0,
                0,
                f.width,
                f.height,
                screen,
                x,
                y,
                SRCCOPY | CAPTUREBLT,
            ) == 0
            {
                return Err("屏幕截图失败".into());
            }
            Ok(f)
        });
        ReleaseDC(null_mut(), screen);
        result
    }

    fn crop(&self, r: RECT) -> Res<Image> {
        if r.left < 0
            || r.top < 0
            || r.right > self.width
            || r.bottom > self.height
            || r.right <= r.left
            || r.bottom <= r.top
        {
            return Err("截图区域无效".into());
        }
        let width = (r.right - r.left) as usize;
        let height = (r.bottom - r.top) as usize;
        let mut bytes = Vec::with_capacity(width * height * 4);
        // Top-down 32-bit DIB, rows are DWORD aligned. Flush GDI before reading.
        unsafe {
            if GdiFlush() == 0 {
                return Err("读取截图失败".into());
            }
            for y in r.top..r.bottom {
                let offset = ((y * self.width + r.left) * 4) as usize;
                bytes.extend_from_slice(std::slice::from_raw_parts(
                    self.pixels.add(offset),
                    width * 4,
                ));
            }
        }
        for bgra in bytes.chunks_exact_mut(4) {
            bgra.swap(0, 2);
            bgra[3] = 255;
        }
        Ok(Image {
            width,
            height,
            bytes: bytes.into(),
        })
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CLOSE | WM_CANCELMODE | WM_CAPTURECHANGED | WM_KILLFOCUS | WM_DISPLAYCHANGE => {
            PostMessageW(hwnd, CANCEL, 0, 0);
            0
        }
        WM_ERASEBKGND => 1,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub enum Outcome {
    Cancel,
    Selected(Res<Image>),
}

pub struct Session {
    hwnd: HWND,
    frame: Frame,
    anchor: Option<POINT>,
    area: RECT,
}
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            if GetCapture() == self.hwnd {
                ReleaseCapture();
            }
            DestroyWindow(self.hwnd);
        }
    }
}
impl Session {
    pub fn start() -> Res<Self> {
        unsafe {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            Self::open(Frame::desktop(x, y)?, x, y)
        }
    }

    unsafe fn open(frame: Frame, x: i32, y: i32) -> Res<Self> {
        let module = GetModuleHandleW(null());
        let class = w!("PotNativeRegionSelect");
        let cursor = LoadCursorW(null_mut(), IDC_CROSS);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: module,
            hCursor: cursor,
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err("无法注册截图窗口".into());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!("框选文字 · Esc 取消"),
            WS_POPUP,
            x,
            y,
            frame.width,
            frame.height,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if hwnd.is_null() {
            return Err("无法打开截图选区".into());
        }
        let s = Self {
            hwnd,
            frame,
            anchor: None,
            area: RECT::default(),
        };
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        SetCursor(cursor);
        InvalidateRect(hwnd, null(), 0);
        s.paint();
        Ok(s)
    }

    unsafe fn paint(&self) {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(self.hwnd, &mut ps);
        let r = ps.rcPaint;
        let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
        PatBlt(dc, x, y, w, h, BLACKNESS);
        let blended = GdiAlphaBlend(
            dc,
            x,
            y,
            w,
            h,
            self.frame.dc,
            x,
            y,
            w,
            h,
            BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as _,
                BlendFlags: 0,
                SourceConstantAlpha: 164,
                AlphaFormat: 0,
            },
        );
        if blended == 0 {
            BitBlt(dc, x, y, w, h, self.frame.dc, x, y, SRCCOPY);
        }
        let r = self.area;
        if r.right > r.left && r.bottom > r.top {
            BitBlt(
                dc,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                self.frame.dc,
                r.left,
                r.top,
                SRCCOPY,
            );
            SetDCBrushColor(dc, 0x00FFE230);
            FrameRect(dc, &r, GetStockObject(DC_BRUSH));
        }
        EndPaint(self.hwnd, &ps);
    }

    pub fn owns(&self, msg: &MSG) -> bool {
        msg.hwnd == self.hwnd
    }

    pub fn handle(&mut self, msg: &MSG) -> Option<Outcome> {
        let point = POINT {
            x: (msg.lParam as i16 as i32).clamp(0, self.frame.width),
            y: ((msg.lParam >> 16) as i16 as i32).clamp(0, self.frame.height),
        };
        unsafe {
            match msg.message {
                CANCEL | WM_RBUTTONDOWN => return Some(Outcome::Cancel),
                WM_KEYDOWN | WM_SYSKEYDOWN if msg.wParam == VK_ESCAPE as usize => {
                    return Some(Outcome::Cancel)
                }
                WM_PAINT => self.paint(),
                WM_LBUTTONDOWN => {
                    self.anchor = Some(point);
                    SetCapture(self.hwnd);
                }
                WM_MOUSEMOVE | WM_LBUTTONUP if self.anchor.is_some() => {
                    let next = rect(self.anchor.unwrap(), point);
                    if msg.message == WM_LBUTTONUP {
                        if next.right - next.left < 3 || next.bottom - next.top < 3 {
                            return Some(Outcome::Cancel);
                        }
                        return Some(Outcome::Selected(self.frame.crop(next)));
                    }
                    InvalidateRect(self.hwnd, &self.area, 0);
                    self.area = next;
                    InvalidateRect(self.hwnd, &self.area, 0);
                }
                _ => {
                    TranslateMessage(msg);
                    DispatchMessageW(msg);
                }
            }
        }
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn crop_is_top_down_opaque_and_bounded() {
        unsafe {
            let f = Frame::new(null_mut(), 6, 5).unwrap();
            SetPixel(f.dc, 2, 1, 0x00332211);
            SetPixel(f.dc, 3, 2, 0x00AABBCC);
            let image = f
                .crop(rect(POINT { x: 4, y: 3 }, POINT { x: 2, y: 1 }))
                .unwrap();
            assert_eq!((image.width, image.height), (2, 2));
            assert_eq!(&image.bytes[..4], &[0x11, 0x22, 0x33, 255]);
            assert_eq!(&image.bytes[12..], &[0xcc, 0xbb, 0xaa, 255]);
            assert!(f
                .crop(rect(POINT { x: -1, y: 0 }, POINT { x: 6, y: 5 }))
                .is_err());
            assert!(f.crop(RECT::default()).is_err());
        }
    }

    #[test]
    fn drag_from_any_corner() {
        for (a, b) in [
            ((-64, 10), (12, 90)),
            ((12, 90), (-64, 10)),
            ((-64, 90), (12, 10)),
            ((12, 10), (-64, 90)),
        ] {
            let r = rect(POINT { x: a.0, y: a.1 }, POINT { x: b.0, y: b.1 });
            assert_eq!((r.left, r.top, r.right, r.bottom), (-64, 10, 12, 90));
        }
    }

    pub fn tiny_word(dark: bool) -> Image {
        unsafe {
            let f = Frame::new(null_mut(), 42, 17).unwrap();
            PatBlt(f.dc, 0, 0, 42, 17, WHITENESS);
            let font = CreateFontW(-14, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, w!("Arial"));
            let old = SelectObject(f.dc, font);
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 42,
                bottom: 17,
            };
            DrawTextW(
                f.dc,
                w!("hello"),
                -1,
                &mut r,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            SelectObject(f.dc, old);
            DeleteObject(font);
            if dark {
                PatBlt(f.dc, 0, 0, 42, 17, DSTINVERT);
            }
            f.crop(r).unwrap()
        }
    }
    pub fn fixture_drag() -> Image {
        // Use a generated bitmap only: no desktop pixels, clipboard, or global input.
        unsafe {
            let f = Frame::new(null_mut(), 640, 180).unwrap();
            PatBlt(f.dc, 0, 0, 640, 180, WHITENESS);
            let font = CreateFontW(-40, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, w!("Arial"));
            let old = SelectObject(f.dc, font);
            let mut bounds = RECT {
                left: 20,
                top: 20,
                right: 620,
                bottom: 160,
            };
            DrawTextW(
                f.dc,
                w!("Hello Windows"),
                -1,
                &mut bounds,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            SelectObject(f.dc, old);
            DeleteObject(font);
            let mut s = Session::open(f, 80, 80).unwrap();
            let mut event = MSG {
                hwnd: s.hwnd,
                ..Default::default()
            };
            let mut input = |message, x, y| {
                event.message = message;
                event.wParam = VK_ESCAPE as _;
                event.lParam = ((y << 16) | x) as isize;
                s.handle(&event)
            };
            assert!(matches!(input(WM_KEYDOWN, 0, 0), Some(Outcome::Cancel)));
            assert!(matches!(input(WM_RBUTTONDOWN, 0, 0), Some(Outcome::Cancel)));
            assert!(input(WM_LBUTTONDOWN, 599, 140).is_none());
            assert!(input(WM_MOUSEMOVE, 41, 40).is_none());
            assert!(input(WM_PAINT, 0, 0).is_none());
            let Some(Outcome::Selected(Ok(image))) = input(WM_LBUTTONUP, 41, 40) else {
                panic!("no crop")
            };
            assert_eq!((image.width, image.height), (558, 100));
            let dc = GetDC(s.hwnd);
            let outside = GetPixel(dc, 10, 10);
            let inside = GetPixel(dc, 60, 60);
            ReleaseDC(s.hwnd, dc);
            drop(s);
            assert!(
                outside < inside && inside == 0xffffff,
                "tint: {outside:x} vs {inside:x}"
            );
            image
        }
    }
}
