// SPDX-License-Identifier: GPL-3.0-only
//! Windows.Graphics.Capture on our own D3D11 device, so the encoder can use the same textures.

use windows::Foundation::TimeSpan;
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{HWND, LPARAM, POINT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsIconic, IsWindowVisible};
use windows::core::{BOOL, Interface, Result};

pub fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut device = None;
    let mut context = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    let device: ID3D11Device = device.unwrap();
    // WGC's free-threaded pool and the encoder touch the device from different threads.
    let _ = unsafe { device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true) };
    Ok((device, context.unwrap()))
}

/// Visible, non-minimized top-level windows with a title.
pub fn list_windows() -> Vec<(HWND, String)> {
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        let out = unsafe { &mut *(lp.0 as *mut Vec<(HWND, String)>) };
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if n > 0 && unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() } {
            out.push((hwnd, String::from_utf16_lossy(&buf[..n as usize])));
        }
        true.into()
    }
    let mut out = Vec::new();
    let _ = unsafe { EnumWindows(Some(cb), LPARAM(&mut out as *mut _ as isize)) };
    out
}

pub fn item_for_window(title_part: &str) -> Result<(GraphicsCaptureItem, String)> {
    let needle = title_part.to_lowercase();
    let (hwnd, title) = list_windows()
        .into_iter()
        .find(|(_, t)| t.to_lowercase().contains(&needle))
        .ok_or_else(|| windows::core::Error::new(windows::Win32::Foundation::E_INVALIDARG, format!("no window matching {title_part:?}")))?;
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    Ok((unsafe { interop.CreateForWindow(hwnd)? }, title))
}

pub fn item_for_hwnd(hwnd: isize) -> Result<GraphicsCaptureItem> {
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    unsafe { interop.CreateForWindow(HWND(hwnd as _)) }
}

/// The main monitor, or the one the mouse is on.
pub fn item_for_monitor(under_mouse: bool) -> Result<GraphicsCaptureItem> {
    let mut at = POINT { x: 0, y: 0 };
    if under_mouse {
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut at) };
    }
    let mon = unsafe { MonitorFromPoint(at, if under_mouse { windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST } else { MONITOR_DEFAULTTOPRIMARY }) };
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    unsafe { interop.CreateForMonitor(mon) }
}

pub struct Capture {
    pool: Direct3D11CaptureFramePool,
    _session: GraphicsCaptureSession,
}

impl Capture {
    pub fn start(device: &ID3D11Device, item: &GraphicsCaptureItem, fps: u32) -> Result<Self> {
        let winrt_device: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)? }.cast()?;
        // One buffer: WGC keeps only the newest frame, so frames we don't take are dropped at the source.
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt_device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, item.Size()?)?;
        let session = pool.CreateCaptureSession(item)?;
        // Optional on older Windows builds; failing just means the yellow border / uncapped rate.
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetMinUpdateInterval(TimeSpan { duration: 10_000_000 / fps as i64 });
        session.StartCapture()?;
        Ok(Self { pool, _session: session })
    }

    /// Newest captured frame, if one arrived since the last call. Keep the frame alive while
    /// using the texture: dropping it hands the buffer back to WGC.
    pub fn next_frame(&self) -> Option<(Direct3D11CaptureFrame, ID3D11Texture2D)> {
        let frame = self.pool.TryGetNextFrame().ok()?;
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface().ok()?.cast().ok()?;
        let tex = unsafe { access.GetInterface().ok()? };
        Some((frame, tex))
    }
}
