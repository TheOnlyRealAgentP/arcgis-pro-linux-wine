//! One-command setup: builds the Windows environment, runs Esri's installer
//! and adds ArcGIS Pro to the applications menu. Safe to run again: finished
//! steps are skipped, so it continues where it stopped.
use crate::{health, held, place, prefix, repair, root, tool, wine, PRO};
use std::{
    env,
    fs::{self, File},
    io::{BufRead, BufReader, IsTerminal, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

type Res<T = ()> = Result<T, String>;

/// A file to download, with its SHA-256 or SHA-512 so nothing else is ever installed.
struct Item { name: &'static str, url: &'static str, sha: &'static str, mb: u32 }

// The versions this was tested with, from their own publishers.
const WINE: Item = Item { name: "wine-11.21-staging-amd64-wow64.tar.xz", mb: 95,
    url: "https://github.com/Kron4ek/Wine-Builds/releases/download/11.21/wine-11.21-staging-amd64-wow64.tar.xz",
    sha: "a70a9691c42e35f32bab8a8a2deb8f0321aa3081b393c73575727ca76fa503ab" };
const VCREDIST: Item = Item { name: "vc_redist.x64.exe", mb: 24,
    url: "https://download.visualstudio.microsoft.com/download/pr/ced55bd0-7b56-4221-832d-ba87f2f40e8c/CC0FF0EB1DC3F5188AE6300FAEF32BF5BEEBA4BDD6E8E445A9184072096B713B/VC_redist.x64.exe",
    sha: "cc0ff0eb1dc3f5188ae6300faef32bf5beeba4bdd6e8e445a9184072096b713b" };
/// Stands in for the .NET Framework that Windows itself comes with.
const MONO: Item = Item { name: "wine-mono-11.3.0-x86.msi", mb: 80,
    url: "https://github.com/wine-mono/wine-mono/releases/download/wine-mono-11.3.0/wine-mono-11.3.0-x86.msi",
    sha: "df2dfc1665c2511882e7cabd56eafd0c0a3d94e5a7e86f969277f6c189d418d3" };
const DOTNET8: Item = Item { name: "windowsdesktop-runtime-8.0.34-win-x64.exe", mb: 56,
    url: "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/8.0.34/windowsdesktop-runtime-8.0.34-win-x64.exe",
    sha: "e5d9049668425fdf88029005b33b563cd4793d5afc6841c9b9e1622119a06466536a60cb09708e0b6d58457c1c0c49ac415decba47ec7a06ebdf828aff903f62" };
const DOTNET10: Item = Item { name: "windowsdesktop-runtime-10.0.16-win-x64.exe", mb: 57,
    url: "https://builds.dotnet.microsoft.com/dotnet/WindowsDesktop/10.0.16/windowsdesktop-runtime-10.0.16-win-x64.exe",
    sha: "1e4789b5cae57483bf4f2f1e8fe7580e0fec466fb440eefd39230765b2eed77f32bcbe661ca3bc68450446ffb082798c3e628a0388f53096a738a464bf13d58d" };
const DXVK: Item = Item { name: "dxvk-3.2.1.tar.gz", mb: 18,
    url: "https://github.com/doitsujin/dxvk/releases/download/v3.2.1/dxvk-3.2.1.tar.gz",
    sha: "18798917339c189a6b310f7f72a52fb85bbffc3b2c947b7934b5d271e522405c" };
const VKD3D: Item = Item { name: "vkd3d-proton-3.2.tar.zst", mb: 5,
    url: "https://github.com/HansKristian-Work/vkd3d-proton/releases/download/v3.2/vkd3d-proton-3.2.tar.zst",
    sha: "48c7bec7ce0846d045d97998a66a9d1a34bc7643ef6dae75a3cb81e810d08d9b" };
const SHADERS64: Item = Item { name: "d3dcompiler_47.dll", mb: 4,
    url: "https://raw.githubusercontent.com/mozilla/fxc2/master/dll/d3dcompiler_47.dll",
    sha: "4432bbd1a390874f3f0a503d45cc48d346abc3a8c0213c289f4b615bf0ee84f3" };
const SHADERS32: Item = Item { name: "d3dcompiler_47_32.dll", mb: 4,
    url: "https://raw.githubusercontent.com/mozilla/fxc2/master/dll/d3dcompiler_47_32.dll",
    sha: "2ad0d4987fc4624566b190e747c9d95038443956ed816abfd1e2d389b5ec0851" };
/// Microsoft replaces this file regularly, so it has no fixed checksum.
const WEBVIEW: Item = Item { name: "MicrosoftEdgeWebView2RuntimeInstallerX64.exe", mb: 282,
    url: "https://go.microsoft.com/fwlink/p/?LinkId=2124701", sha: "" };
/// Microsoft's free core web fonts: archive, checksum, and what it holds.
const FONTS: [(&str, &str, &[(&str, &str)]); 11] = [
    ("andale32.exe", "0524fe42951adc3a7eb870e32f0920313c71f170c859b5f770d82b4ee111e970",
        &[("AndaleMo.TTF", "Andale Mono")]),
    ("arial32.exe", "85297a4d146e9c87ac6f74822734bdee5f4b2a722d7eaa584b7f2cbf76f478f6",
        &[("Arial.TTF", "Arial"), ("Arialbd.TTF", "Arial Bold"), ("Arialbi.TTF", "Arial Bold Italic"), ("Ariali.TTF", "Arial Italic")]),
    ("arialb32.exe", "a425f0ffb6a1a5ede5b979ed6177f4f4f4fdef6ae7c302a7b7720ef332fec0a8",
        &[("AriBlk.TTF", "Arial Black")]),
    ("comic32.exe", "9c6df3feefde26d4e41d4a4fe5db2a89f9123a772594d7f59afd062625cd204e",
        &[("Comic.TTF", "Comic Sans MS"), ("Comicbd.TTF", "Comic Sans MS Bold")]),
    ("courie32.exe", "bb511d861655dde879ae552eb86b134d6fae67cb58502e6ff73ec5d9151f3384",
        &[("cour.ttf", "Courier New"), ("courbd.ttf", "Courier New Bold"), ("courbi.ttf", "Courier New Bold Italic"), ("couri.ttf", "Courier New Italic")]),
    ("georgi32.exe", "2c2c7dcda6606ea5cf08918fb7cd3f3359e9e84338dc690013f20cd42e930301",
        &[("Georgia.TTF", "Georgia"), ("Georgiab.TTF", "Georgia Bold"), ("Georgiai.TTF", "Georgia Italic"), ("Georgiaz.TTF", "Georgia Bold Italic")]),
    ("impact32.exe", "6061ef3b7401d9642f5dfdb5f2b376aa14663f6275e60a51207ad4facf2fccfb",
        &[("Impact.TTF", "Impact")]),
    ("times32.exe", "db56595ec6ef5d3de5c24994f001f03b2a13e37cee27bc25c58f6f43e8f807ab",
        &[("Times.TTF", "Times New Roman"), ("Timesbd.TTF", "Times New Roman Bold"), ("Timesbi.TTF", "Times New Roman Bold Italic"), ("Timesi.TTF", "Times New Roman Italic")]),
    ("trebuc32.exe", "5a690d9bb8510be1b8b4fe49f1f2319651fe51bbe54775ddddd8ef0bd07fdac9",
        &[("Trebucbd.ttf", "Trebuchet MS Bold"), ("trebuc.ttf", "Trebuchet MS"), ("trebucbi.ttf", "Trebuchet MS Bold Italic"), ("trebucit.ttf", "Trebuchet MS Italic")]),
    ("verdan32.exe", "c1cb61255e363166794e47664e2f21af8e3a26cb6346eb8d2ae2fa85dd5aad96",
        &[("Verdana.TTF", "Verdana"), ("Verdanab.TTF", "Verdana Bold"), ("Verdanai.TTF", "Verdana Italic"), ("Verdanaz.TTF", "Verdana Bold Italic")]),
    ("webdin32.exe", "64595b5abc1080fba8610c5c34fab5863408e806aafe84653ca8575bed17d75a",
        &[("Webdings.TTF", "Webdings")]),
];
/// Esri asks for 32 GB. It is about 13 GB installed, and unpacking needs 8 more.
const SPACE_GB: u64 = 32;
const STEPS: u8 = 7;

fn work() -> PathBuf { root().join("setup") }
fn system() -> PathBuf { prefix().join("drive_c/windows/system32") }
fn step(n: u8, text: &str) { say!("\n[{n}/{STEPS}] {text}"); }

/// Runs a Linux command; its output only shows up if it fails.
fn sh(program: &str, args: &[&str]) -> Res {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() { return Ok(()); }
    let text = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(format!("{program} failed: {}", if text.is_empty() { out.status.to_string() } else { text }))
}

fn path_str(p: &Path) -> Res<&str> { p.to_str().ok_or_else(|| format!("{} has unusual characters in its name", p.display())) }

fn good(path: &Path, sha: &str) -> bool {
    path.is_file() && (sha.is_empty() || Command::new(if sha.len() == 128 { "sha512sum" } else { "sha256sum" }).arg(path).output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim_start_matches('\\').starts_with(sha)))
}

/// Downloads a file unless a good copy is already there. Continues a partial one.
fn fetch_from(name: &str, url: &str, sha: &str, mb: u32) -> Res<PathBuf> {
    let to = work().join(name);
    if good(&to, sha) { return Ok(to); }
    say!("      downloading {name} ({mb} MB)");
    let part = work().join(format!("{name}.part"));
    let bar = if std::io::stderr().is_terminal() && mb > 9 { "--progress-bar" } else { "-sS" };
    for _ in 0..2 {
        let ok = Command::new("curl").args(["-fL", bar, "--proto-redir", "=https", "--retry", "4", "--retry-delay", "3", "--connect-timeout", "20", "-C", "-", "-o"])
            .arg(&part).arg(url).status().map_err(|e| format!("curl: {e}"))?.success();
        if ok && good(&part, sha) {
            fs::rename(&part, &to).map_err(|e| e.to_string())?;
            return Ok(to);
        }
        // Wrong or broken: start this file again from nothing.
        let wrong = ok;
        let _ = fs::remove_file(&part);
        if wrong && sha.is_empty() { break; }
    }
    Err(format!("could not download {name}, or it was not the file expected.\nCheck the internet connection and run the setup again. It came from:\n  {url}"))
}
fn fetch(i: &Item) -> Res<PathBuf> { fetch_from(i.name, i.url, i.sha, i.mb) }

/// Unpacks an archive into an empty folder in the work area.
fn unpack(archive: &Path, to: &str) -> Res<PathBuf> {
    let dir = work().join(to);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (a, d) = (path_str(archive)?, path_str(&dir)?);
    if a.ends_with(".zst") { sh("tar", &["--zstd", "-xf", a, "-C", d])?; }
    else if a.contains(".tar.") { sh("tar", &["-xf", a, "-C", d])?; }
    else { sh("7z", &["x", "-y", &format!("-o{d}"), a])?; }
    Ok(dir)
}

/// Runs a Windows program quietly, with its messages in setup/setup.log.
/// Installers use many exit codes for success, so callers check the result.
fn windows(args: &[&str]) -> Res {
    let log = File::options().create(true).append(true).open(work().join("setup.log")).map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    limited(tool("wine").args(args).env("WINEDEBUG", "fixme-all").stdout(log).stderr(err), 20)
}

/// Runs a Wine program, but not forever, so a problem never looks like waiting.
fn limited(c: &mut Command, minutes: u64) -> Res {
    let mut child = c.stdin(Stdio::null()).spawn().map_err(|e| format!("could not start Wine: {e}"))?;
    let start = Instant::now();
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if start.elapsed() > Duration::from_secs(minutes * 60) {
            let _ = tool("wineserver").arg("-k").status();
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("a step did not finish within {minutes} minutes. Restart the computer and run the setup again.\nThe logs are in {}", work().display()));
        }
        sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn set(key: &str, name: &str, value: &str) -> Res { windows(&["reg", "add", key, "/v", name, "/d", value, "/f"]) }

fn has_dir(path: &str, starts: &str) -> bool {
    fs::read_dir(prefix().join("drive_c").join(path)).is_ok_and(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with(starts)))
}
fn has_dotnet(major: &str) -> bool { has_dir("Program Files/dotnet/shared/Microsoft.WindowsDesktop.App", major) }
fn has_webview() -> bool { has_dir("Program Files (x86)/Microsoft/EdgeWebView/Application", "1") }

fn ask(question: &str) -> Option<String> {
    let mut out = std::io::stdout();
    let _ = write!(out, "{question} ");
    let _ = out.flush();
    let mut line = String::new();
    BufReader::new(File::open("/dev/tty").ok()?).read_line(&mut line).ok()?;
    let line = line.trim().trim_matches(['\'', '"']).to_string();
    (!line.is_empty()).then_some(line)
}

/// Things that would make the setup fail later, checked before it starts.
fn check() -> Res {
    if unsafe { geteuid() } == 0 { return Err("run this as your normal user, without sudo".into()); }
    let missing: Vec<_> = ["curl", "tar", "xz", "zstd", "7z", "sha256sum"].into_iter()
        .filter(|c| !env::split_paths(&env::var_os("PATH").unwrap_or_default()).any(|d| d.join(c).is_file())).collect();
    if !missing.is_empty() { return Err(format!("these programs are missing: {}. Install them, or use install.sh, which does it for you", missing.join(", "))); }
    if env::var_os("DISPLAY").is_none() { return Err("no screen found. Run this in a normal desktop session, with Xwayland if it uses Wayland".into()); }
    let vulkan = ["/usr/share/vulkan/icd.d", "/etc/vulkan/icd.d", "/usr/local/share/vulkan/icd.d"].iter()
        .any(|d| fs::read_dir(d).is_ok_and(|mut d| d.next().is_some()));
    if !vulkan { return Err("no Vulkan graphics driver found. Install your card's driver (Mesa's Vulkan driver for Intel and AMD) first".into()); }
    if let Some(gb) = health::free_gb(&root()).filter(|&gb| gb < SPACE_GB) {
        return Err(format!("ArcGIS Pro needs about {SPACE_GB} GB of free space while installing, and there are {gb} GB"));
    }
    Ok(())
}
extern "C" { fn geteuid() -> u32; }

/// Is this something the setup can install ArcGIS Pro from?
fn usable(p: &Path) -> bool {
    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    p.is_file() && name.starts_with("arcgispro") && (name.ends_with(".exe") || name.ends_with(".msi"))
}

/// The installer the user named, the newest in Downloads, or one they pick.
fn find_installer(given: Option<&String>) -> Res<PathBuf> {
    if let Some(g) = given {
        let p = fs::canonicalize(g).map_err(|e| format!("{g}: {e}"))?;
        return if usable(&p) { Ok(p) } else { Err(format!("{} is not the ArcGIS Pro installer (ArcGISPro_….exe or ArcGISPro.msi). If you have a .zip, unpack it first", p.display())) };
    }
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let downloads = Command::new("xdg-user-dir").arg("DOWNLOAD").output().ok()
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim())).filter(|p| p.is_dir() && *p != home).unwrap_or(home.join("Downloads"));
    let mut found: Vec<_> = fs::read_dir(&downloads).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| usable(p))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).collect();
    found.sort();
    if let Some((_, p)) = found.pop() {
        say!("Found {}", p.display());
        return Ok(p);
    }
    say!("Choose the ArcGIS Pro installer you downloaded from your ArcGIS account\n(My settings > Licenses, or My Esri). Its name looks like ArcGISPro_38_123456.exe.");
    let start = format!("{}/", downloads.display());
    let title = "Choose the ArcGIS Pro installer";
    for (program, args) in [
        ("zenity", vec!["--file-selection".into(), format!("--title={title}"), format!("--filename={start}"), "--file-filter=ArcGIS Pro installer | *.exe *.msi *.EXE *.MSI".into()]),
        ("kdialog", vec!["--title".into(), title.into(), "--getopenfilename".into(), start.clone(), "*.exe *.msi".into()]),
    ] {
        let Ok(out) = Command::new(program).args(&args).stderr(Stdio::null()).output() else { continue };
        let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if picked.is_empty() { break; }
        return find_installer(Some(&picked));
    }
    let typed = ask("Drag the installer into this window and press Enter:").ok_or("no installer chosen. Download it from your ArcGIS account, then run the setup again")?;
    find_installer(Some(&typed))
}

/// Only the user can accept Esri's agreement, so ask instead of assuming.
fn accept_agreement() -> Res {
    say!("\nArcGIS Pro is Esri's software, under Esri's license agreement:\n  https://www.esri.com/en-us/legal/terms/full-master-agreement");
    match ask("Have you read it, and do you accept it? Type yes to continue:") {
        Some(a) if a.eq_ignore_ascii_case("yes") => Ok(()),
        _ => Err("nothing was installed, because Esri's agreement was not accepted".into()),
    }
}

fn install_wine() -> Res {
    if root().join("wine/bin/wine").is_file() { return Ok(()); }
    let dir = unpack(&fetch(&WINE)?, "wine-new")?;
    let inner = fs::read_dir(&dir).ok().and_then(|mut d| d.next()).and_then(Result::ok).ok_or("the Wine archive was empty")?.path();
    fs::rename(inner, root().join("wine")).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(dir);
    match health::wine_version() {
        Some(v) => { say!("      {v} works here"); Ok(()) }
        None => { let _ = fs::remove_dir_all(root().join("wine")); Err("Wine does not run on this system. It needs a 64-bit Linux with glibc 2.35 or newer".into()) }
    }
}

fn create_environment() -> Res {
    // A marker, because the files alone could be from an interrupted try.
    let done = work().join("environment-ready");
    if !done.is_file() {
        // Skip Wine's offers to install its own .NET and browser.
        let log = File::create(work().join("wineboot.log")).map_err(|e| e.to_string())?;
        limited(tool("wine").args(["wineboot", "-u"]).env("WINEDLLOVERRIDES", "winemenubuilder.exe=d;mscoree=d;mshtml=d")
            .stdout(Stdio::null()).stderr(log), 5)?;
        limited(tool("wineserver").arg("-w"), 5)?;
        if !system().join("kernel32.dll").is_file() { return Err(format!("Wine could not create the environment; see {}", work().join("wineboot.log").display())); }
        fs::write(&done, "").map_err(|e| e.to_string())?;
    }
    windows(&["winecfg", "-v", "win11"])
}

fn install_runtimes() -> Res {
    if !prefix().join("drive_c/windows/mono/mono-2.0").is_dir() {
        windows(&["msiexec", "/i", path_str(&fetch(&MONO)?)?, "/qn"])?;
    }
    if !system().join("vcruntime140_1.dll").is_file() || health::has_dll("vcruntime140.dll", "Wine builtin DLL") {
        windows(&[path_str(&fetch(&VCREDIST)?)?, "/install", "/quiet", "/norestart"])?;
        for dll in ["concrt140", "msvcp140", "msvcp140_1", "msvcp140_2", "msvcp140_atomic_wait", "msvcp140_codecvt_ids", "vcruntime140", "vcruntime140_1", "vcamp140", "vccorlib140", "vcomp140"] {
            set(DLLS, &format!("*{dll}"), "native,builtin")?;
        }
    }
    for (major, item) in [("8.", &DOTNET8), ("10.", &DOTNET10)] {
        if has_dotnet(major) { continue; }
        windows(&[path_str(&fetch(item)?)?, "/install", "/quiet", "/norestart"])?;
        if !has_dotnet(major) { return Err(format!("Microsoft's .NET {} did not install; see {}", major.trim_end_matches('.'), work().join("setup.log").display())); }
    }
    Ok(())
}
const DLLS: &str = r"HKCU\Software\Wine\DllOverrides";

fn install_graphics() -> Res {
    let wow = prefix().join("drive_c/windows/syswow64");
    let copy = |from: PathBuf, to: PathBuf| fs::read(&from).map_err(|e| format!("{}: {e}", from.display())).and_then(|b| place(&to, &b));
    if !health::has_dll("d3d9.dll", "dxvk") || !health::has_dll("dxgi.dll", "dxvk") {
        let dir = unpack(&fetch(&DXVK)?, "dxvk")?.join("dxvk-3.2.1");
        for dll in ["dxgi", "d3d8", "d3d9", "d3d10core", "d3d11"] {
            copy(dir.join(format!("x64/{dll}.dll")), system().join(format!("{dll}.dll")))?;
            copy(dir.join(format!("x32/{dll}.dll")), wow.join(format!("{dll}.dll")))?;
            set(DLLS, &format!("*{dll}"), "native")?;
        }
    }
    if !health::has_dll("d3d12core.dll", "vkd3d-proton") {
        let dir = unpack(&fetch(&VKD3D)?, "vkd3d")?.join("vkd3d-proton-3.2");
        for dll in ["d3d12", "d3d12core"] {
            copy(dir.join(format!("x64/{dll}.dll")), system().join(format!("{dll}.dll")))?;
            copy(dir.join(format!("x86/{dll}.dll")), wow.join(format!("{dll}.dll")))?;
            set(DLLS, &format!("*{dll}"), "native")?;
        }
    }
    copy(fetch(&SHADERS64)?, system().join("d3dcompiler_47.dll"))?;
    copy(fetch(&SHADERS32)?, wow.join("d3dcompiler_47.dll"))?;
    set(DLLS, "*d3dcompiler_47", "native")
}

fn install_fonts() -> Res {
    let fonts = prefix().join("drive_c/windows/Fonts");
    for (archive, sha, files) in FONTS {
        if files.iter().all(|(f, _)| fonts.join(f.to_lowercase()).is_file()) { continue; }
        let got = fetch_from(archive, &format!("https://github.com/pushcx/corefonts/raw/master/{archive}"), sha, 1)?;
        let dir = unpack(&got, "font")?;
        let all: Vec<_> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        for (file, title) in files {
            let from = all.iter().find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(file))).ok_or_else(|| format!("{archive} has no {file}"))?;
            let name = file.to_lowercase();
            place(&fonts.join(&name), &fs::read(from).map_err(|e| e.to_string())?)?;
            set(r"HKLM\Software\Microsoft\Windows NT\CurrentVersion\Fonts", &format!("{title} (TrueType)"), &name)?;
        }
    }
    Ok(())
}

fn install_webview() -> Res {
    if !has_webview() {
        windows(&[path_str(&fetch(&WEBVIEW)?)?, "/silent", "/install"])?;
        if !has_webview() { return Err(format!("Microsoft's WebView2, needed to sign in, did not install; see {}", work().join("setup.log").display())); }
    }
    if repair()? { Ok(()) } else { Err("could not apply the sign-in window fix".into()) }
}

fn find_msi(dir: &Path) -> Option<PathBuf> {
    let all: Vec<_> = fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    all.iter().find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("ArcGISPro.msi"))).cloned()
        .or_else(|| all.iter().filter(|p| p.is_dir()).find_map(|p| find_msi(p)))
}

fn install_arcgis(installer: &Path) -> Res {
    let ready = work().join("arcgis-ready");
    if ready.is_file() { return Ok(()); }
    let msi = if installer.extension().is_some_and(|e| e.eq_ignore_ascii_case("msi")) { installer.to_path_buf() } else {
        let done = work().join("arcgis").join("unpacked");
        let name = installer.to_string_lossy().into_owned();
        if fs::read_to_string(&done).ok().as_ref() != Some(&name) {
            say!("      unpacking the installer (1 to 3 minutes)");
            unpack(installer, "arcgis")?;
            fs::write(&done, name).map_err(|e| e.to_string())?;
        }
        find_msi(&work().join("arcgis")).ok_or("ArcGISPro.msi was not found in that installer")?
    };
    say!("      installing (5 to 15 minutes, with a small progress window)");
    // Esri's documented command for a quiet install. The normal window works
    // too, but stays black for a minute while it adds up file sizes.
    let args = ["msiexec", "/i", path_str(&msi)?, "ALLUSERS=1", r"INSTALLDIR=C:\Program Files\ArcGIS\Pro", "ACCEPTEULA=YES", "/qb"];
    let mut code = None;
    held(|| wine("install", &args.map(String::from), msi.parent()).inspect(|s| code = s.code()))?;
    // Windows Installer's "done, but restart Windows" is 3010, of which Linux
    // keeps the last byte. There is nothing to restart here.
    if matches!(code, Some(0) | Some(194)) && prefix().join(PRO).is_file() { return fs::write(ready, "").map_err(|e| e.to_string()); }
    Err("Esri's installer did not finish. Run the setup again: it continues from here. The log named above has the details".into())
}

/// Adds ArcGIS Pro to the applications menu, with its own icon, and lets the
/// file manager open project files with it.
pub fn menu() -> Res {
    let data = env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    fs::create_dir_all(work()).map_err(|e| e.to_string())?;
    let icon = data.join("icons/hicolor/256x256/apps/arcgis-pro.png");
    if !icon.is_file() {
        let dir = work().join("icon");
        let _ = fs::remove_dir_all(&dir);
        let _ = sh("7z", &["e", "-y", &format!("-o{}", dir.display()), path_str(&prefix().join(PRO))?, ".rsrc/ICON/*"]);
        // The large icon is stored as a PNG file.
        let png = fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| fs::read(e.path()).ok())
            .filter_map(|b| b.windows(8).take(64).position(|w| w == b"\x89PNG\r\n\x1a\n").map(|at| b[at..].to_vec())).max_by_key(Vec::len);
        if let Some(png) = png {
            fs::create_dir_all(icon.parent().unwrap()).map_err(|e| e.to_string())?;
            place(&icon, &png)?;
        }
        // Ours, and the folder around it only goes if nothing else is in it.
        let _ = fs::remove_dir_all(&dir);
    }
    let _ = fs::remove_dir(work());
    let me = env::current_exe().map_err(|e| e.to_string())?;
    let entry = format!("[Desktop Entry]\nType=Application\nName=ArcGIS Pro\nComment=Maps, 3D scenes and spatial analysis\nExec=\"{}\" run %f\nIcon=arcgis-pro\n\
        Categories=Education;Geography;\nMimeType=application/x-arcgis-pro-project;\nStartupWMClass=arcgispro.exe\n", me.display());
    let kind = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n  \
        <mime-type type=\"application/x-arcgis-pro-project\">\n    <comment>ArcGIS Pro project</comment>\n    <glob pattern=\"*.aprx\"/>\n  </mime-type>\n</mime-info>\n";
    let (apps, mime) = (data.join("applications"), data.join("mime"));
    fs::create_dir_all(&apps).and_then(|()| fs::create_dir_all(mime.join("packages"))).map_err(|e| e.to_string())?;
    let file = apps.join("arcgis-pro.desktop");
    place(&file, entry.as_bytes())?;
    let _ = fs::set_permissions(&file, fs::Permissions::from_mode(0o755));
    place(&mime.join("packages/arcgis-pro.xml"), kind.as_bytes())?;
    let _ = sh("update-mime-database", &[&mime.to_string_lossy()]);
    let _ = sh("update-desktop-database", &[&apps.to_string_lossy()]);
    let _ = sh("gtk-update-icon-cache", &["-qtf", &data.join("icons/hicolor").to_string_lossy()]);
    Ok(())
}

pub fn setup(args: &[String]) -> Res<bool> {
    let unfinished = work().join("unfinished");
    if prefix().join(PRO).is_file() && !unfinished.exists() {
        say!("ArcGIS Pro is already installed. Checking it and refreshing the menu entry.");
        menu()?;
        return Ok(crate::doctor());
    }
    fs::create_dir_all(work()).map_err(|e| format!("{}: {e}", work().display()))?;
    let prepare = args.first().is_some_and(|a| a == "--no-arcgis");
    check()?;
    say!("This sets up ArcGIS Pro in {}.\nIt downloads about 650 MB from Microsoft and GitHub, then runs the\nEsri installer you downloaded. You need your own ArcGIS account and license.\n", root().display());
    let installer = if prepare { None } else { Some(find_installer(args.first())?) };
    if installer.is_some() { accept_agreement()?; }
    say!("\nThat was the last question. The rest takes 15 to 40 minutes and runs by itself.");
    fs::write(&unfinished, "").map_err(|e| e.to_string())?;
    step(1, "Wine");
    install_wine()?;
    let lock = health::hold()?;
    step(2, "Windows environment");
    create_environment()?;
    step(3, "Microsoft .NET and Visual C++ (2 to 4 minutes)");
    install_runtimes()?;
    step(4, "Graphics and fonts");
    install_graphics()?;
    install_fonts()?;
    step(5, "Sign-in window (1 to 3 minutes)");
    install_webview()?;
    health::tidy(lock);
    let Some(installer) = installer else {
        say!("\nEverything except ArcGIS Pro is ready. Install it with: arcgis-shell setup");
        return Ok(true);
    };
    step(6, "ArcGIS Pro");
    install_arcgis(&installer)?;
    step(7, "Applications menu");
    menu()?;
    // Everything in here was downloaded or unpacked by this setup.
    let _ = fs::remove_dir_all(work());
    let _ = health::snapshot("setup");
    say!("");
    let ok = crate::doctor();
    say!("\nDone. Open \"ArcGIS Pro\" from your applications menu and sign in with your\nArcGIS account. If the menu does not show it yet, log out and in once.");
    Ok(ok)
}
