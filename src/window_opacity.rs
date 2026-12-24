#[cfg(windows)]
pub fn set_window_opacity(frame: &eframe::Frame, opacity: f32) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE, LWA_ALPHA,
        WS_EX_LAYERED,
    };

    let Ok(handle) = frame.window_handle() else {
        return;
    };
    if let RawWindowHandle::Win32(win32) = handle.as_raw() {
        let hwnd = win32.hwnd.get() as HWND;
        let clamped = if opacity.is_finite() {
            opacity.clamp(0.2, 1.0)
        } else {
            1.0
        };
        let alpha = (clamped * 255.0).round() as u8;
        unsafe {
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if (ex_style & (WS_EX_LAYERED as isize)) == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style | (WS_EX_LAYERED as isize));
            }
            SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        }
    }
}

#[cfg(not(windows))]
pub fn set_window_opacity(_frame: &eframe::Frame, _opacity: f32) {}
