//! One temporary input window across the virtual desktop. No global input hooks.
use super::{Selection, colorref};
use std::{
    ptr::{null, null_mut},
    sync::{OnceLock, Weak},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, POINT},
        Graphics::{
            Dwm::DwmFlush,
            Gdi::{BLACK_BRUSH, CLR_INVALID, GetDC, GetPixel, GetStockObject, ReleaseDC},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::VK_ESCAPE, WindowsAndMessaging::*},
    },
    core::w,
};

const FAILED: &str = "Windows could not start screen picking.";
const UNREADABLE: &str = "Windows could not read that screen pixel.";
// Zero alpha would make the window click-through. Remove it before reading the pixel.
const HIT_TEST_ALPHA: u8 = 1;
const SESSION_TIMER: usize = 1;
const SESSION_CHECK_MS: u32 = 50;

struct Overlay(HWND);
impl Drop for Overlay {
    fn drop(&mut self) {
        // Created and destroyed on this same worker. Destruction also removes its timer.
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

fn position(session: Weak<()>) -> Result<Option<POINT>, &'static str> {
    static CLASS: OnceLock<u16> = OnceLock::new();
    // All pointers refer to system handles, static strings, or live stack values.
    unsafe {
        let instance = GetModuleHandleW(null());
        let name = w!("Cujuju.ColorPicker.Sampler");
        let cursor = LoadCursorW(null_mut(), IDC_CROSS);
        if cursor.is_null() || instance.is_null() {
            return Err(FAILED);
        }
        let atom = CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                lpszClassName: name,
                hCursor: cursor,
                hbrBackground: GetStockObject(BLACK_BRUSH),
                ..Default::default()
            })
        });
        if *atom == 0 {
            return Err(FAILED);
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            name,
            null(),
            WS_POPUP,
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(FAILED);
        }
        let _overlay = Overlay(hwnd);
        if SetLayeredWindowAttributes(hwnd, 0, HIT_TEST_ALPHA, LWA_ALPHA) == 0
            || SetTimer(hwnd, SESSION_TIMER, SESSION_CHECK_MS, None) == 0
        {
            return Err(FAILED);
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        if GetForegroundWindow() != hwnd {
            return Err(FAILED);
        }
        SetCursor(cursor);
        let mut message = MSG::default();
        while session.strong_count() != 0 && GetForegroundWindow() == hwnd {
            if GetMessageW(&mut message, null_mut(), 0, 0) <= 0 {
                break;
            }
            if message.hwnd == hwnd {
                match message.message {
                    WM_LBUTTONUP => return Ok(Some(message.pt)),
                    WM_RBUTTONUP | WM_CLOSE => break,
                    WM_KEYDOWN if message.wParam == VK_ESCAPE as usize => break,
                    _ => {}
                }
            }
            DispatchMessageW(&message);
        }
        Ok(None)
    }
}

fn pixel(point: POINT) -> Selection {
    // Wait for the compositor to remove the overlay. The screen DC is borrowed until ReleaseDC.
    unsafe {
        if DwmFlush() < 0 {
            return Err(UNREADABLE);
        }
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return Err(UNREADABLE);
        }
        let color = GetPixel(dc, point.x, point.y);
        ReleaseDC(null_mut(), dc);
        if color == CLR_INVALID {
            return Err(UNREADABLE);
        }
        Ok(Some(colorref(color)))
    }
}

pub(super) fn pick(session: Weak<()>) -> Selection {
    // Use the same physical coordinates for MSG.pt and GetPixel across mixed-DPI monitors.
    if session.strong_count() == 0 {
        return Ok(None);
    }
    let prior = unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if prior.is_null() {
        return Err(FAILED);
    }
    let result = position(session).and_then(|point| point.map_or(Ok(None), pixel));
    // The executor can reuse this thread.
    unsafe {
        SetThreadDpiAwarenessContext(prior);
    }
    result
}
