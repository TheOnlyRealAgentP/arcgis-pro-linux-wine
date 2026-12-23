//! Runs ArcGIS Pro on Linux inside its own Wine prefix.

// Unlike `println!`, these don't end the launcher when the terminal is gone.
macro_rules! say { ($($t:tt)*) => {{ use std::io::Write; let _ = writeln!(std::io::stdout(), $($t)*); }} }
macro_rules! warn { ($($t:tt)*) => {{ use std::io::Write; let _ = writeln!(std::io::stderr(), $($t)*); }} }

mod health;
mod setup;
use std::{
    env,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{exit, Command, ExitCode, ExitStatus, Stdio},
    sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc},
    thread::{self, sleep},
    time::Duration,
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
  setup [file]      set up everything and install ArcGIS Pro, in one go
  doctor            check that everything needed is present
  install <file>    run an ArcGIS Pro installer or patch (.exe, .msi, .msp)
  run [project]     start ArcGIS Pro, and open a project if given
  exec <exe> [...]  run another Windows program in the same environment
  repair            reapply the sign-in window fix
  menu              add ArcGIS Pro to the applications menu again
  pin               give ArcGIS Pro its own copy of Wine, safe from updates
  snapshot          keep an instant copy of the installation
  rollback          go back to the newest snapshot
  stop              shut down every program in this environment
Set ARCGIS_DEBUG=1 for detailed Wine logs.
Set ARCGIS_GPU=nvidia to draw on the NVIDIA card (less stable).
Set ARCGIS_NO_LAYER=1 to run without the late-frame fix.";

pub fn root() -> PathBuf {
    env::var_os("ARCGIS_HOME").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env::var_os("HOME").expect("HOME is not set")).join("arcgis-native")
    })
}

pub fn prefix() -> PathBuf {
    root().join(PREFIX)
}

/// A Wine program: from our own copy of Wine if there is one, else the system's.
pub fn tool(program: &str) -> Command {
    let debug = env::var_os("ARCGIS_DEBUG").is_some();
    let own = root().join("wine/bin").join(program);
    let mut c = if own.is_file() { Command::new(own) } else { Command::new(program) };
    c.env("WINEPREFIX", prefix())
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

fn wine(label: &str, args: &[String], cwd: Option<&Path>) -> Result<ExitStatus, String> {
    let logs = root().join("logs");
    fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
    // The process number keeps two starts in the same second apart.
    let path = logs.join(format!("{label}-{}-{}.log", health::stamp(), std::process::id()));
    let log = File::create(&path).map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    let mut c = tool("wine");
    c.args(args).stdout(log).stderr(err);
    add_present_layer(&mut c)?;
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    say!("log: {}", path.display());
    let status = c.status().map_err(|e| format!("could not start wine: {e}"))?;
    say!("finished: {status}");
    Ok(status)
}

/// Writes a file we ship if it is missing or different. Replacing it by rename
/// leaves a copy that is already in use untouched.
fn place(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(path).ok().as_deref() == Some(bytes) {
        return Ok(());
    }
    let temp = path.with_extension(format!("new{}", std::process::id()));
    fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, path)).map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("{}: {e}", path.display())
    })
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

/// Runs the repaint helper until `done`, starting it again if it dies.
fn keep_repainting(done: Arc<AtomicBool>) -> Result<(), String> {
    let path = root().join("arcgis-repaint.exe");
    place(&path, REPAINT)?;
    thread::spawn(move || {
        while !done.load(Relaxed) {
            let child = tool("wine").arg(&path).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
            let Ok(mut child) = child else { return };
            while child.try_wait().is_ok_and(|s| s.is_none()) {
                if done.load(Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                sleep(Duration::from_millis(250));
            }
            sleep(Duration::from_secs(1));
        }
    });
    Ok(())
}

fn run(args: &[String]) -> Result<bool, String> {
    let exe = prefix().join(PRO);
    if !exe.is_file() {
        return Err("ArcGIS Pro is not installed yet. Use: arcgis-shell install <file>".into());
    }
    let held = health::hold()?;
    health::warn_if_offline();
    health::warn_if_disk_low();
    health::trim_logs();
    health::guard_wine_change();
    let mut argv = vec![exe.to_string_lossy().into_owned()];
    argv.extend(args.iter().map(|a| health::windows_path(a)));
    let done = Arc::new(AtomicBool::new(false));
    keep_repainting(done.clone())?;
    let ok = wine("run", &argv, exe.parent());
    done.store(true, Relaxed);
    let stopped = fs::metadata(root().join("stopped")).and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(60)));
    // ArcGIS Pro ends with 1 by choice, such as when sign-in is cancelled.
    let crashed = ok.as_ref().is_ok_and(|s| !matches!(s.code(), Some(0 | 1)));
    if crashed && !stopped {
        health::notify("ArcGIS Pro closed unexpectedly", "Start it again to reopen your project. Details are in ~/arcgis-native/logs.");
    }
    health::tidy(held);
    ok.map(|s| s.success())
}

/// Runs one program, then shuts down what Wine leaves behind.
fn held(work: impl FnOnce() -> Result<ExitStatus, String>) -> Result<bool, String> {
    let lock = health::hold()?;
    let status = work();
    health::tidy(lock);
    status.map(|s| s.success())
}

/// Gives the embedded browser Wine's own graphics DLLs; see BROWSER_KEY.
fn repair() -> Result<bool, String> {
    for dll in BROWSER_DLLS {
        let ok = tool("wine")
            .args(["reg", "add", BROWSER_KEY, "/v", dll, "/d", "builtin", "/f"])
            .stdout(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?
            .success();
        if !ok {
            return Ok(false);
        }
    }
    Ok(true)
}

fn doctor() -> bool {
    let c = prefix().join("drive_c");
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
        ("ArcGIS Pro", prefix().join(PRO).is_file()),
        ("DXVK (interface graphics)", health::has_dll("d3d9.dll", "dxvk") && health::has_dll("dxgi.dll", "dxvk")),
        ("vkd3d-proton (map graphics)", health::has_dll("d3d12core.dll", "vkd3d-proton")),
        ("Screen to draw on", env::var_os("DISPLAY").is_some()),
        ("At least 5 GB of free disk space", health::free_gb(&root()).is_none_or(|gb| gb >= 5)),
        ("Connection to ArcGIS Online", health::online()),
    ];
    for (name, ok) in &checks {
        say!("{} {name}", if *ok { "ok     " } else { "MISSING" });
    }
    let own = root().join("wine/bin/wine").is_file();
    say!("note    using {} ({})", health::wine_version().unwrap_or_else(|| "no Wine".into()),
        if own { "ArcGIS Pro's own copy" } else { "the system's, which updates can change; see \"pin\"" });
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
            let kind = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let argv = match kind.as_str() {
                "msi" => vec!["msiexec".into(), "/i".into(), path],
                "msp" => ["msiexec", "/p", &health::windows_path(&path), "/qb", "/norestart"].map(String::from).to_vec(),
                _ => vec![path],
            };
            if prefix().join(PRO).is_file() {
                match health::snapshot("install") {
                    Ok(_) => say!("kept a snapshot; \"arcgis-shell rollback\" undoes this"),
                    Err(e) => say!("no snapshot: {e}"),
                }
            }
            held(|| wine("install", &argv, file.parent()))
        }
        Some("run") => run(rest),
        Some("pin") => health::pin().map(|()| true),
        Some("snapshot") => health::snapshot("manual").map(|p| { say!("kept {}", p.display()); true }),
        Some("rollback") => health::rollback().map(|()| true),
        Some("setup") => setup::setup(rest),
        Some("menu") => setup::menu().map(|()| true),
        Some("repair") => repair(),
        Some("exec") if !rest.is_empty() => held(|| wine("exec", rest, None)),
        Some("stop") => {
            let _ = fs::write(root().join("stopped"), "");
            tool("wineserver").arg("-k").status().map(|s| s.success()).map_err(|e| e.to_string())
        }
        _ => {
            warn!("{USAGE}");
            exit(2)
        }
    }
}

extern "C" { fn signal(number: i32, handler: usize) -> usize; }

fn main() -> ExitCode {
    // Closing the terminal must not close ArcGIS Pro and lose work. Programs
    // we start inherit this. (SIGHUP is 1, SIG_IGN is 1.)
    unsafe { signal(1, 1); }
    match go() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            // Started from the desktop icon there is no terminal to read.
            if env::args().nth(1).as_deref() == Some("run") {
                health::notify("ArcGIS Pro could not start", &e);
            } else {
                warn!("error: {e}");
            }
            ExitCode::FAILURE
        }
    }
}
