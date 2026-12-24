//! Works around a Wine repaint bug that turns ArcGIS Pro's interface black.
//!
//! WPF draws full frames into a Vulkan overlay on the main window. When a map
//! view (a child window) appears, Wine removes that overlay and exposes the
//! never-painted window below it, without asking the application to repaint.
//! This helper keeps that overlay from being used, and requests a repaint
//! whenever a child window changes.
//!
//! It also gives the main window a normal size again when the desktop shrinks
//! it to almost nothing. See `unshrink`.
#![no_std]
#![no_main]
use core::{ffi::c_void, panic::PanicInfo, ptr::{null, null_mut}};
use core::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};
type H = isize;
type EventProc = unsafe extern "system" fn(H, u32, H, i32, i32, u32, u32);

#[repr(C)]
struct Msg { hwnd: H, message: u32, wparam: usize, lparam: isize, time: u32, x: i32, y: i32, private: u32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }
#[repr(C)]
struct MonitorInfo { size: u32, monitor: Rect, work: Rect, flags: u32 }

#[link(name = "user32", kind = "raw-dylib")]
extern "system" {
    fn GetWindowRect(w: H, r: *mut Rect) -> i32;
    fn SetWindowPos(w: H, after: H, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    fn MonitorFromWindow(w: H, flags: u32) -> H;
    fn GetMonitorInfoW(monitor: H, info: *mut MonitorInfo) -> i32;
    fn SetWinEventHook(min: u32, max: u32, module: H, f: EventProc, pid: u32, tid: u32, flags: u32) -> H;
    fn UnhookWinEvent(hook: H) -> i32;
    fn FindWindowExW(parent: H, after: H, class: *const u16, title: *const u16) -> H;
    fn GetWindowThreadProcessId(w: H, pid: *mut u32) -> u32;
    fn GetAncestor(w: H, flags: u32) -> H;
    fn IsWindowVisible(w: H) -> i32;
    fn RedrawWindow(w: H, r: *const c_void, rgn: H, flags: u32) -> i32;
    fn MsgWaitForMultipleObjects(n: u32, h: *const H, all: i32, ms: u32, mask: u32) -> u32;
    fn GetWindow(w: H, which: u32) -> H;
    fn GetWindowLongW(w: H, index: i32) -> i32;
    fn IsWindow(w: H) -> i32;
    fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32,
        w: i32, h: i32, parent: H, menu: H, module: H, param: *const c_void) -> H;
    fn PeekMessageW(m: *mut Msg, w: H, a: u32, b: u32, remove: u32) -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
}
#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    fn CloseHandle(h: H) -> i32;
    fn CreateMutexW(security: *const c_void, own: i32, name: *const u16) -> H;
    fn GetLastError() -> u32;
    fn QueryFullProcessImageNameW(p: H, flags: u32, buf: *mut u16, len: *mut u32) -> i32;
    fn GetTickCount() -> u32;
    fn Sleep(ms: u32);
    fn ExitProcess(code: u32) -> !;
}

// Runtime symbols the compiler expects, taken from ntdll instead of a C runtime.
#[link(name = "ntdll", kind = "raw-dylib")]
extern "C" {
    fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8;
    fn memmove(d: *mut u8, s: *const u8, n: usize) -> *mut u8;
    fn memset(d: *mut u8, c: i32, n: usize) -> *mut u8;
    fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32;
}
#[used]
static KEEP: (
    unsafe extern "C" fn(*mut u8, *const u8, usize) -> *mut u8,
    unsafe extern "C" fn(*mut u8, *const u8, usize) -> *mut u8,
    unsafe extern "C" fn(*mut u8, i32, usize) -> *mut u8,
    unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
) = (memcpy, memmove, memset, memcmp);
#[no_mangle]
pub static _fltused: i32 = 0;
/// Never called: panics abort, so nothing unwinds.
#[no_mangle]
pub extern "C" fn __CxxFrameHandler3() -> i32 { 1 }

const SHOW: u32 = 0x8002;
const LOCATION: u32 = 0x800B;
const SYNCHRONIZE_AND_QUERY: u32 = 0x0010_0000 | 0x1000;
/// Repaint at once, then again while the new view settles (milliseconds). The
/// last ones are for dialogs, whose first full picture can arrive late and
/// cover the parts drawn after it.
const RETRIES: [u32; 7] = [0, 30, 80, 180, 400, 900, 2000];
const NAME: &[u8] = b"\\arcgispro.exe";

/// Main windows (one per ArcGIS Pro window) that already hold our pixel.
static PINS: [AtomicIsize; 8] = [const { AtomicIsize::new(0) }; 8];
/// Windows that changed since the last series of repaints. A dialog comes
/// together with other windows for its shadow, so one is not enough.
static ROOTS: [AtomicIsize; 8] = [const { AtomicIsize::new(0) }; 8];
static CHANGED: AtomicU32 = AtomicU32::new(0);

#[panic_handler]
fn panic(_: &PanicInfo) -> ! { unsafe { ExitProcess(101) } }

/// A main window of ArcGIS Pro: it stands alone and can be maximized.
unsafe fn is_main(root: H) -> bool {
    const MAXIMIZE_BOX: i32 = 0x0001_0000;
    IsWindowVisible(root) != 0 && GetWindow(root, 4) == 0 && GetWindowLongW(root, -16) & MAXIMIZE_BOX != 0
}

/// GNOME 50 forgets the size that X11 windows had before they were maximized
/// or snapped to a side, and restores them to a pixel or so. ArcGIS Pro then
/// ends up as a 100x64 speck. This makes it three quarters of the screen.
unsafe fn unshrink(root: H) {
    const MINIMIZED_OR_MAXIMIZED: i32 = 0x2100_0000;
    if !is_main(root) || GetWindowLongW(root, -16) & MINIMIZED_OR_MAXIMIZED != 0 { return; }
    let mut r = Rect::default();
    if GetWindowRect(root, &mut r) == 0 || r.right - r.left > 320 || r.bottom - r.top > 240 { return; }
    let mut m = MonitorInfo { size: 40, monitor: r, work: r, flags: 0 };
    if GetMonitorInfoW(MonitorFromWindow(root, 2), &mut m) == 0 { return; }
    let (w, h) = (m.work.right - m.work.left, m.work.bottom - m.work.top);
    // Not activated, order unchanged, and without waiting for ArcGIS Pro.
    SetWindowPos(root, 0, m.work.left + w / 8, m.work.top + h / 8, w * 3 / 4, h * 3 / 4, 0x4014);
}

/// Keeps a 1x1 child in a main window. Wine only uses the Vulkan overlay on
/// windows without visible children, so this keeps the overlay from being
/// attached and later torn away.
unsafe fn pin(root: H) {
    const STATIC: [u16; 7] = [b'S' as u16, b't' as u16, b'a' as u16, b't' as u16, b'i' as u16, b'c' as u16, 0];
    if !is_main(root) { return; }
    let mut free = None;
    for slot in &PINS {
        let child = slot.load(Relaxed);
        if child != 0 && IsWindow(child) != 0 {
            if GetAncestor(child, 2) == root { return; }
        } else if free.is_none() { free = Some(slot); }
    }
    let Some(slot) = free else { return };
    // Disabled child that never takes focus or notifies its parent.
    slot.store(CreateWindowExW(0x0800_0004, STATIC.as_ptr(), null(), 0x5800_0000,
        0, 0, 1, 1, root, 0, 0, null()), Relaxed);
}

unsafe extern "system" fn on_event(_: H, event: u32, w: H, object: i32, _: i32, _: u32, _: u32) {
    // Only whole windows, and only show/hide/reorder/move events.
    if object != 0 || !(event <= 0x8004 || event == LOCATION) { return; }
    let root = GetAncestor(w, 2);
    if root == 0 { return; }
    CHANGED.fetch_add(1, Relaxed);
    if ROOTS.iter().any(|r| r.load(Relaxed) == root) { return; }
    // Full only when many windows change at once; the oldest is done by then.
    if ROOTS.iter().all(|r| r.load(Relaxed) != 0) {
        for i in 1..ROOTS.len() { ROOTS[i - 1].store(ROOTS[i].load(Relaxed), Relaxed); }
        ROOTS[ROOTS.len() - 1].store(0, Relaxed);
    }
    if let Some(free) = ROOTS.iter().find(|r| r.load(Relaxed) == 0) { free.store(root, Relaxed); }
}

unsafe fn is_arcgis(process: H) -> bool {
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    if QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) == 0 { return false; }
    let len = len as usize;
    len >= NAME.len() && buf[len - NAME.len()..len].iter().zip(NAME)
        .all(|(&a, &b)| a < 128 && (a as u8).to_ascii_lowercase() == b)
}

/// Takes charge of one ArcGIS Pro, unless another copy of this helper has it.
/// The mutex disappears with its owner, so a dead helper can be replaced.
unsafe fn claim(pid: u32) -> bool {
    const ALREADY_EXISTS: u32 = 183;
    let mut name = [0u16; 24];
    for (to, from) in name.iter_mut().zip(b"arcgis-repaint-") { *to = *from as u16; }
    for i in 0..8 { name[15 + i] = b"0123456789abcdef"[(pid >> (28 - 4 * i)) as usize & 15] as u16; }
    let mutex = CreateMutexW(null(), 0, name.as_ptr());
    if mutex != 0 && GetLastError() == ALREADY_EXISTS { CloseHandle(mutex); return false; }
    true
}

/// Finds a running ArcGIS Pro by looking at the owners of visible windows.
unsafe fn find() -> Option<(u32, H)> {
    let mut w = 0;
    loop {
        w = FindWindowExW(0, w, null(), null());
        if w == 0 { return None; }
        if IsWindowVisible(w) == 0 { continue; }
        let mut pid = 0;
        GetWindowThreadProcessId(w, &mut pid);
        let p = OpenProcess(SYNCHRONIZE_AND_QUERY, 0, pid);
        if p == 0 { continue; }
        if is_arcgis(p) && claim(pid) { return Some((pid, p)); }
        CloseHandle(p);
    }
}

unsafe fn watch(pid: u32, process: H) {
    let hook = SetWinEventHook(SHOW, LOCATION, 0, on_event, pid, 0, 0);
    let mut msg = Msg { hwnd: 0, message: 0, wparam: 0, lparam: 0, time: 0, x: 0, y: 0, private: 0 };
    let (mut seen, mut start, mut step) = (0, 0u32, RETRIES.len());
    loop {
        let wait = match RETRIES.get(step) {
            Some(&at) => at.saturating_sub(GetTickCount().wrapping_sub(start)),
            None => u32::MAX,
        };
        // Wakes for the process ending, a window event, or the next retry.
        if MsgWaitForMultipleObjects(1, &process, 0, wait, 0x04FF) == 0 { break; }
        while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 { DispatchMessageW(&msg); }
        let changed = CHANGED.load(Relaxed);
        if changed != seen { seen = changed; start = GetTickCount(); step = 0; }
        if step == 0 {
            for root in &ROOTS { if root.load(Relaxed) != 0 { pin(root.load(Relaxed)); } }
        }
        if RETRIES.get(step).is_some_and(|&at| GetTickCount().wrapping_sub(start) >= at) {
            step += 1;
            for root in &ROOTS {
                // Never 0, which would mean every window on the desktop.
                if root.load(Relaxed) != 0 { RedrawWindow(root.load(Relaxed), null_mut(), 0, 1); } // RDW_INVALIDATE
                // Not at once: the desktop may still be busy resizing it.
                if step > 2 && root.load(Relaxed) != 0 { unshrink(root.load(Relaxed)); }
                if step == RETRIES.len() { root.store(0, Relaxed); }
            }
        }
    }
    UnhookWinEvent(hook);
}

#[no_mangle]
pub unsafe extern "system" fn start() -> ! {
    for _ in 0..600 {
        if let Some((pid, process)) = find() {
            watch(pid, process);
            ExitProcess(0)
        }
        Sleep(200);
    }
    ExitProcess(1)
}
