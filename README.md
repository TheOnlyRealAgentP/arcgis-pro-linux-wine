# ArcGIS Pro on Linux (Wine, no virtual machine)

Run **Esri ArcGIS Pro 3.8** on Linux like any other program: no virtual machine,
no dual boot, and no changes to ArcGIS Pro itself. One command sets it up.

![ArcGIS Pro on Linux with a map of US national parks and 150 km buffers around them](docs/images/map.jpg)

> Unofficial. Not affiliated with or supported by Esri. This repo contains no
> Esri software: you need your own ArcGIS account and license. Back up your
> projects, and see [what has not been tested](docs/stability-study.md#not-tested).

## Install

**1. Download ArcGIS Pro from your ArcGIS account.** Sign in to ArcGIS Online,
click your name at the top, then **My settings**, **Licenses**, and **Download
ArcGIS Pro**. Leave the file in your Downloads folder. If the link is missing,
your organization's administrator has turned it off and can give you the file.

**2. Open a terminal, paste this line, and press Enter:**

```bash
curl -fsSL https://raw.githubusercontent.com/TheOnlyRealAgentP/arcgis-pro-linux-wine/main/install.sh | bash
```

It asks up to three things, then works by itself for 15 to 40 minutes:

- whether to install missing system packages, if there are any (your system asks
  for your password)
- which file is the ArcGIS Pro installer, if it isn't in Downloads
- whether you accept Esri's license agreement

**3. Open ArcGIS Pro from your applications menu and sign in.** The first start
takes a minute or two.

If something interrupts the setup, run the same line again. It continues where
it stopped.

### What you need

- 64-bit Linux from 2022 or newer, with a normal desktop
- 32 GB of free disk space, and at least 8 GB of memory (Esri recommends 32)
- a graphics card with a Vulkan driver, which most desktops already have
- an internet connection, also later: ArcGIS Pro checks your license online

### What the setup does

Everything goes into `~/arcgis-native`. Apart from missing system packages,
nothing on your system changes. To remove it all, see [Uninstall](#uninstall).

1. Gets a copy of Wine just for ArcGIS Pro, so system updates can't break it.
2. Creates a Windows environment inside that folder.
3. Installs what ArcGIS Pro needs from Microsoft: .NET, Visual C++, and WebView2
   for the sign-in window.
4. Adds the graphics layers (DXVK and vkd3d-proton) and standard fonts.
5. Runs the Esri installer you downloaded.
6. Adds ArcGIS Pro to your applications menu, and opens `.aprx` files with it.

Downloads come from Microsoft and from each project on GitHub. All but WebView2,
which Microsoft updates constantly, are checked against known checksums. You can
read [the script](install.sh) and [the setup](shell/src/setup.rs) first.

## What it looks like

| 3D scene: the Grand Canyon | Layout, ready to export |
|---|---|
| ![3D scene of the Grand Canyon with terrain and imagery](docs/images/scene-3d.jpg) | ![Print layout with a title and a map frame](docs/images/layout.jpg) |

These are real pictures of ArcGIS Pro 3.8.1 on Linux, with the account name
painted over. Basemaps: Esri, TomTom, Garmin, FAO, NOAA, USGS, EPA, USFWS.

## What this fixes

ArcGIS Pro starts under plain Wine, but looks broken. Both of these were taken
on the same laptop, without and with the fixes.

**Search results and drop-down lists are solid black**

| Without | With |
|---|---|
| ![Search results as a solid black box](docs/images/search-before.jpg) | ![Search results that can be read](docs/images/search-after.jpg) |

**Ribbon and panels turn black when you switch views**

| Without | With |
|---|---|
| ![Only the map is visible, everything around it is black](docs/images/interface-before.jpg) | ![The whole window is visible](docs/images/interface-after.jpg) |

| Problem | Fix |
|---|---|
| Search results and drop-down lists are black | [`present/`](present) keeps unused windows hidden |
| Ribbon and panels turn black | [`repaint/`](repaint) keeps Wine from blanking the window |
| Dialogs such as Options open half drawn and seem to ignore clicks | `present/` keeps the real window on screen, and `repaint/` completes it |
| The screen shows the previous picture until something else changes | `present/` waits for each frame to arrive |
| Maps stay under 60 frames per second on any screen | Frames are handed over at once: 57 became 179 to 332 |
| Unplugging a monitor can close ArcGIS Pro without warning | `present/` ignores questions about monitors that are gone |
| Un-maximizing on GNOME 50 can shrink the window to a speck | `repaint/` gives it a normal size again |
| The sign-in window crashes | The browser inside ArcGIS Pro gets its own graphics settings |
| Crashes with "device lost" on NVIDIA laptops | Intel graphics are used when present |
| A system update to Wine breaks things | ArcGIS Pro has its own copy of Wine |
| An ArcGIS update goes wrong | A snapshot is kept first, and `rollback` undoes it |
| "Initializing" for minutes with no explanation | A message says when ArcGIS Online can't be reached |

The frame fixes are not specific to ArcGIS. They may help other programs under
Wine that show the previous frame until something else redraws, or that stay at
about 57 fps under Xwayland. [The stability study](docs/stability-study.md)
explains each cause and how it was measured.

## Everyday use

| Command | What it does |
|---|---|
| `arcgis-shell run [project]` | Start ArcGIS Pro. The menu entry does this |
| `arcgis-shell install <file>` | Install an ArcGIS Pro update or patch (`.exe`, `.msi`, `.msp`), after taking a snapshot |
| `arcgis-shell rollback` | Go back to the newest snapshot |
| `arcgis-shell snapshot` | Keep a copy of the installation; the newest three are kept |
| `arcgis-shell doctor` | Check that everything is in place |
| `arcgis-shell stop` | Force everything closed; unsaved work is lost |

Your Linux files are on drive `Z:` in ArcGIS Pro, with your home folder under
`Z:\home`. Snapshots need btrfs or XFS, where they take seconds and almost no
space. They include projects saved on drive `C:`, but not folders such as
Documents that link to your Linux home.

To update the launcher, run the install line again.

## If something goes wrong

| You see | Try |
|---|---|
| "Unable to establish connection" when starting, or no basemaps | Check the internet connection, then start ArcGIS Pro again |
| "Initializing" for minutes | ArcGIS Online can't be reached. It gives up after about 5 minutes |
| ArcGIS Pro does not close or will not start again | `arcgis-shell stop` |
| It crashes with an NVIDIA card | On laptops, the default avoids that card. `ARCGIS_GPU=nvidia arcgis-shell run` uses it anyway |
| Picture problems | `ARCGIS_NO_LAYER=1 arcgis-shell run` turns the frame fixes off, to compare |
| The laptop gets hot | `VKD3D_FRAME_RATE=60 arcgis-shell run` limits the map's frame rate |
| `arcgis-shell: command not found` | Log out and in, or use `~/.local/bin/arcgis-shell` |
| Anything else | `arcgis-shell doctor`, then the newest file in `~/arcgis-native/logs` |

Still stuck? [Open an issue](https://github.com/TheOnlyRealAgentP/arcgis-pro-linux-wine/issues)
with your Linux version, graphics card and the output of `arcgis-shell doctor`.
Read logs before you share them: they can contain your user name and folders.

Known and harmless: message boxes and progress windows have a black strip along
the bottom and right edges.

## Tested on

ArcGIS Pro 3.8.0 and 3.8.1, on one laptop with Intel graphics and an NVIDIA RTX
4060: Nobara 44 (Fedora based), GNOME on Wayland, Wine 11.21 Staging, DXVK 3.2.1,
vkd3d-proton 3.2.

Every change is also tried on clean systems, up to the point where Esri's
installer would start: Ubuntu 22.04 and 24.04, Debian, Fedora, Arch Linux and
openSUSE Tumbleweed. ArcGIS Pro itself has not been run on those.
If you try one, please open an issue and say how it went.

## Uninstall

**This deletes everything in ArcGIS Pro's drive `C:`, including projects saved
there. Move those out first.**

```bash
arcgis-shell stop
rm -r ~/arcgis-native ~/.local/bin/arcgis-shell ~/.local/share/applications/arcgis-pro.desktop
```

## Build it yourself

You need Rust. The launcher contains the other two parts, so build it last.

```bash
git clone https://github.com/TheOnlyRealAgentP/arcgis-pro-linux-wine
cd arcgis-pro-linux-wine
rustup target add x86_64-pc-windows-msvc
(cd present && cargo build --release)
(cd repaint && cargo build --release)
(cd shell && cargo build --release)
install -Dm755 shell/target/release/arcgis-shell ~/.local/bin/arcgis-shell
arcgis-shell setup
```

- [`shell/`](shell): the launcher and setup
- [`present/`](present): Vulkan layer for frames and pop-up windows
- [`repaint/`](repaint): small Windows helper for the black interface
- [`tools/`](tools): the tests behind the study
- [Stability study](docs/stability-study.md) and [report for Wine's developers](docs/wine-report.md)

## License

AGPL-3.0-or-later. ArcGIS and Esri are trademarks of Esri, used here only to
say what this works with.
