# Draft reports for WineHQ Bugzilla

Neither has been filed yet. They were written with the help of an AI assistant,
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
