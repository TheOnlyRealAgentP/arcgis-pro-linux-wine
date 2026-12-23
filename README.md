# ArcGIS Pro on Linux (Wine, no virtual machine)

Run **Esri ArcGIS Pro 3.8** on Linux with Wine, DXVK and vkd3d-proton: no
virtual machine, no dual boot, and no changes to ArcGIS Pro itself. This repo
has a launcher plus fixes for the problems that make ArcGIS Pro look broken
under Wine:

| Problem | Fix |
|---|---|
| Window or map shows out-of-date or blank content | [`present/`](present): Vulkan layer that waits for each frame to arrive |
| Maps stuck under 60 fps on any screen | The same layer plus unsynced frame delivery: 57 fps became 179 to 332 fps |
| Ribbon and panels turn black when a map opens | [`repaint/`](repaint): small helper that keeps Wine from blanking the window |
| Sign-in window crashes ("GPU process isn't usable") | `arcgis-shell repair` |
| Crashes with "device lost" on NVIDIA laptops | The launcher draws on Intel graphics by default |

The frame fixes are not specific to ArcGIS. They may help other programs under
Wine that show the previous frame until something else redraws, or that stay at
about 57 fps under Xwayland.

> Unofficial. Not affiliated with or supported by Esri. This repo contains no
> Esri software: you need your own ArcGIS Pro installer and license. Back up
> your projects, and see [what has not been tested](docs/stability-study.md#not-tested).

## Tested on

One laptop with Intel graphics and an NVIDIA RTX 4060: Nobara 44 (Fedora based),
GNOME on Wayland, Wine 11.21 Staging, DXVK 3.2.1, vkd3d-proton 3.2.0, NVIDIA
driver 595.112.07, ArcGIS Pro 3.8.0. Other distributions should work but have
not been tried.

## Set up

You need Rust, Wine 11 or newer, winetricks and 7-Zip.

1. Build. The launcher embeds the other two, so build it last.

   ```bash
   git clone https://github.com/TheOnlyRealAgentP/arcgis-pro-linux-wine
   cd arcgis-pro-linux-wine
   rustup target add x86_64-pc-windows-msvc
   (cd present && cargo build --release)
   (cd repaint && cargo build --release)
   (cd shell && cargo build --release)
   install -Dm755 shell/target/release/arcgis-shell ~/.local/bin/arcgis-shell
   ```

2. Create the Windows environment in `~/arcgis-native/prefix-3.8`.

   ```bash
   export WINEPREFIX=~/arcgis-native/prefix-3.8 WINEDLLOVERRIDES=winemenubuilder.exe=d
   winetricks -q win11 vcrun2022 dotnetdesktop8 dotnetdesktop10 corefonts d3dcompiler_47 dxvk vkd3d
   arcgis-shell exec /path/to/MicrosoftEdgeWebView2RuntimeInstallerX64.exe /silent /install
   arcgis-shell repair
   ```

3. Install ArcGIS Pro. Download the installer from ArcGIS Online
   (My settings > Licenses), unpack it with `7z x`, then:

   ```bash
   arcgis-shell install /path/to/ArcGISPro/ArcGISPro.msi
   ```

4. `arcgis-shell doctor` checks everything. `arcgis-shell run` starts it.

`tools/extract-icon.py ArcGISPro.exe out.ico` extracts the program's icon for a
menu entry. Use `StartupWMClass=arcgispro.exe`.

## Everyday commands

| Command | What it does |
|---|---|
| `arcgis-shell run [project]` | Start ArcGIS Pro |
| `arcgis-shell stop` | Force everything closed; unsaved work is lost |
| `arcgis-shell doctor` | Check the installation |
| `ARCGIS_GPU=nvidia arcgis-shell run` | Use the NVIDIA card (less stable) |
| `ARCGIS_NO_LAYER=1 arcgis-shell run` | Run without the frame fixes, to compare |
| `VKD3D_FRAME_RATE=60 arcgis-shell run` | Limit map frame rate, to save battery |

Logs are in `~/arcgis-native/logs`. See [the stability study](docs/stability-study.md)
and [the Wine report](docs/wine-report.md).

## License

AGPL-3.0-or-later. ArcGIS and Esri are trademarks of Esri, used here only to
say what this works with.
