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
    // Full is the default. plan() turns the quick start on.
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

/// Prepares what the game really uses: the compute and drawn pipelines of
/// earlier sessions, plus the list that ships with the host. The other tens
/// of thousands are variants most sessions never touch. The host still checks
/// every stored pipeline against the driver, so this holds after a driver
/// update, a graphics change or a move to another folder.
fn quick(cmd: &mut Command, threads: u64, free: u64) {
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

pub fn plan(cmd: &mut Command, pc: &Value, profile: &Value) -> &'static str {
    if profile["forceFull"] == true {
        return "full";
    }
    use windows::Win32::System::SystemInformation::*;
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let _ = unsafe { GlobalMemoryStatusEx(&mut mem) };
    quick(cmd, pc["threads"].as_u64().unwrap_or(0), mem.ullAvailPhys);
    "quick"
}

#[test]
fn quick_preparation() {
    for (threads, ram, parallel) in [(20, 9, true), (8, 12, false), (20, 4, false)] {
        let mut cmd = Command::new("veyr-host");
        quick(&mut cmd, threads, ram << 30);
        assert!(cmd
            .get_envs()
            .any(|(k, v)| k == "LARP_LAZY_DRAWN_REPLAY" && v == Some("1".as_ref())));
        assert_eq!(
            cmd.get_envs().any(|(k, _)| k == "LARP_PIPELINE_WORKERS"),
            parallel
        );
    }
    let mut cmd = Command::new("veyr-host");
    assert_eq!(plan(&mut cmd, &json!({"threads":20}), &json!({"forceFull":true})), "full");
    assert_eq!(cmd.get_envs().count(), 0);
}
