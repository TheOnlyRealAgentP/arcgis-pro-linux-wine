//! Runs ArcGIS Pro on Linux inside its own Wine prefix.
use std::{
    env,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{exit, Command, ExitCode, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

/// Windows environment for this ArcGIS Pro release, so older ones can stay.
const PREFIX: &str = "prefix-3.8";
const PRO: &str = "drive_c/Program Files/ArcGIS/Pro/bin/ArcGISPro.exe";
// The embedded browser (used for sign-in) needs CreateSwapChainForComposition,
// which DXVK lacks. Give only the browser Wine's own graphics DLLs.
const BROWSER_KEY: &str = r"HKCU\Software\Wine\AppDefaults\msedgewebview2.exe\DllOverrides";
const BROWSER_DLLS: [&str; 4] = ["dxgi", "d3d11", "d3d10core", "d3d9"];

/// Keeps Wine from blanking ArcGIS Pro's interface; see ../repaint.
const REPAINT: &[u8] = include_bytes!(
    "../../repaint/target/x86_64-pc-windows-msvc/release/arcgis-repaint.exe"
);

/// Makes Wine copy each frame after it has arrived, not before; see ../present.
const PRESENT: &[u8] = include_bytes!("../../present/target/release/libarcgis_present.so");
const PRESENT_NAME: &str = "VK_LAYER_ARCGIS_present_wait";

const USAGE: &str = "usage: arcgis-shell <command>
  doctor            check that everything needed is present
  install <file>    run the ArcGIS Pro installer (.exe or .msi)
  run [args...]     start ArcGIS Pro
  exec <exe> [...]  run another Windows program in the same environment
  repair            reapply the sign-in window fix
  stop              shut down every program in this environment
Set ARCGIS_DEBUG=1 for detailed Wine logs.
Set ARCGIS_GPU=nvidia to draw on the NVIDIA card (less stable).
Set ARCGIS_NO_LAYER=1 to run without the late-frame fix.";

fn root() -> PathBuf {
    env::var_os("ARCGIS_HOME").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env::var_os("HOME").expect("HOME is not set")).join("arcgis-native")
    })
}

fn tool(program: &str) -> Command {
    let debug = env::var_os("ARCGIS_DEBUG").is_some();
    let mut c = Command::new(program);
    c.env("WINEPREFIX", root().join(PREFIX))
        .env("WINEDEBUG", if debug { "+seh,+loaddll,err+all" } else { "fixme-all" })
        // Don't let Windows programs take over Linux file associations.
        .env("WINEDLLOVERRIDES", "winemenubuilder.exe=d");
    choose_gpu(&mut c);
    c
}

/// Draws on Intel graphics when present. With the NVIDIA 595 driver, resizing
/// ArcGIS Pro often loses the graphics device. ARCGIS_GPU=nvidia overrides.
fn choose_gpu(c: &mut Command) {
    let want = env::var("ARCGIS_GPU").unwrap_or_default().to_lowercase();
    if want == "nvidia" {
        c.env("DXVK_FILTER_DEVICE_NAME", "NVIDIA")
            .env("VKD3D_FILTER_DEVICE_NAME", "NVIDIA")
            .env("__NV_PRIME_RENDER_OFFLOAD", "1")
            .env("__GLX_VENDOR_LIBRARY_NAME", "nvidia");
    } else if has_intel_gpu() {
        c.env("DXVK_FILTER_DEVICE_NAME", "Intel")
            .env("VKD3D_FILTER_DEVICE_NAME", "Intel")
            .env("__NV_PRIME_RENDER_OFFLOAD", "0")
            .env("__GLX_VENDOR_LIBRARY_NAME", "mesa");
    }
}

fn has_intel_gpu() -> bool {
    fs::read_dir("/sys/class/drm").is_ok_and(|d| {
        d.flatten().any(|e| {
            fs::read_to_string(e.path().join("device/vendor")).is_ok_and(|v| v.trim() == "0x8086")
        })
    })
}

fn wine(label: &str, args: &[String], cwd: Option<&Path>) -> Result<bool, String> {
    let logs = root().join("logs");
    fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let path = logs.join(format!("{label}-{now}.log"));
    let log = File::create(&path).map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    let mut c = tool("wine");
    c.args(args).stdout(log).stderr(err);
    add_present_layer(&mut c)?;
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    println!("log: {}", path.display());
    let status = c.status().map_err(|e| format!("could not start wine: {e}"))?;
    println!("finished: {status}");
    Ok(status.success())
}

/// Writes a file we ship if it is missing or different. Replacing it by rename
/// leaves a copy that is already in use untouched.
fn place(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(path).ok().as_deref() == Some(bytes) {
        return Ok(());
    }
    let temp = path.with_extension(format!("new{}", std::process::id()));
    fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Turns on our Vulkan layer for this command, next to any the user has set.
fn add_present_layer(c: &mut Command) -> Result<(), String> {
    if env::var_os("ARCGIS_NO_LAYER").is_some() {
        return Ok(());
    }
    // Hand frames over at once. Synced ones wait for Xwayland's 17 ms timer,
    // which holds maps under 60 fps on any screen. The desktop still prevents
    // tearing.
    for (name, value) in [
        ("VKD3D_SWAPCHAIN_PRESENT_MODE", "IMMEDIATE"),
        ("DXVK_CONFIG", "d3d9.presentInterval = 0; dxgi.syncInterval = 0"),
    ] {
        if env::var_os(name).is_none() {
            c.env(name, value);
        }
    }
    let dir = root().join("layer");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    place(&dir.join("libarcgis_present.so"), PRESENT)?;
    // A library path starting with ./ is relative to the manifest.
    let manifest = format!(
        r#"{{"file_format_version":"1.2.0","layer":{{"name":"{PRESENT_NAME}","type":"GLOBAL","library_path":"./libarcgis_present.so","api_version":"1.4.341","implementation_version":"1","description":"Waits for presented frames to reach the window"}}}}"#
    );
    place(&dir.join("VkLayer_arcgis_present.json"), manifest.as_bytes())?;
    for (name, ours) in [
        ("VK_ADD_LAYER_PATH", dir.into_os_string()),
        ("VK_INSTANCE_LAYERS", PRESENT_NAME.into()),
    ] {
        let mut value = ours;
        if let Some(old) = env::var_os(name).filter(|v| !v.is_empty()) {
            value.push(":");
            value.push(old);
        }
        c.env(name, value);
    }
    Ok(())
}

/// Starts the repaint helper. It waits for ArcGIS Pro and exits with it.
fn start_repaint() -> Result<(), String> {
    let path = root().join("arcgis-repaint.exe");
    place(&path, REPAINT)?;
    tool("wine").arg(&path).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
        .map(drop).map_err(|e| format!("could not start the repaint helper: {e}"))
}

fn doctor() -> bool {
    let c = root().join(PREFIX).join("drive_c");
    let shared = c.join("Program Files/dotnet/shared/Microsoft.WindowsDesktop.App");
    let has = |major: &str| {
        fs::read_dir(&shared).is_ok_and(|d| {
            d.flatten().any(|e| e.file_name().to_string_lossy().starts_with(major))
        })
    };
    let checks = [
        ("Wine", tool("wine").arg("--version").output().is_ok_and(|o| o.status.success())),
        ("Windows environment", c.join("windows/system32").is_dir()),
        (".NET Desktop 8", has("8.")),
        (".NET Desktop 10", has("10.")),
        ("Visual C++ runtime", c.join("windows/system32/vcruntime140_1.dll").is_file()),
        ("WebView2", c.join("Program Files (x86)/Microsoft/EdgeWebView/Application").is_dir()),
        ("ArcGIS Pro", root().join(PREFIX).join(PRO).is_file()),
    ];
    for (name, ok) in &checks {
        println!("{} {name}", if *ok { "ok     " } else { "MISSING" });
    }
    checks.iter().all(|c| c.1)
}

fn go() -> Result<bool, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("doctor") => Ok(doctor()),
        Some("install") => {
            let file = rest.first().ok_or(USAGE)?;
            let file = fs::canonicalize(file).map_err(|e| format!("{file}: {e}"))?;
            let path = file.to_str().ok_or("path is not valid UTF-8")?.to_string();
            let msi = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("msi"));
            let argv = if msi { vec!["msiexec".into(), "/i".into(), path] } else { vec![path] };
            wine("install", &argv, file.parent())
        }
        Some("run") => {
            let exe = root().join(PREFIX).join(PRO);
            if !exe.is_file() {
                return Err("ArcGIS Pro is not installed yet. Use: arcgis-shell install <file>".into());
            }
            let mut argv = vec![exe.to_string_lossy().into_owned()];
            argv.extend_from_slice(rest);
            start_repaint()?;
            wine("run", &argv, exe.parent())
        }
        Some("repair") => {
            for dll in BROWSER_DLLS {
                let ok = tool("wine")
                    .args(["reg", "add", BROWSER_KEY, "/v", dll, "/d", "builtin", "/f"])
                    .status()
                    .map_err(|e| e.to_string())?
                    .success();
                if !ok {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Some("exec") if !rest.is_empty() => wine("exec", rest, None),
        Some("stop") => tool("wineserver").arg("-k").status()
            .map(|s| s.success()).map_err(|e| e.to_string()),
        _ => {
            eprintln!("{USAGE}");
            exit(2)
        }
    }
}

fn main() -> ExitCode {
    match go() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
