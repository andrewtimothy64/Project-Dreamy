use std::future::Future;
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::window::{window_proc, Window};
use crate::log;

const CLASS: PCWSTR = w!("DreamyJendela");
const ADAPTER_BUDGET: Duration = Duration::from_secs(15);

pub struct App {
    windows: Vec<*mut Window>,
}

impl App {
    pub fn new() -> Self {
        App { windows: Vec::new() }
    }

    pub fn run(mut self) {
        std::panic::set_hook(Box::new(|info| log(&format!("PANIC: {info}"))));
        log("run: mulai");
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

            let instance =
                wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());

            // wgpu 31: enumerate_adapters kini async — pakai block_on sendiri.
            let adapters = block_on(&instance, instance.enumerate_adapters(wgpu::Backends::all()), ADAPTER_BUDGET)
                .unwrap_or_default();

            if adapters.is_empty() {
                return fatal("Dreamy tidak menemukan GPU adapter.");
            }

            // GetModuleHandleW mengembalikan HMODULE; HINSTANCE dikonversi via Into.
            let module = GetModuleHandleW(None).ok();
            let base = WNDCLASSW {
                hInstance: module.map(Into::into).unwrap_or_default(),
                hCursor: Default::default(),
                lpszClassName: CLASS,
                lpfnWndProc: Some(window_proc),
                style: CS_DBLCLKS,
                ..Default::default()
            };
            // ATOM adalah alias u16; 0 = gagal.
            if RegisterClassW(&base) == 0 {
                return fatal("RegisterClassW gagal; window tidak dapat dibuat.");
            }

            let dpi = GetDpiForSystem() as i32;
            let hwnd = match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS,
                w!("Dreamy"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1200 * dpi / 96,
                780 * dpi / 96,
                None,
                None,
                module.map(Into::into),
                None,
            ) {
                Ok(h) => h,
                Err(_) => return fatal("CreateWindowExW gagal membuat window."),
            };

            // Mesin multi-GPU / monitor campuran (monitor virtual + iGPU):
            // adapter "high performance" belum tentu yang bisa mempresentasikan
            // ke monitor jendela ini (get_default_config -> None). Coba semua
            // adapter; yang pertama mendukung surface yang dipakai.
            let mut win = None;
            for cand in adapters.iter() {
                let (device, queue) = match block_on(
                    &instance,
                    cand.request_device(&wgpu::DeviceDescriptor::default()),
                    ADAPTER_BUDGET,
                ) {
                    Some(Ok(d)) => d,
                    _ => continue,
                };
                if let Ok(w) = Window::create(&instance, cand, &device, &queue, hwnd) {
                    win = Some(w);
                    break;
                }
            }
            let win = match win {
                Some(w) => w,
                None => {
                    return fatal("Tidak ada adapter GPU yang mendukung surface pada monitor ini.");
                }
            };
            let raw: *mut Window = Box::into_raw(Box::new(win));
            let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
            // M1.2: tab harus ada sebelum ShowWindow (ShowWindow langsung
            // memicu WM_SIZE), dan mesin dinyalakan sekarang: environment
            // async-nya dikembali lewat antrean event (ADR 0008).
            let data = crate::exe_dir().join("data");
            (*raw).start_engine(&data);
            // Paksa WM_NCCALCSIZE ulang sekarang handler sudah aktif: bar judul
            // bawaan hilang, strip atas jadi milik shell (M1).
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            let _ = ShowWindow(hwnd, SW_SHOWDEFAULT);
            self.windows.push(raw);
            log("run: masuk loop pesan");

            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
                // Panen event mesin jendela yang mengirim pesan (I5: antrean
                // per jendela; siap untuk multi-jendela di M6). Hanya pointer
                // terdaftar yang boleh di-deref: runtime WebView2 membuat
                // jendelanya sendiri di thread ini dan memakai GWLP_USERDATA
                // untuk pointer COM internalnya — deref asing = AV
                // (WER: 0xc0000005 in dreamy.exe, crash di antara msg 0x401).
                let user = GetWindowLongPtrW(m.hwnd, GWLP_USERDATA);
                if self.windows.iter().any(|p| *p as isize == user) {
                    (&mut *(user as *mut Window)).drain_events();
                }
            }

            for p in self.windows {
                drop(Box::from_raw(p));
            }
        }
    }
}

// Fatal: log + dialog. Subsystem windows (double-click dari Explorer) tidak
// punya console dan release memakai panic=abort, jadi tanpa dialog kegagalan
// ini benar-benar tak terlihat.
fn fatal(msg: &str) {
    log(&format!("FATAL: {msg}"));
    eprintln!("Dreamy: {msg}");
    unsafe {
        let text: Vec<u16> = format!("Dreamy: {msg}")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let cap: Vec<u16> = "Dreamy".encode_utf16().chain(std::iter::once(0)).collect();
        let _ = MessageBoxW(
            None,
            PCWSTR::from_raw(text.as_ptr()),
            PCWSTR::from_raw(cap.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

// Wgpu menyelesaikan future-nya saat instance di-poll (ADR 0007);
// Dreamy tidak memakai async runtime.
fn block_on<F: Future>(instance: &wgpu::Instance, fut: F, budget: Duration) -> Option<F::Output> {
    let mut fut = Box::pin(fut);
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);
    let deadline = Instant::now() + budget;
    loop {
        instance.poll_all(false);
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return Some(value),
            Poll::Pending if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(1))
            }
            Poll::Pending => return None,
        }
    }
}

fn noop_waker() -> Waker {
    fn clone(_: *const ()) -> RawWaker {
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    fn noop(_: *const ()) {}
    const VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
    unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) }
}

#[cfg(test)]
mod tests {
    use super::App;

    #[test]
    fn app_constructs() {
        let _ = App::new();
    }
}
