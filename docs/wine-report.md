# Draft reports for WineHQ Bugzilla

None has been filed yet. They were written with the help of an AI assistant,
so check Wine's current rules on that, and reproduce the problem yourself,
before filing. The WebView2 sign-in crash looks like existing bug 58921.

---

## Report 1: offscreen Vulkan presents copy the previous frame

**Summary:** win32u/winex11: client surface is copied to the window before the
host present has completed, so the window shows the previous frame

**Component:** winex11.drv

**Versions:** Wine Staging 11.21 with DXVK 3.2.1. Not tested with plain
(non-Staging) Wine or on a native X11 session.

**System:** Fedora 44 based, GNOME/Mutter (Xwayland), Intel RPL-P (Mesa).

**Steps**
1. Run a program that presents with Vulkan into a window that has a visible
   child window, and that draws only when something changes. ArcGIS Pro's WPF
   interface (d3d9 through DXVK) does this.
2. Change something, let it draw one full frame, and leave it idle.

**Expected:** The window shows the last frame presented.

**Actual:** It shows the one before. In 24 single redraws, 23 showed the
previous frame.

**Analysis:** `win32u_vkQueuePresentKHR()` calls the host's
`vkQueuePresentKHR` and then `client_surface_present()`.
`X11DRV_client_surface_present()` does an immediate `NtGdiStretchBlt` from the
client window to the whole window. The host present is asynchronous, so nothing
makes the copy wait until the new frame is in the client window. Programs that
present continuously hide this, because the next present shows the missed frame.

**Supporting evidence:** a Vulkan layer that waits, before returning from
`vkQueuePresentKHR`, until the X server reports damage on the client window
changes the result from 23 of 24 late to 0 of 30 (source in `present/`).

**Possible direction:** when the client surface is offscreen, copy when the
client window is damaged instead of straight after the present call.

Waiting for present completion (`vkWaitForPresentKHR` or CompleteNotify) also
fixes the content, but under Xwayland it arrives on a fixed 17 ms timer for
these windows, because they have no frame callback (`TIMER_LEN_COPY` in
`xwayland-present.c`). In the same program that lowered 57 fps to about 46 fps,
while waiting for damage with immediate mode gave 179 to 332 fps.

---

## Report 2: window goes black when a child window appears

**Summary:** ArcGIS Pro 3.7 and 3.8: WPF window goes black when a child window with
a Vulkan swapchain appears

**Component:** winex11.drv

**Versions:** Reproduced with Wine Staging 11.21, 11.23 and 12.0-rc3, using
DXVK 3.2.1 and vkd3d-proton 3.2.0. Not tested with plain (non-Staging) Wine.
With builtin d3d9 there was one 150 ms event, but that run crashed.

**System:** Fedora 44 based, GNOME/Mutter (Xwayland), NVIDIA 595.112.07.

**Steps**
1. Open a project with a map view and a non-map view (ModelBuilder) as tabs.
2. Switch between the tabs repeatedly.

**Expected:** The rest of the window stays drawn.

**Actual:** Everything except the map turns black, for up to about 1 s. In 30
switches: 12 events, 8.5 s in total (11.21); 15 events, 4.6 s (12.0-rc3).

**Analysis (from reading the source, not confirmed with a trace):**
DXVK's d3d9 presents full frames through Vulkan and partial frames through GDI.
While the WPF top-level window has no visible children,
`needs_offscreen_rendering()` returns FALSE and the client window is attached.
When the map's child window is shown it returns TRUE, and
`client_surface_update_offscreen()` calls `detach_client_window()`. This exposes
the whole window, which has never received the full frames. No expose or
WM_PAINT reaches the application, so it stays black until the next present.

**Supporting evidence**
- Calling `RedrawWindow(hwnd, NULL, NULL, RDW_INVALIDATE)` on the top-level
  window when a child is shown shortens the black periods.
- Keeping a permanent visible 1x1 child in the top-level window, so the client
  window is never attached, removes them (0 events in 30 switches, on both
  11.21 and 12.0-rc3).

**Possible direction:** invalidate the window, or copy the client window's
contents, when a client surface goes from onscreen to offscreen.

---

## Report 3: layered popups turn black under Xwayland

**Summary:** winex11: unused Vulkan client window hides the contents of WPF
layered popups under Xwayland

**Component:** winex11.drv

**Versions:** Wine Staging 11.21 with DXVK 3.2.1, Xwayland 24.1.14. Not tested
with plain (non-Staging) Wine.

**System:** Fedora 44 based, GNOME/Mutter 50, Intel RPL-P (Mesa).

**Steps**
1. Run a WPF program that uses d3d9 through DXVK and has popups with
   `AllowsTransparency` (ArcGIS Pro: type in Command Search, or open the zoom
   list below a layout).

**Expected:** The list is readable.

**Actual:** A solid black rectangle of the right size. The program's splash
screen can turn black the same way. Ribbon menus are not affected.

**Analysis**
- WPF creates a Direct3D device for the popup but draws it with
  `UpdateLayeredWindow`. DXVK creates a Vulkan surface that is never presented
  to, so `create_client_window()` adds a mapped 24-bit child that covers the
  32-bit whole window exactly.
- `XGetImage` on the whole window returns the correct list, while a recording
  of the screen shows black. The child contains only black.
- Because the depths differ, the child has a pixmap of its own.
  `xwl_window_update_surface_window()` in Xwayland's `xwayland-window.c` then
  picks the child as the window to show: it has the same size, is mapped, has
  no alpha and is not manually redirected.
- Menus that keep their size probably escape because this choice is only made
  again when the window changes, such as when a list grows.

**Supporting evidence:** a Vulkan layer that unmaps the client window when the
surface is created, and maps it before the first `vkQueuePresentKHR`, fixes all
of these cases (`Surface::hide` in `present/src/lib.rs`).

**Possible direction:** map the client window at the first present instead of
when it is created.

---

## Report 4: windows stay on their first Vulkan frame under Xwayland

**Summary:** winex11: GDI drawing after a Vulkan present is not shown under
Xwayland when the client window covers the whole window

**Component:** winex11.drv

**Versions and system:** as in report 3.

**Steps**
1. Run a WPF program that uses d3d9 through DXVK and open a dialog without child
   windows (ArcGIS Pro: Project > Options).
2. Click something in it that changes only part of the window.

**Expected:** The change is visible.

**Actual:** The screen keeps showing the first picture. The program did react:
`XGetImage` on the whole window returns the new contents.

**Analysis**
- DXVK presents the full window with `vkQueuePresentKHR`. When only part of it
  changes, it uses `StretchBlt` to the window instead
  (`D3D9SwapChainEx::PresentImageGDI`).
- The Vulkan frame is in the client window, and the GDI drawing in the whole
  window. Both are 24-bit and the same size here.
- After the Vulkan present, the client window has a pixmap of its own.
  `xwl_window_update_surface_window()` picks it as the window to show, so later
  drawing into the whole window never reaches the screen.

**Supporting evidence:** that function only looks at the topmost child and stops
if its size differs. A Vulkan layer that keeps an unmapped 1x1 InputOnly window
above the client window fixes this (`Surface::cover` in `present/src/lib.rs`).

**Possible direction:** Wine could do the same, or keep the client window
redirected while the program also draws with GDI.

---

## Report 5: unplugging a monitor can end any program under Xwayland

**Summary:** winex11: Uncaught BadRRCrtc/BadRROutput when a monitor disappears
between XRRGetScreenResources and XRRGetCrtcInfo

**Component:** winex11.drv

**Versions and system:** as in report 3. GNOME Shell 50.6, Xwayland 24.1.14.

**Steps**
1. Run a program that calls `EnumDisplaySettingsW(..., ENUM_CURRENT_SETTINGS, ...)`
   in a loop, such as `tools/lab/ask-screens.py`.
2. Plug a monitor in and out repeatedly. Virtual ones do:
   `RecordVirtual` in Mutter's screen cast interface.

**Expected:** Programs keep running.

**Actual:** A Wine process exits with status 1. It was `explorer.exe` in this
test, and once ArcGIS Pro itself:

    X Error of failed request:  BadRRCrtc (invalid Crtc parameter)
      Major opcode of failed request:  140 (RANDR)
      Minor opcode of failed request:  20 (RRGetCrtcInfo)

**Analysis**
- `xrandr.c` calls `pXRRGetOutputInfo` and `pXRRGetCrtcInfo` with IDs from an
  earlier request, without `X11DRV_expect_error`.
- Xwayland removes a monitor's output and CRTC when it is unplugged, so the IDs
  can be gone by then.
- `error_handler` in `x11drv_main.c` passes the error to Xlib's default handler,
  which exits.

**Supporting evidence:** ignoring errors from RANDR requests kept `explorer.exe`
alive through 45 of them in about 150 unplugs.

**Possible direction:** ignore RANDR errors on `gdi_display` in `ignore_error`, as
is done there for windows and drawables that have gone. The callers already
handle a missing result.
