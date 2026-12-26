use super::*;
#[allow(dead_code)]
#[path = "../../VeyrHost/crates/larp-hle/src/modules/xgamesave/layout.rs"]
mod layout;
fn story_name(m: &layout::Manifest) -> Option<String> {
    if m.blobs != ["Save Game Data", "Save Game Header"] {
        return None;
    }
    let name = if m.name.starts_with("SIXM") && &m.name[4..] == m.display.strip_prefix("SARC")? {
        &m.display
    } else {
        &m.name
    };
    let suffix = name.strip_prefix("SARC")?;
    (suffix.len() == 4 && suffix.bytes().all(|b| b.is_ascii_digit())).then(|| name.to_owned())
}
fn destination(p: &Path, root: &Path) -> Option<PathBuf> {
    let m = layout::complete_manifest(&revision(p)?).ok()??;
    Some(layout::container_dir(root, &story_name(&m)?))
}
fn describe(p: &Path) -> String {
    use std::io::Read;
    let mut buf = [0u8; 160];
    if revision(p)
        .and_then(|v| fs::File::open(v.join("1")).ok())
        .and_then(|mut f| f.read_exact(&mut buf).ok())
        .is_none()
    {
        return String::new();
    }
    let words: Vec<_> = buf[36..]
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .take_while(|v| *v != 0)
        .collect();
    String::from_utf16_lossy(&words)
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

use std::{
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
const TITLE: &str = "7952987A/saves/0009000000000001/00000000-0000-0000-0000-00007952987a";
pub fn target() -> PathBuf {
    PathBuf::from("engine/data").join(TITLE)
}
fn plain(p: &Path, dir: bool) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| {
        m.file_attributes() & 1024 == 0
            && if dir {
                m.is_dir()
            } else {
                m.is_file() && m.len() <= 128 * 1024 * 1024
            }
    })
}
fn revision(p: &Path) -> Option<PathBuf> {
    if !plain(p, true) {
        return None;
    }
    fs::read_dir(p)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().into_string().ok()?;
            let i = n.strip_prefix('v')?.parse::<u64>().ok()?;
            if n != format!("v{i}") {
                return None;
            }
            let v = e.path();
            if !plain(&v, true)
                || !["0", "1", "manifest"].iter().all(|f| plain(&v.join(f), false))
                // Older saves have no blob count. One that is there has to be right.
                || (v.join("blobs").exists() && !plain(&v.join("blobs"), false))
                || fs::metadata(v.join("0")).ok()?.len() == 0
            {
                return None;
            }
            let m = layout::complete_manifest(&v).ok()??;
            story_name(&m)?;
            Some((i, v))
        })
        .max_by_key(|(i, _)| *i)
        .map(|(_, p)| p)
}
fn slots(p: &Path) -> Vec<String> {
    if !plain(p, true) {
        return vec![];
    }
    let mut out = vec![];
    for e in fs::read_dir(p).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let Some((slot, key)) = n.split_once('~') else {
            continue;
        };
        if !(slot.starts_with("SIX") || slot.starts_with("SARC"))
            || !slot.bytes().all(|b| b.is_ascii_alphanumeric())
            || key.len() != 16
            || !key.bytes().all(|b| b.is_ascii_hexdigit())
        {
            continue;
        }
        if revision(&e.path()).is_some() {
            out.push(n)
        }
    }
    out.sort();
    out
}
pub fn sources() -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut add = |name: &str, path: PathBuf| {
        let path = path.join(TITLE);
        if !slots(&path).is_empty()
            && path.canonicalize().ok() != target().canonicalize().ok()
            && !found.iter().any(|(_, p): &(String, PathBuf)| p == &path)
        {
            found.push((name.to_owned(), path))
        }
    };
    if let Some(local) = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        for name in ["LARP", "VODKA", "Victory", "Victory-bogdy", "LarpCity"] {
            add(name, local.join(name).join("data"));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        for e in fs::read_dir(local.join("VODKA/vimp"))
            .into_iter()
            .flatten()
            .flatten()
        {
            if plain(&e.path(), true) {
                add(
                    &format!("VODKA · {}", e.file_name().to_string_lossy()),
                    e.path().join("data"),
                );
            }
        }
    }
    if let Some(roaming) = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        add("VODKA", roaming.join("app.skuza.vodka/data"));
    }
    for key in ["OneDrive", "USERPROFILE"] {
        if let Some(root) = std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            add(
                "Veyr · Desktop",
                root.join("Desktop/Builds/Veyr/engine/data"),
            );
        }
    }
    found
}
pub fn summary() -> Value {
    let mut mods = vec![];
    for e in fs::read_dir("engine/mods").into_iter().flatten().flatten() {
        let p = e.path();
        if plain(&p, false)
            && p.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("dll") || s.eq_ignore_ascii_case("asi"))
        {
            mods.push(e.file_name().to_string_lossy().into_owned())
        }
    }
    mods.sort();
    let sources: Vec<_> = sources()
        .into_iter()
        .map(|(name, p)| {
            let names = slots(&p);
            let titles: Vec<_> = names.iter().map(|n| describe(&p.join(n))).collect();
            let available = names
                .iter()
                .filter(|n| destination(&p.join(n), &target()).is_some_and(|dest| !dest.exists()))
                .count();
            json!({"name":name,"path":p,"slots":names,"titles":titles,"available":available})
        })
        .collect();
    json!({"sources":sources,"slots":slots(&target()),"mods":mods})
}
pub fn manual(base: PathBuf) -> Result<PathBuf> {
    for p in [
        base.clone(),
        base.join(TITLE),
        base.join("data").join(TITLE),
        base.join("engine/data").join(TITLE),
        base.join("0009000000000001/00000000-0000-0000-0000-00007952987a"),
    ] {
        if !slots(&p).is_empty() {
            return Ok(p);
        }
    }
    Err("No compatible saves".into())
}
pub fn import(src: &Path, dst: &Path) -> Result<usize> {
    let names = slots(src);
    if names.is_empty() {
        return Err("No compatible saves".into());
    }
    fs::create_dir_all(dst)?;
    if !plain(dst, true) {
        return Err("Invalid save folder".into());
    }
    let mut copied = 0;
    for n in names {
        let dest = destination(&src.join(&n), dst).ok_or("Invalid save name")?;
        if dest.try_exists()? {
            continue;
        }
        let temp = dst.join(format!(".import-{}-{copied}", std::process::id()));
        fs::create_dir(&temp)?;
        let result = (|| -> Result<()> {
            let a = revision(&src.join(&n)).ok_or("Invalid slot")?;
            let m = layout::complete_manifest(&a)?.ok_or("Incomplete save")?;
            let name = story_name(&m).ok_or("Invalid story slot")?;
            if layout::container_dir(dst, &name) != dest {
                return Err("Slot changed".into());
            }
            let staged = layout::container_dir(&temp, &name);
            fs::create_dir(&staged)?;
            let b = staged.join(a.file_name().ok_or("Missing revision")?);
            fs::create_dir(&b)?;
            for f in ["0", "1", "manifest", "blobs"] {
                if f == "blobs" && !a.join(f).exists() {
                    continue;
                }
                let data = fs::read(a.join(f))?;
                fs::write(b.join(f), &data)?;
                if fs::read(b.join(f))? != data || fs::read(a.join(f))? != data {
                    return Err("Save changed during copy".into());
                }
            }
            if name != m.name {
                fs::write(
                    b.join("manifest"),
                    layout::manifest(&name, &name, &["Save Game Data", "Save Game Header"]),
                )?;
            }
            if layout::complete_manifest(&b)?.is_none() {
                return Err("Invalid save".into());
            }
            fs::rename(&staged, &dest)?;
            let _ = fs::remove_dir(&temp);
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&temp);
        }
        result?;
        copied += 1;
    }
    Ok(copied)
}

#[test]
fn normalized_save_preserves_source_and_existing_progress() -> Result<()> {
    let tmp = std::env::temp_dir().join(format!("veyr-slots-{}", std::process::id()));
    fs::create_dir(&tmp)?;
    let a = tmp.join("src");
    let b = tmp.join("dst");
    let v = layout::container_dir(&a, "SIXM0015").join("v4");
    fs::create_dir_all(&v)?;
    fs::write(v.join("0"), b"sample")?;
    fs::write(v.join("1"), b"header")?;
    fs::write(v.join("blobs"), 2u32.to_le_bytes())?;
    fs::write(
        v.join("manifest"),
        layout::manifest(
            "SIXM0015",
            "SARC0015",
            &["Save Game Data", "Save Game Header"],
        ),
    )?;
    assert_eq!(import(&a, &b)?, 1);
    let dest = layout::container_dir(&b, "SARC0015").join("v4");
    assert_eq!(layout::complete_manifest(&dest)?.unwrap().name, "SARC0015");
    assert_eq!(layout::complete_manifest(&v)?.unwrap().name, "SIXM0015");
    fs::write(v.join("0"), b"changed")?;
    assert_eq!(import(&a, &b)?, 0);
    assert_eq!(fs::read(dest.join("0"))?, b"sample");
    // An older save, which has no blob count.
    let old = layout::container_dir(&a, "SARC0003").join("v2");
    fs::create_dir_all(&old)?;
    fs::write(old.join("0"), b"older")?;
    fs::write(old.join("1"), b"header")?;
    fs::write(
        old.join("manifest"),
        layout::manifest("SARC0003", "SARC0003", &["Save Game Data", "Save Game Header"]),
    )?;
    assert_eq!(import(&a, &b)?, 1);
    let dest = layout::container_dir(&b, "SARC0003").join("v2");
    assert_eq!(fs::read(dest.join("0"))?, b"older");
    assert!(!dest.join("blobs").exists());
    fs::remove_dir_all(tmp)?;
    Ok(())
}
#[test]
#[ignore]
fn test_local_slot() -> Result<()> {
    let src = std::env::var_os("VEYR_SLOT_TEST")
        .map(PathBuf::from)
        .unwrap()
        .join(TITLE);
    let dst = std::env::current_dir()?.join("engine/data").join(TITLE);
    assert_eq!(import(&src, &dst)?, 1);
    assert_eq!(
        describe(&layout::container_dir(&dst, "SARC0015")),
        "The End of the Road"
    );
    Ok(())
}

pub fn needs_repair(root: &Path) -> bool {
    slots(root).iter().any(|n| {
        n.starts_with("SIXM") && destination(&root.join(n), root).is_some_and(|d| !d.exists())
    })
}
