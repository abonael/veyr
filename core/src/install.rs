use super::*;
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};
pub type Stop = Arc<AtomicBool>;
pub fn packages() -> Vec<Value> {
    serde_json::from_str(include_str!("packages.json")).unwrap()
}
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptOpenAlgorithmProvider(
        out: *mut isize,
        alg: *const u16,
        provider: *const u16,
        flags: u32,
    ) -> i32;
    fn BCryptCreateHash(
        alg: isize,
        h: *mut isize,
        object: *mut u8,
        object_len: u32,
        key: *const u8,
        key_len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptHashData(h: isize, data: *const u8, n: u32, flags: u32) -> i32;
    fn BCryptFinishHash(h: isize, out: *mut u8, n: u32, flags: u32) -> i32;
    fn BCryptDestroyHash(h: isize) -> i32;
    fn BCryptCloseAlgorithmProvider(handle: isize, flags: u32) -> i32;
}
pub fn hash(file: &Path) -> Option<String> {
    if fs::metadata(file).ok()?.len() > 536870912 {
        return None;
    }
    use std::io::Read;
    let mut reader = fs::File::open(file).ok()?;
    let mut alg = 0;
    let mut h = 0;
    let mut out = [0u8; 32];
    unsafe {
        if BCryptOpenAlgorithmProvider(&mut alg, w!("SHA256").0, ptr::null(), 0) != 0 {
            return None;
        }
        let status = BCryptCreateHash(alg, &mut h, ptr::null_mut(), 0, ptr::null(), 0, 0);
        if status != 0 {
            BCryptCloseAlgorithmProvider(alg, 0);
            return None;
        }
        let ok = (|| {
            let mut buf = vec![0u8; 64 * 1024];
            let mut size = 0usize;
            loop {
                let n = reader.read(&mut buf).ok()?;
                if n == 0 {
                    break;
                }
                size += n;
                if size > 536870912 || BCryptHashData(h, buf.as_ptr(), n as u32, 0) != 0 {
                    return None;
                }
            }
            (BCryptFinishHash(h, out.as_mut_ptr(), out.len() as u32, 0) == 0).then_some(())
        })();
        BCryptDestroyHash(h);
        BCryptCloseAlgorithmProvider(alg, 0);
        ok?;
    }
    Some(out.iter().map(|n| format!("{n:02x}")).collect())
}
pub fn path(pkg: &Value) -> PathBuf {
    Path::new("engine").join(pkg["folder"].as_str().unwrap())
}
pub fn ready(pkg: &Value) -> bool {
    pkg["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| matches_file(&path(pkg).join(i["name"].as_str().unwrap()), i))
}
pub fn matches_file(f: &Path, i: &Value) -> bool {
    hash(f).is_some_and(|h| h.eq_ignore_ascii_case(i["sha"].as_str().unwrap()))
}
pub fn system(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into()))
        .join("System32")
        .join(name)
}
pub fn vc() -> bool {
    ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"]
        .iter()
        .all(|n| system(n).is_file())
}
fn wait(cmd: &mut Command, stop: &Stop, timeout: u64) -> Result<()> {
    let mut child = cmd.creation_flags(0x08000000).spawn()?;
    let start = Instant::now();
    loop {
        if let Some(s) = child.try_wait()? {
            return if s.success() {
                Ok(())
            } else {
                Err(format!("{} • {s}", cmd.get_program().to_string_lossy()).into())
            };
        }
        let cancelled = stop.load(Ordering::Relaxed);
        if cancelled || start.elapsed().as_secs() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancelled {
                "Cancelled"
            } else {
                "Connection timed out"
            }
            .into());
        }
        thread::sleep(Duration::from_millis(120))
    }
}
fn download(url: &str, file: &Path, stop: &Stop) -> Result<()> {
    wait(
        Command::new(system("curl.exe"))
            .args([
                "-q",
                "-fLsS",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--retry",
                "2",
                "--retry-max-time",
                "25",
                "--connect-timeout",
                "10",
                "--max-time",
                "120",
                "--max-filesize",
                "536870912",
                "-o",
            ])
            .arg(file)
            .arg(url),
        stop,
        125,
    )
}
pub fn run(pkg: &Value, stop: &Stop, tx: &mpsc::Sender<Value>) -> Result<()> {
    let id = pkg["id"].as_str().unwrap();
    if id == "vc" {
        let bin = PathBuf::from(std::env::var_os("USERPROFILE").ok_or("No profile")?)
            .join("AppData/Local/Microsoft/WindowsApps/winget.exe");
        wait(
            Command::new(bin).args([
                "install",
                "--exact",
                "--id",
                "Microsoft.VCRedist.2015+.x64",
                "--source",
                "winget",
                "--silent",
                "--disable-interactivity",
            ]),
            stop,
            180,
        )?;
        if !vc() {
            return Err("Restart required or VC++ installation incomplete".into());
        }
        return Ok(());
    }
    let tmp = PathBuf::from("user").join(format!("install-{}-{id}", std::process::id()));
    fs::create_dir_all(&tmp)?;
    let output = stage(pkg, stop, tx, &tmp);
    let _ = fs::remove_dir_all(&tmp);
    output
}
fn stage(pkg: &Value, stop: &Stop, tx: &mpsc::Sender<Value>, tmp: &Path) -> Result<()> {
    let url = pkg["url"].as_str().ok_or("Missing URL")?;
    let zip = tmp.join("download.zip");
    let files = pkg["items"].as_array().unwrap();
    let dest = path(pkg);
    fs::create_dir_all(&dest)?;
    for (idx, item) in files.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let name = item["name"].as_str().unwrap();
        let output = tmp.join(name);
        // Some packages keep their files in folders of their own.
        fs::create_dir_all(output.parent().unwrap())?;
        if matches_file(&dest.join(name), item) {
            continue;
        }
        let _ = tx.send(json!({"event":"progress","file":name,"step":idx+1,"count":files.len()}));
        let entry = item["entry"].as_str().unwrap();
        if entry.is_empty() {
            download(&format!("{url}/{name}"), &output, stop)?
        } else {
            if !zip.exists() {
                download(url, &zip, stop)?
            }
            wait(
                Command::new(system("tar.exe"))
                    .arg("-xOf")
                    .arg(&zip)
                    .arg(entry)
                    .stdout(Stdio::from(fs::File::create(&output)?)),
                stop,
                45,
            )?;
        }
        if !matches_file(&output, item) {
            return Err(format!("Verification failed: {name}").into());
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    for i in files {
        let name = i["name"].as_str().unwrap();
        let f = tmp.join(name);
        if f.exists() {
            let to = dest.join(name);
            fs::create_dir_all(to.parent().unwrap())?;
            fs::rename(f, to)?
        }
    }
    if ready(pkg) {
        Ok(())
    } else {
        Err("Verification failed".into())
    }
}

// Upgrade a portable install without downloading the same signed binaries.
// Reuse only exact package hashes. Never overwrite a pre-existing file.
pub fn reuse_local() {
    for pkg in packages().into_iter().filter(|p| p["id"] == "dlss" || p["id"] == "fsr") {
        let dest = path(&pkg);
        for item in pkg["items"].as_array().unwrap() {
            let name = item["name"].as_str().unwrap();
            let target = dest.join(name);
            if target.exists() { continue; }
            for key in ["OneDrive", "USERPROFILE"] {
                let Some(root) = std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute()) else { continue };
                let source = root.join("Desktop/Builds/Veyr").join(&target);
                if !matches_file(&source, item) || std::fs::create_dir_all(&dest).is_err() { continue; }
                let tmp = dest.join(format!(".{name}.{}.part", std::process::id()));
                let Ok(mut out) = std::fs::File::create_new(&tmp) else { continue };
                let copied = std::fs::File::open(&source).and_then(|mut f| std::io::copy(&mut f, &mut out));
                drop(out);
                if copied.is_ok() && matches_file(&tmp, item) {
                    let _ = std::fs::hard_link(&tmp, &target);
                }
                let _ = std::fs::remove_file(&tmp);
                if target.exists() { break; }
            }
        }
    }
}
