//! Checks and safety nets around a run of ArcGIS Pro.
use crate::{prefix, root, tool};
use std::{
    fs::{self, File},
    net::{TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread::{self, sleep},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SNAPSHOTS_KEPT: usize = 3;
const LOGS_KEPT: usize = 30;
const LOW_DISK_GB: u64 = 5;
/// Background programs Wine leaves behind that hold no work.
const IDLE: [&str; 12] = [
    "services.exe", "winedevice.exe", "svchost.exe", "plugplay.exe", "rpcss.exe", "lsass.exe", "explorer.exe",
    "conhost.exe", "spoolsv.exe", "microsoftedgeupdate.exe", "fnplicensingservice64.exe", "arcgis-repaint.exe",
];

/// Tells the user something on the desktop as well as in the terminal.
pub fn notify(title: &str, text: &str) {
    warn!("{title}: {text}");
    let _ = Command::new("notify-send").args(["-a", "ArcGIS Pro", "-i", "arcgis-pro", title, text])
        .stdout(Stdio::null()).stderr(Stdio::null()).status();
}

pub fn stamp() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// Can ArcGIS Online be reached? Gives up after about 6 seconds.
pub fn online() -> bool {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let ok = ("www.arcgis.com", 443).to_socket_addrs()
            .is_ok_and(|mut all| all.any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok()));
        let _ = send.send(ok);
    });
    receive.recv_timeout(Duration::from_secs(6)).unwrap_or(false)
}

/// ArcGIS Pro checks its license online while starting. On a dead connection
/// it shows only "Initializing" for minutes, so say why.
pub fn warn_if_offline() {
    thread::spawn(|| {
        if online() { return; }
        sleep(Duration::from_secs(3));
        if !online() {
            notify("ArcGIS Online can't be reached", "ArcGIS Pro checks your license online, so it may sit on \
                \"Initializing\" for about 5 minutes or fail to sign in. Check the internet connection first.");
        }
    });
}

pub fn free_gb(path: &Path) -> Option<u64> {
    let out = Command::new("df").args(["--output=avail", "-BM"]).arg(path).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().nth(1)?.trim().trim_end_matches('M').parse::<u64>().ok().map(|mb| mb / 1024)
}

pub fn warn_if_disk_low() {
    if let Some(gb) = free_gb(&root()).filter(|&gb| gb < LOW_DISK_GB) {
        notify("Disk almost full", &format!("Less than {} GB is free. ArcGIS Pro can fail to save projects when the disk fills up.", gb + 1));
    }
}

/// Keeps the newest logs and removes older ones.
pub fn trim_logs() {
    let Ok(dir) = fs::read_dir(root().join("logs")) else { return };
    let mut logs: Vec<_> = dir.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "log"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    logs.sort();
    let extra = logs.len().saturating_sub(LOGS_KEPT);
    for (_, path) in &logs[..extra] { let _ = fs::remove_file(path); }
}

/// Windows programs running in our environment, by file name.
pub fn programs() -> Vec<String> {
    let want = prefix();
    let Ok(all) = fs::read_dir("/proc") else { return vec![] };
    all.flatten().filter_map(|e| {
        let env = fs::read(e.path().join("environ")).ok()?;
        let here = env.split(|&b| b == 0).filter_map(|v| v.strip_prefix(b"WINEPREFIX="))
            .any(|v| Path::new(&*String::from_utf8_lossy(v)) == want);
        if !here { return None; }
        let cmd = fs::read(e.path().join("cmdline")).ok()?;
        let cmd = String::from_utf8_lossy(&cmd).to_lowercase();
        // The command line may hold arguments after the program's path.
        let end = cmd.find(".exe")? + 4;
        cmd[..end].rsplit(['\\', '/']).next().map(str::to_string)
    }).collect()
}

/// Programs that may be doing something, such as an installer.
pub fn busy() -> Vec<String> {
    let mut v: Vec<_> = programs().into_iter().filter(|p| !IDLE.contains(&p.as_str())).collect();
    v.sort();
    v.dedup();
    v
}

/// Held while something runs in the environment. Released by the system even
/// if the launcher is killed.
pub fn hold() -> Result<File, String> {
    let path = root().join("run.lock");
    let f = File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    f.lock_shared().map_err(|e| e.to_string())?;
    Ok(f)
}

/// Shuts down Wine's leftover services once nothing else needs them. An old
/// server left running stops ArcGIS Pro from starting after a Wine update.
pub fn tidy(held: File) {
    drop(held);
    let Ok(f) = File::create(root().join("run.lock")) else { return };
    if f.try_lock().is_err() { return; } // Another ArcGIS Pro is open.
    // Updates install after ArcGIS Pro closes. Never interrupt those.
    for _ in 0..20 {
        if busy().is_empty() {
            let _ = tool("wineserver").arg("-k").status();
            return;
        }
        sleep(Duration::from_millis(500));
    }
}

fn refuse_if_busy() -> Result<(), String> {
    let busy = busy();
    if busy.is_empty() { Ok(()) } else { Err(format!("close ArcGIS Pro first (running: {})", busy.join(", "))) }
}

fn snapshots() -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(root().join("snapshots")).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.retain(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("auto-")));
    v.sort();
    v
}

/// Copies the whole environment. On btrfs and XFS this takes seconds and no
/// space; elsewhere it is refused, because it would need tens of gigabytes.
pub fn snapshot(why: &str) -> Result<PathBuf, String> {
    // A copy taken while programs write to it could be damaged.
    refuse_if_busy()?;
    let dir = root().join("snapshots");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let to = dir.join(format!("auto-{}-{why}", stamp()));
    let part = dir.join(format!("part-{}", std::process::id()));
    let ok = Command::new("cp").args(["-a", "--reflink=always"]).arg(prefix()).arg(&part)
        .stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if !ok {
        let _ = fs::remove_dir_all(&part);
        return Err("this file system can't make instant copies (btrfs and XFS can)".into());
    }
    fs::rename(&part, &to).map_err(|e| e.to_string())?;
    let all = snapshots();
    for old in &all[..all.len().saturating_sub(SNAPSHOTS_KEPT)] { let _ = fs::remove_dir_all(old); }
    Ok(to)
}

/// Puts the newest snapshot back. The current environment is kept beside it.
pub fn rollback() -> Result<(), String> {
    refuse_if_busy()?;
    let last = snapshots().pop().ok_or("there are no snapshots")?;
    let _ = tool("wineserver").arg("-k").status();
    let undone = root().join("snapshots").join(format!("undone-{}", stamp()));
    fs::rename(prefix(), &undone).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(&last, prefix()) {
        fs::rename(&undone, prefix()).map_err(|e| format!("could not undo: {e}"))?;
        return Err(e.to_string());
    }
    say!("restored {}\nthe replaced environment is in {}", last.display(), undone.display());
    Ok(())
}

pub fn wine_version() -> Option<String> {
    let out = tool("wine").arg("--version").output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A different Wine converts the environment on its first start, which can't
/// be undone, so keep a copy of the working one.
pub fn guard_wine_change() {
    let Some(now) = wine_version() else { return };
    let file = root().join("wine-version");
    let before = fs::read_to_string(&file).unwrap_or_default().trim().to_string();
    if !before.is_empty() && before != now {
        // Ask again next time, when a copy can be made.
        if !busy().is_empty() { return; }
        let kept = match snapshot("wine-change") {
            Ok(_) => "If ArcGIS Pro misbehaves, \"arcgis-shell rollback\" restores its files.",
            Err(_) => "",
        };
        notify("Wine has changed", &format!("From {before} to {now}. {kept}"));
    }
    let _ = fs::write(file, now);
}

/// Copies the current Wine next to ArcGIS Pro, so system updates can't change it.
pub fn pin() -> Result<(), String> {
    let _held = hold()?;
    refuse_if_busy()?;
    let to = root().join("wine");
    if to.exists() { return Err(format!("already pinned. Remove {} to use the system's Wine", to.display())); }
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let wine = std::env::split_paths(&paths).map(|d| d.join("wine")).find(|p| p.is_file()).ok_or("Wine is not installed")?;
    let real = fs::canonicalize(wine).map_err(|e| e.to_string())?;
    let from = real.parent().and_then(Path::parent).ok_or("unexpected Wine location")?;
    // A Wine in /usr shares its folders with the rest of the system.
    if from == Path::new("/usr") || from == Path::new("/usr/local") {
        return Err("this Wine is spread over the system's own folders and can't be copied by itself".into());
    }
    let part = root().join("wine.part");
    let _ = fs::remove_dir_all(&part);
    let ok = Command::new("cp").args(["-a", "--reflink=auto"]).arg(from).arg(&part).status().is_ok_and(|s| s.success());
    if !ok { let _ = fs::remove_dir_all(&part); return Err("copying Wine failed".into()); }
    fs::rename(&part, &to).map_err(|e| e.to_string())?;
    match wine_version() {
        Some(v) => { say!("ArcGIS Pro now uses its own {v}"); Ok(()) }
        None => { let _ = fs::remove_dir_all(&to); Err("the copy does not run, so it was removed".into()) }
    }
}

/// Turns the path of an existing Linux file into the one ArcGIS Pro sees.
pub fn windows_path(arg: &str) -> String {
    let Ok(path) = fs::canonicalize(arg) else { return arg.to_string() };
    let tail = |p: &Path| p.to_string_lossy().replace('/', "\\");
    let c = prefix().join("drive_c");
    // Folders like Documents are links from the Windows user folder.
    for user in fs::read_dir(c.join("users")).into_iter().flatten().flatten() {
        for link in fs::read_dir(user.path()).into_iter().flatten().flatten() {
            if !link.file_type().is_ok_and(|t| t.is_symlink()) { continue; }
            let Ok(target) = fs::canonicalize(link.path()) else { continue };
            if let Ok(rest) = path.strip_prefix(&target) {
                return format!("C:\\users\\{}\\{}\\{}", user.file_name().to_string_lossy(), link.file_name().to_string_lossy(), tail(rest));
            }
        }
    }
    if let Some(rest) = fs::canonicalize(&c).ok().and_then(|c| path.strip_prefix(c).ok().map(Path::to_path_buf)) {
        return format!("C:\\{}", tail(&rest));
    }
    format!("Z:{}", tail(&path))
}

/// Is this the real graphics DLL, or did something put Wine's own back?
pub fn has_dll(name: &str, marker: &str) -> bool {
    fs::read(prefix().join("drive_c/windows/system32").join(name))
        .is_ok_and(|b| b.windows(marker.len()).any(|w| w == marker.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn paths() {
        let base = fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("arcgis-shell-test-{}", std::process::id()));
        let home = base.join("home");
        std::env::set_var("ARCGIS_HOME", base.join("env"));
        let user = prefix().join("drive_c/users/me");
        fs::create_dir_all(&user).unwrap();
        fs::create_dir_all(home.join("Docs/My maps é")).unwrap();
        symlink(home.join("Docs"), user.join("Documents")).unwrap();
        for f in [home.join("Docs/My maps é/a b.aprx"), home.join("x.aprx"), prefix().join("drive_c/y.aprx")] { fs::write(f, "").unwrap(); }
        let p = |p: PathBuf| windows_path(p.to_str().unwrap());
        assert_eq!(p(home.join("Docs/My maps é/a b.aprx")), r"C:\users\me\Documents\My maps é\a b.aprx");
        assert_eq!(p(prefix().join("drive_c/y.aprx")), r"C:\y.aprx");
        assert_eq!(p(home.join("x.aprx")), format!("Z:{}\\x.aprx", home.display()).replace('/', "\\"));
        assert_eq!(windows_path(r"C:\already\windows.aprx"), r"C:\already\windows.aprx");
        assert_eq!(windows_path("/no/such/file"), "/no/such/file");
        fs::remove_dir_all(base).unwrap();
    }
}
