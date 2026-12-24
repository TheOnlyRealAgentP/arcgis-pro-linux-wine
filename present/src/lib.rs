//! Vulkan layer that makes `vkQueuePresentKHR` return only after the frame has
//! been drawn into its X11 window.
//!
//! For windows with child windows, Wine presents into a hidden window and then
//! copies that window to the visible one. It copies straight after
//! `vkQueuePresentKHR`, but drivers present asynchronously, so the copy usually
//! holds the previous frame. Programs that draw once and stop, like ArcGIS Pro,
//! are left showing out-of-date content.
//!
//! The X server reports damage on the hidden window at the moment it draws the
//! new frame there, so this layer waits for that. Waiting for the present to
//! "complete" (VK_KHR_present_wait) also works, but Xwayland only reports that
//! on a 17 ms timer for hidden windows, which limits programs to under 60 fps.
//!
//! It also keeps dropdowns from turning black. Wine makes a window for Vulkan
//! inside every window that has a Direct3D device, even when the program draws
//! by other means, as WPF does for see-through popups. If that unused window
//! covers a popup exactly, Xwayland shows only it. See `Surface::hide`.
//!
//! The same choice by Xwayland leaves dialogs stuck on their first picture:
//! DXVK draws a whole window through Vulkan, but changed parts straight into
//! the real window, which Xwayland then isn't showing. See `Surface::cover`.
//!
//! Last, it keeps programs alive when a monitor is unplugged. Wine lists the
//! monitors and then asks about each one. If one disappears in between, the X
//! server answers with an error, and Wine lets that end the program. See
//! `survive_unplugging`.
#![allow(non_snake_case)]
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_short, c_ulong, c_void, CStr};
use std::mem::transmute;
use std::os::fd::{AsRawFd, RawFd};
use std::ptr::null;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::errors::{ConnectionError, ReplyError};
use x11rb::protocol::damage::{ConnectionExt as _, ReportLevel};
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, MapState, StackMode, WindowClass};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

type Ptr = *const c_void;
type Handle = u64;
type VkResult = i32;
type VoidFn = unsafe extern "system" fn();
type Gipa = unsafe extern "system" fn(Ptr, *const c_char) -> Option<VoidFn>;
type CreateFn = unsafe extern "system" fn(*const c_void, Ptr, *mut Ptr) -> VkResult;
type CreateDeviceFn = unsafe extern "system" fn(Ptr, *const Node, Ptr, *mut Ptr) -> VkResult;
type DestroyFn = unsafe extern "system" fn(Ptr, Ptr);
type CreateSurfaceFn = unsafe extern "system" fn(Ptr, *const SurfaceInfo, Ptr, *mut Handle) -> VkResult;
type CreateSwapFn = unsafe extern "system" fn(Ptr, *const SwapInfoHead, Ptr, *mut Handle) -> VkResult;
type DestroyHandleFn = unsafe extern "system" fn(Ptr, Handle, Ptr);
type PresentFn = unsafe extern "system" fn(Ptr, *const PresentInfo) -> VkResult;

const LOADER_INSTANCE: i32 = 47;
const LOADER_DEVICE: i32 = 48;
const INITIALIZATION_FAILED: VkResult = -3;
/// A hidden or closing window may never be drawn, so waits must give up. After
/// one gives up, the next ones are short until frames arrive again.
const PATIENT: Duration = Duration::from_millis(100);
const IMPATIENT: Duration = Duration::from_millis(4);

#[repr(C)]
struct Node { sType: i32, pNext: *const Node }
/// VkLayerInstanceCreateInfo / VkLayerDeviceCreateInfo.
#[repr(C)]
struct LayerInfo { sType: i32, pNext: *const Node, function: i32, link: *mut Link }
/// VkLayerInstanceLink / VkLayerDeviceLink (they differ only in the last type).
#[repr(C)]
struct Link { pNext: *mut Link, gipa: Gipa, second: Option<Gipa> }
/// VkNegotiateLayerInterface.
#[repr(C)]
pub struct Negotiate { sType: i32, pNext: Ptr, version: u32, gipa: Option<Gipa>, gdpa: Option<Gipa>, gpdpa: Option<Gipa> }
/// VkXlibSurfaceCreateInfoKHR; the XCB one differs only in the window's width.
#[repr(C)]
struct SurfaceInfo { sType: i32, pNext: Ptr, flags: u32, connection: Ptr, window: u32 }
/// The start of VkSwapchainCreateInfoKHR.
#[repr(C)]
struct SwapInfoHead { sType: i32, pNext: Ptr, flags: u32, surface: Handle }
#[repr(C)]
struct PresentInfo {
    sType: i32, pNext: Ptr, waitCount: u32, waits: Ptr, swapCount: u32, swaps: *const Handle,
    images: *const u32, results: *mut VkResult,
}

struct Instance { handle: usize, gipa: Gipa, destroy: Option<DestroyFn>, destroy_surface: Option<DestroyHandleFn> }
struct Device {
    gdpa: Gipa, destroy: Option<DestroyFn>, create_swap: Option<CreateSwapFn>,
    destroy_swap: Option<DestroyHandleFn>, present: Option<PresentFn>,
}

type Table<K, V> = RwLock<Option<HashMap<K, Arc<V>>>>;
static INSTANCES: Table<usize, Instance> = RwLock::new(None);
static DEVICES: Table<usize, Device> = RwLock::new(None);
static SURFACES: Table<Handle, Surface> = RwLock::new(None);
static SWAPCHAINS: Table<Handle, Swapchain> = RwLock::new(None);

/// ARCGIS_PRESENT_LOG=1 prints every frame; =nowait prints without waiting, to
/// measure what the wait costs.
static LOG: LazyLock<Option<(Instant, bool)>> = LazyLock::new(|| {
    std::env::var("ARCGIS_PRESENT_LOG").ok().map(|v| (Instant::now(), v != "nowait"))
});

/// Unlike `eprintln!`, does not abort the program if the log can't be written,
/// such as when the disk is full.
macro_rules! say { ($($t:tt)*) => {{ use std::io::Write; let _ = writeln!(std::io::stderr(), $($t)*); }} }

#[repr(C)]
struct PollFd { fd: RawFd, events: c_short, revents: c_short }
extern "C" { fn poll(fds: *mut PollFd, n: c_ulong, timeout: c_int) -> c_int; }

/// Xlib's XErrorEvent.
#[repr(C)]
struct XError { kind: c_int, display: Ptr, resource: c_ulong, serial: c_ulong, code: u8, request: u8, minor: u8 }
type XErrorHandler = unsafe extern "C" fn(Ptr, *mut XError) -> c_int;
extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> Ptr;
    fn dlsym(library: Ptr, name: *const c_char) -> Ptr;
}
const RTLD_LAZY: c_int = 1;
const RTLD_NOLOAD: c_int = 4;
/// The RANDR extension's request number, and the handler that was there before ours.
static ERRORS: OnceLock<(u8, Option<XErrorHandler>)> = OnceLock::new();

/// Drops errors about monitors. The call that caused one then returns nothing,
/// which Wine checks for. All other errors go where they went before.
unsafe extern "C" fn x_error(display: Ptr, e: *mut XError) -> c_int {
    let Some((randr, before)) = ERRORS.get() else { return 0 };
    if (*e).request == *randr {
        say!("arcgis-present: ignored X error {} for monitor request {}, a monitor was just removed", (*e).code, (*e).minor);
        return 0;
    }
    before.map_or(0, |f| f(display, e))
}
/// Puts `x_error` in place, once, if this program uses Xlib. Wine sets its own
/// handler when it loads Xlib, so that is always the earlier one.
fn survive_unplugging() {
    if ERRORS.get().is_some() { return; }
    let randr = || {
        let (x, _) = x11rb::connect(None).ok()?;
        Some(x.extension_information("RANDR").ok()??.major_opcode)
    };
    unsafe {
        let xlib = dlopen(c"libX11.so.6".as_ptr(), RTLD_LAZY | RTLD_NOLOAD);
        if xlib.is_null() { return; }
        type SetHandler = unsafe extern "C" fn(Option<XErrorHandler>) -> Option<XErrorHandler>;
        let Some(set) = transmute::<Ptr, Option<SetHandler>>(dlsym(xlib, c"XSetErrorHandler".as_ptr())) else { return };
        let Some(randr) = randr() else { return };
        // Stored before the handler can run: put it in place, then learn what was there.
        ERRORS.get_or_init(|| (randr, set(Some(x_error))));
    }
}

/// The X11 window behind a Vulkan surface.
struct Surface { window: u32, hidden: AtomicBool, cover: Mutex<Cover> }
/// A window that is never visible, and the parent it was made in.
#[derive(Clone, Copy, Default)]
struct Cover { parent: u32, window: u32 }
struct Swapchain { watch: Option<Watch>, surface: Arc<Surface> }

/// Connection used to hide and show windows.
static SWITCH: Mutex<Option<RustConnection>> = Mutex::new(None);

/// Runs `f` until it returns true. It gets a new connection if the old one is
/// gone, and a few tries, because Wine may only just have asked for the window
/// on its own connection.
fn switch(f: impl Fn(&RustConnection) -> Result<bool, ReplyError>) -> bool {
    let mut x = SWITCH.lock().unwrap();
    for _ in 0..5 {
        if x.is_none() { *x = x11rb::connect(None).ok().map(|c| c.0); }
        match x.as_ref().map(&f) {
            Some(Ok(true)) => return true,
            Some(Err(ReplyError::ConnectionError(_))) | None => *x = None,
            Some(_) => std::thread::sleep(Duration::from_millis(1)),
        }
    }
    false
}

impl Surface {
    /// Keeps a window that has no picture yet from being shown: Xwayland skips
    /// unmapped windows. Wine must stay able to redirect the window, so that
    /// can't be used to hide it.
    fn hide(window: u32) -> Surface {
        switch(|x| {
            if x.get_window_attributes(window)?.reply()?.map_state == MapState::UNMAPPED { return Ok(false); }
            x.unmap_window(window)?.check()?;
            Ok(true)
        });
        // Also when that failed, so that `show` always makes sure it is mapped.
        Surface { window, hidden: AtomicBool::new(true), cover: Mutex::default() }
    }
    /// Shows the window, for when it gets its first frame.
    fn show(&self) {
        if self.hidden.swap(false, Relaxed) {
            switch(|x| { x.map_window(self.window)?.check()?; Ok(true) });
        }
    }
}

impl Surface {
    /// Makes Xwayland show the real window instead of this Vulkan one inside
    /// it. Xwayland only looks at the topmost child, and passes over the ones
    /// that differ in size, so this keeps a tiny unmapped window on top. Wine
    /// can move its window back to the top, so this is checked for each frame.
    fn cover(&self) {
        let mut cover = self.cover.lock().unwrap();
        let old = *cover;
        let new = std::cell::Cell::new(old);
        switch(|x| {
            // Asked together, because the parent is nearly always the same.
            let (me, known) = (x.query_tree(self.window)?, x.query_tree(old.parent.max(1))?);
            let (me, known) = (me.reply()?, known.reply());
            if me.parent == me.root { return Ok(true); }
            let same = me.parent == old.parent;
            let children = if same { known?.children } else { x.query_tree(me.parent)?.reply()?.children };
            if children.last() != Some(&self.window) { return Ok(true); }
            if same && children.contains(&old.window) {
                x.configure_window(old.window, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))?.check()?;
                return Ok(true);
            }
            let id = x.generate_id().map_err(|_| ReplyError::ConnectionError(ConnectionError::UnknownError))?;
            x.create_window(0, id, me.parent, -1, -1, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new())?.check()?;
            new.set(Cover { parent: me.parent, window: id });
            Ok(true)
        });
        *cover = new.get();
        if old.window != 0 && old.window != cover.window { remove(old.window); }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        let cover = self.cover.get_mut().unwrap().window;
        if cover != 0 { remove(cover); }
    }
}
/// It may be gone already, together with the window it was in.
fn remove(window: u32) { switch(|x| { let _ = x.destroy_window(window)?.check(); Ok(true) }); }

/// Reports when the X server draws into one window.
struct Watch { x: Mutex<RustConnection>, window: u32, stalled: AtomicBool }
impl Watch {
    fn new(window: u32) -> Result<Watch, Box<dyn std::error::Error>> {
        let (x, _) = x11rb::connect(None)?;
        x.damage_query_version(1, 1)?.reply()?;
        let id = x.generate_id()?;
        x.damage_create(id, window, ReportLevel::RAW_RECTANGLES)?.check()?;
        Ok(Watch { x: Mutex::new(x), window, stalled: AtomicBool::new(false) })
    }
    /// Reads all pending events; true if the window was drawn into.
    fn drawn(&self, x: &RustConnection) -> bool {
        let mut drawn = false;
        while let Ok(Some(e)) = x.poll_for_event() {
            drawn |= matches!(e, Event::DamageNotify(d) if d.drawable == self.window);
        }
        drawn
    }
    fn clear(&self) { self.drawn(&self.x.lock().unwrap()); }
    fn wait(&self) -> bool {
        let x = self.x.lock().unwrap();
        let end = Instant::now() + if self.stalled.load(Relaxed) { IMPATIENT } else { PATIENT };
        loop {
            if self.drawn(&x) { self.stalled.store(false, Relaxed); return true; }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() { self.stalled.store(true, Relaxed); return false; }
            let mut p = PollFd { fd: x.stream().as_raw_fd(), events: 1, revents: 0 };
            unsafe { poll(&mut p, 1, left.as_millis() as c_int + 1); }
            // Error or hang-up: the X connection is gone.
            if p.revents & !1 != 0 { return false; }
        }
    }
}

/// Dispatchable handles start with a table pointer shared by all their children.
unsafe fn key(h: Ptr) -> usize { *(h as *const usize) }
fn find<K: std::hash::Hash + Eq, T>(map: &Table<K, T>, k: K) -> Option<Arc<T>> { map.read().unwrap().as_ref()?.get(&k).cloned() }
fn store<K: std::hash::Hash + Eq, T>(map: &Table<K, T>, k: K, v: Arc<T>) { map.write().unwrap().get_or_insert_with(HashMap::new).insert(k, v); }
fn take<K: std::hash::Hash + Eq, T>(map: &Table<K, T>, k: K) -> Option<Arc<T>> { map.write().unwrap().as_mut()?.remove(&k) }

/// Finds the loader's link for the next layer and steps it on for that layer.
unsafe fn next_link(mut n: *const Node, kind: i32) -> Option<(Gipa, Option<Gipa>)> {
    while !n.is_null() {
        let info = n as *mut LayerInfo;
        if (*n).sType == kind && (*info).function == 0 && !(*info).link.is_null() {
            let link = (*info).link;
            (*info).link = (*link).pNext;
            return Some(((*link).gipa, (*link).second));
        }
        n = (*n).pNext;
    }
    None
}
/// Looks up `name` and gives it the function type of the variable it fills.
macro_rules! load { ($get:expr, $h:expr, $name:literal) => { transmute::<Option<VoidFn>, _>($get($h, $name.as_ptr())) } }

unsafe extern "system" fn create_instance(info: *const c_void, alloc: Ptr, out: *mut Ptr) -> VkResult {
    let Some((gipa, _)) = next_link((*(info as *const Node)).pNext, LOADER_INSTANCE) else { return INITIALIZATION_FAILED };
    let create: Option<CreateFn> = load!(gipa, null(), c"vkCreateInstance");
    let Some(create) = create else { return INITIALIZATION_FAILED };
    let r = create(info, alloc, out);
    if r == 0 {
        survive_unplugging();
        store(&INSTANCES, key(*out), Arc::new(Instance {
            handle: *out as usize, gipa, destroy: load!(gipa, *out, c"vkDestroyInstance"), destroy_surface: load!(gipa, *out, c"vkDestroySurfaceKHR"),
        }));
    }
    r
}

unsafe extern "system" fn destroy_instance(h: Ptr, alloc: Ptr) {
    if h.is_null() { return; }
    if let Some(d) = take(&INSTANCES, key(h)).and_then(|i| i.destroy) { d(h, alloc) }
}

unsafe fn create_surface(h: Ptr, info: *const SurfaceInfo, alloc: Ptr, out: *mut Handle, name: &CStr) -> VkResult {
    let Some(i) = find(&INSTANCES, key(h)) else { return INITIALIZATION_FAILED };
    let create: Option<CreateSurfaceFn> = transmute((i.gipa)(h, name.as_ptr()));
    let Some(create) = create else { return INITIALIZATION_FAILED };
    let r = create(h, info, alloc, out);
    if r == 0 {
        survive_unplugging();
        store(&SURFACES, *out, Arc::new(Surface::hide((*info).window)));
    }
    r
}
unsafe extern "system" fn create_xlib_surface(h: Ptr, info: *const SurfaceInfo, alloc: Ptr, out: *mut Handle) -> VkResult {
    create_surface(h, info, alloc, out, c"vkCreateXlibSurfaceKHR")
}
unsafe extern "system" fn create_xcb_surface(h: Ptr, info: *const SurfaceInfo, alloc: Ptr, out: *mut Handle) -> VkResult {
    create_surface(h, info, alloc, out, c"vkCreateXcbSurfaceKHR")
}

unsafe extern "system" fn destroy_surface(h: Ptr, surface: Handle, alloc: Ptr) {
    take(&SURFACES, surface);
    if let Some(d) = find(&INSTANCES, key(h)).and_then(|i| i.destroy_surface) { d(h, surface, alloc) }
}

unsafe extern "system" fn create_device(gpu: Ptr, info: *const Node, alloc: Ptr, out: *mut Ptr) -> VkResult {
    let Some((gipa, Some(gdpa))) = next_link((*info).pNext, LOADER_DEVICE) else { return INITIALIZATION_FAILED };
    let Some(instance) = find(&INSTANCES, key(gpu)) else { return INITIALIZATION_FAILED };
    let create: Option<CreateDeviceFn> = load!(gipa, instance.handle as Ptr, c"vkCreateDevice");
    let Some(create) = create else { return INITIALIZATION_FAILED };
    let r = create(gpu, info, alloc, out);
    if r == 0 {
        let d = *out;
        store(&DEVICES, key(d), Arc::new(Device {
            gdpa, destroy: load!(gdpa, d, c"vkDestroyDevice"),
            create_swap: load!(gdpa, d, c"vkCreateSwapchainKHR"), destroy_swap: load!(gdpa, d, c"vkDestroySwapchainKHR"),
            present: load!(gdpa, d, c"vkQueuePresentKHR"),
        }));
    }
    r
}

unsafe extern "system" fn destroy_device(h: Ptr, alloc: Ptr) {
    if h.is_null() { return; }
    if let Some(d) = take(&DEVICES, key(h)).and_then(|d| d.destroy) { d(h, alloc) }
}

unsafe extern "system" fn create_swapchain(h: Ptr, info: *const SwapInfoHead, alloc: Ptr, out: *mut Handle) -> VkResult {
    let Some(create) = find(&DEVICES, key(h)).and_then(|d| d.create_swap) else { return INITIALIZATION_FAILED };
    let r = create(h, info, alloc, out);
    if r != 0 { return r; }
    // Not done when the surface is created: the X server may not have heard of
    // the window yet, because Wine's request can still be waiting to be sent.
    if let Some(surface) = find(&SURFACES, (*info).surface) {
        let watch = Watch::new(surface.window)
            .map_err(|e| say!("arcgis-present: cannot watch window {:x}, frames may show late: {e}", surface.window)).ok();
        store(&SWAPCHAINS, *out, Arc::new(Swapchain { watch, surface }));
    }
    r
}

unsafe extern "system" fn destroy_swapchain(h: Ptr, swap: Handle, alloc: Ptr) {
    take(&SWAPCHAINS, swap);
    if let Some(f) = find(&DEVICES, key(h)).and_then(|d| d.destroy_swap) { f(h, swap, alloc) }
}

unsafe extern "system" fn queue_present(queue: Ptr, info: *const PresentInfo) -> VkResult {
    let Some(present) = find(&DEVICES, key(queue)).and_then(|d| d.present) else { return INITIALIZATION_FAILED };
    let n = (*info).swapCount as usize;
    let swaps = if n == 0 { &[] } else { std::slice::from_raw_parts((*info).swaps, n) };
    let chains: Vec<_> = swaps.iter().map(|&s| find(&SWAPCHAINS, s)).collect();
    for c in chains.iter().flatten() {
        c.surface.cover();
        c.surface.show();
        if let Some(w) = &c.watch { w.clear(); }
    }
    let r = present(queue, info);
    if r < 0 { return r; }
    for (i, c) in chains.iter().enumerate() {
        let Some(w) = c.as_ref().and_then(|c| c.watch.as_ref()) else { continue };
        if !(*info).results.is_null() && *(*info).results.add(i) < 0 { continue; }
        let start = Instant::now();
        let drawn = LOG.is_none_or(|l| l.1).then(|| w.wait());
        if let Some((t0, _)) = *LOG {
            say!("arcgis-present: {:.2} window {:x} drawn {drawn:?} waited {:.2}",
                t0.elapsed().as_secs_f64() * 1e3, w.window, start.elapsed().as_secs_f64() * 1e3);
        }
    }
    r
}

/// Our replacement for a Vulkan function, if we have one.
unsafe fn hook(name: &CStr, device_only: bool) -> Option<VoidFn> {
    let f: *const () = match name.to_bytes() {
        b"vkGetDeviceProcAddr" => get_device_proc as *const (),
        b"vkDestroyDevice" => destroy_device as *const (),
        b"vkCreateSwapchainKHR" => create_swapchain as *const (),
        b"vkDestroySwapchainKHR" => destroy_swapchain as *const (),
        b"vkQueuePresentKHR" => queue_present as *const (),
        _ if device_only => return None,
        b"vkGetInstanceProcAddr" => get_instance_proc as *const (),
        b"vkCreateInstance" => create_instance as *const (),
        b"vkDestroyInstance" => destroy_instance as *const (),
        b"vkCreateDevice" => create_device as *const (),
        b"vkCreateXlibSurfaceKHR" => create_xlib_surface as *const (),
        b"vkCreateXcbSurfaceKHR" => create_xcb_surface as *const (),
        b"vkDestroySurfaceKHR" => destroy_surface as *const (),
        _ => return None,
    };
    Some(transmute::<*const (), VoidFn>(f))
}

unsafe extern "system" fn get_instance_proc(h: Ptr, name: *const c_char) -> Option<VoidFn> {
    let ours = hook(CStr::from_ptr(name), false);
    if h.is_null() { return ours; }
    // Only offer functions the next layer has, as it would.
    let real = find(&INSTANCES, key(h)).and_then(|i| (i.gipa)(h, name))?;
    Some(ours.unwrap_or(real))
}

unsafe extern "system" fn get_device_proc(h: Ptr, name: *const c_char) -> Option<VoidFn> {
    if h.is_null() { return None; }
    let real = (find(&DEVICES, key(h))?.gdpa)(h, name)?;
    Some(hook(CStr::from_ptr(name), true).unwrap_or(real))
}

/// Entry point the Vulkan loader looks for.
///
/// # Safety
/// `n` must point to a valid `VkNegotiateLayerInterface`.
#[no_mangle]
pub unsafe extern "system" fn vkNegotiateLoaderLayerInterfaceVersion(n: *mut Negotiate) -> VkResult {
    (*n).version = (*n).version.min(2);
    (*n).gipa = Some(get_instance_proc);
    (*n).gdpa = Some(get_device_proc);
    (*n).gpdpa = None;
    0
}
