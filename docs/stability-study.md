# Stability study, 22 and 23 December 2026

Five separate faults made ArcGIS Pro look unstable under Wine, and a sixth kept
its maps under 60 fps.

## Method

Each run used a fresh copy of the environment on a hidden GNOME desktop, opened
the same project, and sampled pixels about every 10 ms for black areas.

- **Switch test:** 30 clicks between three view tabs.
- **Stress test:** about 52 s of random tab switches, zooming, rapid resizing,
  minimising and maximising. Runs were done in pairs, at the same time.
- **Late-frame test** (`tools/lab/late.py`): change something small, ask for one
  full redraw, and check that the newest picture is what is on screen.

## 1. Sign-in window crash: fixed

WebView2 exits with "GPU process isn't usable" because DXVK does not implement
`CreateSwapChainForComposition`. Fix: use Wine's own `dxgi`, `d3d11`,
`d3d10core` and `d3d9` for `msedgewebview2.exe` only (`arcgis-shell repair`).

## 2. Interface turns black: fixed in normal use

Switching to a map tab blacked out everything except the map.

| Switch test | Black events | Total | Longest |
|---|---|---|---|
| Wine 11.21, no fix | 12 | 8.52 s | 1051 ms |
| Wine 11.23, no fix | 11 | 4.98 s | 963 ms |
| Wine 12.0-rc3, no fix | 15 | 4.55 s | 979 ms |
| Repaint requests only, 11.21 | 20 | 2.88 s | 580 ms |
| Repaint + permanent child, 11.21 | 0 | 0 | 0 |
| Repaint + permanent child, 12.0-rc3 | 0 | 0 | 0 |
| Final launcher (3.8.0, Intel) | 0 | 0 | 0 |

Software drawing for the interface (`DisableHWAcceleration=1`) is **not** a fix:
the map went black instead (9 events, 9.9 s).

**Likely cause, from the Wine 11.21 and DXVK 3.2.1 source:** DXVK presents full
WPF frames through Vulkan and partial ones through GDI. Wine shows the Vulkan
frames in a separate client window, attached only while the main window has no
visible children. When a map appears, `client_surface_update_offscreen()`
detaches it. The window underneath was never painted, and nothing asks the
program to repaint.

**Fix:** `repaint/` keeps a 1x1 child in the main window so the client window is
never attached, and requests a repaint when child windows change.

Recordings of the finished screen, with 8 switches between a map and a layout:
17 of 332 pictures had a mostly black interface without the fixes, and 0 of 138
with them.

**Remaining:** short flashes (each under about 0.6 s) under the stress test.

## 3. Graphics device lost on NVIDIA: avoided

| Stress test | Runs | Failed |
|---|---|---|
| NVIDIA | 7 | 6 (5 device lost, 1 crash at startup) |
| Intel | 10 | 0 |

- NVIDIA failures spanned ArcGIS Pro 3.7.2 and 3.8.0, DirectX 11 and 12, Wine
  11.21 and 12.0-rc3, and DXVK with descriptor heaps on and off.
- All five device losses came just after a swapchain was resized.
- One matched a driver error: `Xid 109, CTX SWITCH TIMEOUT`.
- Two further crashes, in `vkQueuePresentKHR`, happened on NVIDIA in earlier
  switch tests that used alternative interface drawing settings.
- The one NVIDIA run that survived had no helper. The startup crash also had
  no helper, but the helper's effect on NVIDIA was not isolated.

The root cause is not proven. The launcher uses Intel graphics by default.

## 4. Screen shows the previous frame: fixed

Pages could stay blank or out of date until something else forced a redraw. In
the late-frame test, on Intel graphics:

| | Full redraws that showed the previous frame |
|---|---|
| No layer | 23 of 24 |
| No layer, `MESA_VK_WSI_PRESENT_MODE=immediate` | 23 of 24 |
| With the layer | 0 of 24 |

**Cause, from the Wine 11.21 source:** when a window has visible children, Wine
presents into a hidden client window and copies it to the visible one.
`win32u_vkQueuePresentKHR` makes that copy straight after the host's
`vkQueuePresentKHR` returns, but the host presents asynchronously. The copy
usually runs first and picks up the previous frame. A game draws again 16 ms
later, so nobody notices. A program that draws once and then stops is left
showing the old picture.

**Fix:** `present/` is a Vulkan layer under Wine. It watches the hidden window
with the X Damage extension, so that `vkQueuePresentKHR` returns once the X
server has drawn the new frame there. A wait gives up after 100 ms so it cannot
hang.

The permanent child from section 2 sends every full frame down this path, so
that fix alone made late frames more likely.

**Side effect:** the layer shows every frame ArcGIS Pro draws, including black
ones. When a map opened for the first time during very fast tab switching,
ArcGIS Pro drew two black frames and then nothing until the map had loaded, 1.7
to 2.6 s later. Reading the hidden window's pixels confirmed the frames were
black. Without the layer, an older white frame stayed on screen instead.
Opening a map normally did not do this.

## 5. Maps under 60 fps: fixed

Frame rate of the map while panning and zooming, Intel graphics, on a virtual
165 Hz screen (`tools/lab/fps.py`):

| | Average | Slowest 1% of frames |
|---|---|---|
| No fix (layout, frames counted only) | 57 to 58 fps | 20 ms |
| Layer waiting for present completion | 44 to 48 fps | 23 to 32 ms |
| Layer waiting for damage, immediate mode | 179 to 332 fps | 5 to 12 ms |

**Cause, from the Xwayland 24.1 source:** a window that is not itself on screen
has no refresh rate to follow, so Xwayland runs it from a fixed 17 ms timer
(`TIMER_LEN_COPY` in `xwayland-present.c`). Synced frames wait for that timer,
and so does the "present complete" event. That is why an earlier version of the
layer, which used `VK_KHR_present_wait`, cost another 10 fps.

**Fix:** the launcher asks DXVK and vkd3d-proton for immediate mode, and the
layer waits for the drawing itself instead of the completion event. The desktop
compositor still prevents tearing. No frames are drawn while the map is idle.

What reaches the eye is still limited by the screen's refresh rate.

## 6. Black dropdowns: fixed

The Command Search results, the zoom list below a layout and sometimes the
splash screen were solid black. Earlier tests missed this because they looked at
single windows. `tools/lab/screen.py` records the finished screen instead.

| | Search results | Zoom list |
|---|---|---|
| Installed fixes from sections 2 to 5 | black | black |
| Without the frame layer | black | not opened |
| Without the repaint helper | black | not opened |
| Without either | black | not opened |
| New layer | readable | readable |

**Cause:** Wine puts an empty window for Vulkan inside each popup. ArcGIS Pro
draws these popups another way, so that window never gets a picture, but it
covers the popup exactly and Xwayland then shows it alone. Details are in
report 3 of [the Wine report](wine-report.md).

**Fix:** the layer keeps such a window unmapped until its first frame. Marking
it as redirected instead made Wine quit with a BadAccess error, because Wine
does that itself.

**Remaining:** message boxes have a black strip at the bottom and right. They
are one title bar taller than their contents, with or without this fix.

## 7. Half-drawn dialogs: fixed

The Options window opened without its title, close button and Cancel button, and
clicking a page seemed to do nothing. The clicks did work: the window's own
contents were right, but the screen kept showing an earlier picture.

| | Complete after | Screen follows clicks |
|---|---|---|
| Without the frame layer | never | no |
| Layer as in section 6 | never | no |
| Layer keeps Xwayland on the real window | at the next click | yes |
| Same, and repaints every changed window | 0.16 s | yes |

**Causes**

1. DXVK draws a new window through Vulkan, but later changes straight into the
   real window. The Vulkan window inside it is exactly as large, so Xwayland
   keeps showing that one. See report 4 of [the Wine report](wine-report.md).
2. The first full picture probably arrives after the first small changes and
   covers them. The repaint helper is there to repair that, but only did so for
   the last window that changed. A dialog comes with separate windows for its
   shadow, so the dialog itself was skipped.

**Fix:** the layer keeps a one-pixel window, never visible, above the Vulkan one.
Xwayland only looks at the topmost window inside, sees a different size, and
shows the real window. The helper now repaints all windows that changed.

The scale list, zoom list, ribbon menus, right-click menus, project page and
"Save changes?" box were also checked on recordings and can be read.

## 8. Trying to break it

Each case was provoked on purpose in a separate copy of the installation.

| What was done | Before | Now |
|---|---|---|
| Start with no internet | Sign-in error after more than 85 s | Same, plus a notice with the reason |
| Start on Wi-Fi that is connected but dead | "Initializing" for about 5 minutes | Same, plus a notice with the reason |
| Wine replaced by a system update | Installation converted, no way back | `pin` prevents it; otherwise a snapshot and a notice |
| Update or installer goes wrong | No way back | Snapshot first, then `rollback` |
| Repaint helper killed | Black flashes return | Restarted within about a second |
| ArcGIS Pro killed | Window vanishes, nothing said | A notice says it closed |
| Disk full at start | Error only visible in a terminal | Notice with the reason |
| Disk full while running, layer logging a problem | The layer itself aborted the program (exit 134) | Keeps running |
| Terminal closed after starting from it | Windows programs killed at once, unsaved work lost | Keep running |
| Two starts in the same second | Both wrote to one log | Separate logs |
| Two ArcGIS Pro windows | Only one was looked after | One helper each |
| Linux path with spaces or accents | Passed on unchanged | Converted to a Windows path |
| ArcGIS Pro closed | Wine's services kept running | Shut down once nothing uses them |
| Window resized 600 times with the layer on | not tested | No growth in memory or open files |

ArcGIS Pro checks a named-user license online while it starts. The launcher can
only explain a failed check, not avoid it.

ArcGIS Pro 3.8.1 (3.8.1.4371) was installed over 3.8.0 with Esri's patch. Making
a geodatabase, points, projecting, buffering, rasters, and writing shapefile,
GeoJSON, GeoPackage, Excel and CSV all worked. So did saving, reopening a project
after a forced close, a second ArcGIS Pro window, a global 3D scene with terrain
and imagery, and exporting a layout to PDF, PNG, JPEG, SVG, TIFF, EPS and EMF.

## Ruled out

- Geoprocessing: 16 of 16 `arcpy` starts worked, and tools ran normally.
- Newer Wine alone: 11.23 and 12.0-rc3 still blacked out.
- DXVK descriptor heaps: turning them off did not prevent device loss.

## Not tested

Local 3D scenes, printing, editing sessions, long sessions, losing the network or
filling the disk while working, external monitors, other graphics cards, and
native X11 or non-GNOME desktops. Frame rates were measured on Intel graphics
only, with ArcGIS Pro 3.8.0 and before the changes in sections 6 and 7.

The one-command setup is tried on clean systems up to the point where Esri's
installer would start. The last steps were only tested separately: Esri's quiet
install on this laptop, with slightly different options, and the menu entry on an
existing installation.
