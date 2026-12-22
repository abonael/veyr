//! Reuse the host's own validated D3D12 and shader caches. Do not parse or
//! rewrite driver blobs here. A cache miss must use the normal compiler.
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn has_history(root: &Path) -> bool {
    root.join("pipelines/created-pipelines.bin")
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() > 0)
}
fn choose(local: PathBuf, shared: Option<PathBuf>) -> PathBuf {
    if let Some(shared) = shared {
        // Keep an existing portable installation's working cache. New installations
        // share one per-user cache even when the versioned launcher directory changes.
        if has_history(&shared) || !has_history(&local) {
            return shared;
        }
    }
    local
}
pub fn root() -> PathBuf {
    let local = env::current_dir().unwrap_or_default().join("engine/cache");
    let shared = if super::backend::testing() || cfg!(test) {
        env::var_os("VEYR_TEST_CACHE")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    } else {
        env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("Veyr/cache/d3d12-v1"))
    };
    choose(local, shared)
}
fn compatible_dir() -> Option<PathBuf> {
    let local = PathBuf::from(env::var_os("LOCALAPPDATA")?);
    if !local.is_absolute() {
        return None;
    }
    if super::backend::testing() && std::env::var_os("VEYR_TEST_SHARED_READ").is_some() {
        let existing = local.join("Veyr/cache/d3d12-v1/pipelines/blobs");
        if existing.is_dir() {
            return Some(existing);
        }
    }
    let path = local.join("larp/cache/pipelines/blobs");
    path.is_dir().then_some(path)
}
fn set_fallback(cmd: &mut Command, profile: &Value, path: Option<PathBuf>) {
    cmd.env_remove("VEYR_BLOB_FALLBACK");
    if profile["compatibleCache"] != false {
        if let Some(dir) = path {
            cmd.env("VEYR_BLOB_FALLBACK", dir);
        }
    }
}
#[test]
fn compatible_cache_respects_opt_out() {
    let mut cmd = Command::new("veyr-host");
    let path = PathBuf::from("test-local-cache");
    set_fallback(&mut cmd, &json!({}), Some(path.clone()));
    assert!(cmd
        .get_envs()
        .any(|(k, v)| k == "VEYR_BLOB_FALLBACK" && v == Some(path.as_os_str())));
    for (profile, dir) in [
        (json!({"compatibleCache":false}), Some(path)),
        (json!({}), None),
    ] {
        set_fallback(&mut cmd, &profile, dir);
        assert!(!cmd
            .get_envs()
            .any(|(k, v)| k == "VEYR_BLOB_FALLBACK" && v.is_some()));
    }
}
pub fn summary() -> Value {
    let dir = root();
    let has_blobs = dir.join("pipelines/blobs").is_dir();
    let has_shaders = dir.join("shaders").is_dir();
    json!({"compatible":compatible_dir().is_some(),"saved":has_history(&dir)&&(has_shaders||has_blobs),"shared":!dir.ends_with("engine/cache")})
}
pub fn configure(cmd: &mut Command, profile: &Value, pc: &Value) -> std::io::Result<()> {
    let mut dir = root();
    if fs::create_dir_all(&dir).is_err() {
        dir = env::current_dir()?.join("engine/cache");
        fs::create_dir_all(&dir)?
    }
    // Plain log text: the checks below and the launcher read it back.
    cmd.env("NO_COLOR", "1")
        .env("LARP_CACHE_DIR", &dir)
        .env("VEYR_WARM_OPENING", "1")
        .env("LARP_CUT_PSO_PRELOAD", "1");
    set_fallback(cmd, profile, compatible_dir());
    // Cold is always the default. Only plan() can enable verified reuse.
    cmd.env("LARP_WARM_MANIFEST", "1")
        .env(
            "LARP_PRELOAD_NO_DEPTH",
            crate::tuning::preload(pc["ram"].as_u64().unwrap_or(0)),
        )
        .env_remove("LARP_LAZY_PIPELINES")
        .env_remove("LARP_LAZY_DRAWN_REPLAY");
    if pc["ram"].as_u64().unwrap_or(0) >= 24 && pc["threads"].as_u64().unwrap_or(0) >= 12 {
        cmd.env("LARP_PIPELINE_RECOVERY", "1");
    }
    Ok(())
}
#[test]
fn stable_across_releases() {
    let d = env::temp_dir().join(format!("veyr-{}-cache-test", std::process::id()));
    let local = d.join("old");
    let other = d.join("new");
    let shared = d.join("shared");
    assert_eq!(choose(local.clone(), Some(shared.clone())), shared);
    fs::create_dir_all(local.join("pipelines")).unwrap();
    fs::write(local.join("pipelines/created-pipelines.bin"), b"test").unwrap();
    assert_eq!(choose(local.clone(), Some(shared.clone())), local);
    fs::create_dir_all(shared.join("pipelines")).unwrap();
    fs::write(shared.join("pipelines/created-pipelines.bin"), b"test").unwrap();
    assert_eq!(choose(other, Some(shared.clone())), shared);
    assert_eq!(choose(local.clone(), None), local);
    for p in [shared, local] {
        let _ = fs::remove_file(p.join("pipelines/created-pipelines.bin"));
        let _ = fs::remove_dir(p.join("pipelines"));
        let _ = fs::remove_dir(p);
    }
    let _ = fs::remove_dir(d);
}

#[test]
fn full_preparation_survives_upgrades() {
    for mode in ["", "quick", "replay", "full", "on-demand-v2"] {
        let mut cmd = Command::new("veyr-host");
        cmd.env("LARP_LAZY_PIPELINES", "1")
            .env("LARP_LAZY_DRAWN_REPLAY", "1");
        configure(&mut cmd, &json!({"warm":mode}), &json!({})).unwrap();
        let enabled = |name: &str| {
            cmd.get_envs()
                .any(|(key, v)| key == name && v == Some("1".as_ref()))
        };
        assert!(!enabled("LARP_LAZY_PIPELINES"));
        assert!(cmd
            .get_envs()
            .any(|(key, v)| key == "LARP_PRELOAD_NO_DEPTH" && v == Some("auto".as_ref())));
        assert!(enabled("LARP_WARM_MANIFEST") && enabled("VEYR_WARM_OPENING"));
        {
            assert!(!enabled("LARP_LAZY_DRAWN_REPLAY"));
        }
    }
}

// A complete run certifies this exact renderer, game, adapter, driver and
// graphics profile. The host still validates each blob before use.
fn signature(pc: &Value, folder: &Path, profile: &Value) -> Option<String> {
    let mut key = blake3::Hasher::new();
    key.update(pc["gpu"].as_str()?.as_bytes());
    key.update(&pc["driver"].as_i64()?.to_le_bytes());
    key.update(folder.to_str()?.as_bytes());
    for field in [
        "series",
        "resolution",
        "textures",
        "scale",
        "quality",
        "disableMods",
    ] {
        key.update(profile[field].to_string().as_bytes());
    }
    for path in ["engine/veyr-host.exe", "engine/D3D12/D3D12Core.dll"] {
        key.update(super::install::hash(Path::new(path))?.as_bytes());
    }
    let mut files = vec![
        folder.join("game_scarlett_master.exe"),
        folder.join("shaders.rpf"),
    ];
    for path in ["engine/shader-replace", "engine/mods"] {
        if !Path::new(path).exists() {
            continue;
        }
        for item in fs::read_dir(path).ok()? {
            files.push(item.ok()?.path());
        }
    }
    files.sort();
    for path in files {
        let meta = path.metadata().ok()?;
        key.update(path.to_str()?.as_bytes());
        key.update(&meta.len().to_le_bytes());
        key.update(
            &meta
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_nanos()
                .to_le_bytes(),
        );
    }
    Some(key.finalize().to_hex().to_string())
}

fn completed(log: impl std::io::BufRead, key: &str) -> Option<(String, u64)> {
    let mut lines = log.split(b'\n');
    let head = String::from_utf8(lines.next()?.ok()?).ok()?;
    let mut words = head.split_whitespace();
    if words.next()? != "Veyr" || words.next()? != "start" || words.next()? != key {
        return None;
    }
    let mode = words.next()?;
    if mode == "resume" {
        return Some((words.next()?.to_owned(), words.next()?.parse().ok()?));
    }
    if mode != "full" {
        return None;
    }
    let mut clean = false;
    for line in lines {
        let b = line.ok()?;
        let text = String::from_utf8_lossy(&b);
        let row = crate::tuning::plain(&text);
        if row.contains("pipelines: startup cache reuse") {
            clean = [
                "write_failed=0",
                "shader_store_failures=0",
                "not_kept_no_room=0",
            ]
            .iter()
            .all(|k| row.split_whitespace().any(|x| x == *k));
        }
        if clean && row.contains("pipelines: startup queue drained") {
            let n = row
                .split_whitespace()
                .find_map(|s| s.strip_prefix("made=")?.parse::<u64>().ok())?;
            return (n > 0).then(|| (String::new(), n));
        }
    }
    None
}

fn index_valid(bytes: &[u8], name: &str, n: u64, blobs: &Path) -> bool {
    if bytes.len() < 104 || (bytes.len() - 72) % 32 != 0 || &bytes[..8] != b"VICMAN02" {
        return false;
    }
    let (body, checksum) = bytes.split_at(bytes.len() - 32);
    let identity = blake3::Hash::from_bytes(bytes[8..40].try_into().unwrap()).to_hex();
    if name != format!("warm-manifest-v2-{identity}.bin")
        || blake3::hash(body).as_bytes() != checksum
    {
        return false;
    }
    let count = (body.len() - 40) / 32;
    // Compute objects have no manifest records. Refuse truncated histories.
    if n == 0 || (count as u64) < n.saturating_mul(8) / 10 {
        return false;
    }
    let mut hits = 0;
    let samples = count.min(64);
    for i in 0..samples {
        let at = 56 + 32 * (i * count / samples);
        let id = body[at..at + 16]
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<String>();
        if blobs
            .join(&id[..2])
            .join(&id[2..])
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 0)
        {
            hits += 1
        }
    }
    samples > 0 && hits * 10 >= samples * 9
}

fn reusable(dir: &Path, previous: &Path, key: &str) -> Option<(String, u64)> {
    let log = fs::File::open(previous).ok()?;
    let started = log.metadata().ok()?.created().ok()?;
    let (known, n) = completed(std::io::BufReader::new(log), key)?;
    let p = dir.join("pipelines");
    for file in [
        "created-pipelines.bin",
        "created-shaders.bin",
        "drawn-pipelines.txt",
    ] {
        if !p
            .join(file)
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 0)
        {
            return None;
        }
    }
    if !dir.join("shaders").is_dir() {
        return None;
    }
    let blobs = p.join("blobs");
    let (_, name, path) = fs::read_dir(&blobs)
        .ok()?
        .filter_map(|e| {
            let e = e.ok()?;
            let name = e.file_name().into_string().ok()?;
            if !name.starts_with("warm-manifest-v2-")
                || !name.ends_with(".bin")
                || (!known.is_empty() && name != known)
            {
                return None;
            }
            let meta = e.metadata().ok()?;
            if meta.len() > 64 * 1024 * 1024
                || (known.is_empty() && meta.modified().ok()? < started)
            {
                return None;
            }
            Some((meta.modified().ok()?, name, e.path()))
        })
        .max()?;
    index_valid(&fs::read(path).ok()?, &name, n, &blobs).then_some((name, n))
}

fn resume(cmd: &mut Command, threads: u64, free: u64) {
    // `auto`, not `drawn`: only `auto` lets LARP_CUT_PSO_PRELOAD act, and lazy
    // mode still keeps nothing but drawn and predicted pipelines resident.
    cmd.env("LARP_PRELOAD_NO_DEPTH", "auto")
        .env("LARP_LAZY_PIPELINES", "1")
        .env("LARP_LAZY_DRAWN_REPLAY", "1");
    if threads >= 16 && free >= 8 << 30 {
        cmd.env("LARP_PIPELINE_WORKERS", "8")
            .env("LARP_IN_WORLD_PIPELINE_WORKERS", "3");
    }
}

pub fn plan(cmd: &mut Command, pc: &Value, folder: &Path, profile: &Value) -> String {
    let Some(key) = signature(pc, folder, profile) else {
        return "unverified full".into();
    };
    let dir = cmd
        .get_envs()
        .find(|(k, _)| *k == "LARP_CACHE_DIR")
        .and_then(|(_, v)| v)
        .map(PathBuf::from);
    if profile["forceFull"] != true {
        if let Some((name, n)) = dir.and_then(|d| reusable(&d, Path::new("user/session.log"), &key))
        {
            use windows::Win32::System::SystemInformation::*;
            let mut mem = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            let _ = unsafe { GlobalMemoryStatusEx(&mut mem) };
            resume(cmd, pc["threads"].as_u64().unwrap_or(0), mem.ullAvailPhys);
            return format!("{key} resume {name} {n}");
        }
    }
    format!("{key} full")
}

#[test]
fn completion_gate() {
    let ok="Veyr start ab full\npipelines: startup cache reuse shader_store_failures=0 write_failed=0 not_kept_no_room=0\npipelines: startup queue drained, switching made=96239";
    assert_eq!(completed(ok.as_bytes(), "ab"), Some((String::new(), 96239)));
    let coloured = ok.replace("=0", "\u{1b}[0m\u{1b}[2m=\u{1b}[0m0").replace("made=", "\u{1b}[3mmade\u{1b}[0m\u{1b}[2m=\u{1b}[0m");
    assert_eq!(completed(coloured.as_bytes(), "ab"), Some((String::new(), 96239)));
    assert!(completed(ok.as_bytes(), "cd").is_none());
    assert!(completed(ok.replace("failed=0", "failed=1").as_bytes(), "ab").is_none());
    assert!(completed(ok.split("queue drained").next().unwrap().as_bytes(), "ab").is_none());
    assert_eq!(
        completed("Veyr start ab resume a.bin 96239\n".as_bytes(), "ab"),
        Some(("a.bin".into(), 96239))
    );
}
#[test]
fn autostart_policy() {
    for (threads, ram, parallel) in [(20, 9, true), (8, 12, false), (20, 4, false)] {
        let mut cmd = Command::new("veyr-host");
        resume(&mut cmd, threads, ram << 30);
        assert!(cmd
            .get_envs()
            .any(|(k, v)| k == "LARP_LAZY_DRAWN_REPLAY" && v == Some("1".as_ref())));
        assert_eq!(
            cmd.get_envs().any(|(k, _)| k == "LARP_PIPELINE_WORKERS"),
            parallel
        );
    }
}

#[test]
fn reject_broken_index() {
    let mut b = vec![0u8; 104];
    b[..8].copy_from_slice(b"VICMAN02");
    let name = format!("warm-manifest-v2-{}.bin", "00".repeat(32));
    assert!(!index_valid(&b, &name, 1, Path::new(".")));
    let digest = blake3::hash(&b[..72]);
    b[72..].copy_from_slice(digest.as_bytes());
    assert!(!index_valid(&b, &name, 1, Path::new(".")));
    assert!(!index_valid(&b[1..], &name, 1, Path::new(".")));
}

#[test]
fn local_cache_replay() {
    let Some(path) = env::var_os("VEYR_QA_CACHE") else {
        return;
    };
    let dir = PathBuf::from(path);
    let session = dir.parent().unwrap().join("play89/Veyr/user/full.log");
    let f = fs::read_to_string(&session).unwrap();
    let log = format!("Veyr start qa full\n{f}");
    let (_, total) = completed(log.as_bytes(), "qa").unwrap();
    let game = Path::new(r"C:\Games\Grand Theft Auto VI\game");
    let info = json!({"gpu":"RTX 3060 Ti","driver":11});
    let profile = json!({"series":"S","resolution":"1920x1080"});
    let sig = signature(&info, game, &profile).expect("renderer and title must be detected");
    assert_eq!(Some(sig.clone()), signature(&info, game, &profile));
    assert_ne!(
        Some(sig.clone()),
        signature(&json!({"gpu":"RTX 3060 Ti","driver":12}), game, &profile)
    );
    assert_ne!(Some(sig), signature(&info, game, &json!({"series":"X"})));
    assert!(total > 80000);
    let tmp = env::temp_dir().join(format!("veyr-replay-{}.log", std::process::id()));
    fs::write(&tmp, log).unwrap();
    fs::File::options()
        .write(true)
        .open(&tmp)
        .unwrap()
        .set_times({
            use std::os::windows::fs::FileTimesExt;
            fs::FileTimes::new().set_created(session.metadata().unwrap().created().unwrap())
        })
        .unwrap();
    let (name, count) = reusable(&dir, &tmp, "qa").expect("the original cache must be eligible");
    assert_eq!(total, count);
    assert!(reusable(&dir, &tmp, "changed").is_none());
    fs::write(&tmp, format!("Veyr start qa resume {name} {count}\n")).unwrap();
    assert!(reusable(&dir, &tmp, "qa").is_some());
    fs::remove_file(tmp).unwrap();
}
