use super::*;
use std::{
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
};
use windows::Win32::{Graphics::Dxgi::*, System::SystemInformation::*, UI::Shell::*};
pub fn testing() -> bool {
    std::env::args().any(|a| a == "--ui-test" || a == "--smoke")
}
const GAME: &str = "game_scarlett_master.exe";
const HOST: &str = "engine/veyr-host.exe";
// Veyr adaptation of larp-more-better v0.8.1 pacing.rs (GPL-3.0, LMB-CREDITS.md).
// Use the automatic display budget for recommendations only. Do not stack
// another frame limiter on top of the host clock.
fn recommended_base(hz: u32, multiplier: u32, ceiling: u32) -> u32 {
    if !(24..=1000).contains(&hz) {
        return ceiling;
    }
    let num = u128::from(hz);
    let den = 1u128;
    let eff_num = 3600 * num * den - num * num;
    let eff_den = 3600 * den * den;
    let budget = (eff_num / (eff_den * u128::from(multiplier.clamp(1, 4)))) as u32;
    [60, 50, 45, 40, 30]
        .into_iter()
        .find(|&n| n <= budget.min(ceiling))
        .unwrap_or(30)
}
#[test]
fn display_budget() {
    assert_eq!(recommended_base(60, 2, 40), 30);
    assert_eq!(recommended_base(144, 2, 40), 40);
    assert_eq!(recommended_base(120, 2, 60), 50);
    assert_eq!(recommended_base(0, 2, 40), 40);
    assert!(high_profile(
        &json!({"series":"Pro"}),
        &json!({"ram":16,"vram":8})
    ));
    assert!(high_profile(
        &json!({"series":"Pro"}),
        &json!({"ram":32,"vram":12})
    ));
}
fn detect() -> Value {
    let mut vendor = 0u32;
    let mut driver = None;
    let mut gpu = String::from("Unknown");
    let mut vram = 0;
    let mut ram = 0;
    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let fast = windows::core::Interface::cast::<IDXGIFactory6>(&factory).ok();
            for i in 0..16 {
                let Ok(a) = (if let Some(f) = &fast {
                    f.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                        i,
                        DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                    )
                } else {
                    factory.EnumAdapters1(i)
                }) else {
                    break;
                };
                if let Ok(d) = a.GetDesc1() {
                    if d.Flags & 2 == 0
                        && (gpu == "Unknown"
                            || (fast.is_none() && d.DedicatedVideoMemory > vram << 30))
                    {
                        vendor = d.VendorId;
                        driver = a
                            .CheckInterfaceSupport(&<IDXGIDevice as windows::core::Interface>::IID)
                            .ok();
                        gpu = String::from_utf16_lossy(&d.Description)
                            .trim_matches('\0')
                            .to_string();
                        vram = (d.DedicatedVideoMemory + (1 << 29)) >> 30;
                        if fast.is_some() {
                            break;
                        }
                    }
                }
            }
        }
        let _ = GetPhysicallyInstalledSystemMemory(&mut ram);
        if ram == 0 {
            let mut mem = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut mem).is_ok() {
                ram = (mem.ullTotalPhys + (1u64 << 29)) >> 10;
            }
        }
    }
    let mut cpu = String::new();
    #[cfg(target_arch = "x86_64")]
    for i in 2..=4 {
        let r = std::arch::x86_64::__cpuid(0x80000000 + i);
        for n in [r.eax, r.ebx, r.ecx, r.edx] {
            cpu.push_str(&String::from_utf8_lossy(&n.to_le_bytes()));
        }
    }
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
    let mut dm = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let hz = if unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut dm) }.as_bool() {
        dm.dmDisplayFrequency
    } else {
        0
    };
    let threads = thread::available_parallelism().map_or(1, |n| n.get());
    // The processor sets the pace: a Ryzen 5 3600 stays under 30 in the city.
    let ceiling = if threads <= 12 && vram <= 8 || ram >> 20 <= 16 && vram <= 6 {
        30
    } else if ram >> 20 <= 16 || vram <= 8 {
        40
    } else {
        60
    };
    // What a PC like this renders in the middle of the city, before any generated
    // frame: 31 on an RTX 3060 Ti with an i7-12700F, under 30 on an RTX 2060 SUPER
    // with a Ryzen 5 3600. The rest is an estimate, and the page says so.
    let reach = if threads <= 12 && vram <= 8 || vram <= 6 {
        25
    } else if ram >> 20 <= 16 || vram <= 8 {
        30
    } else if threads >= 16 && vram >= 16 {
        50
    } else {
        40
    };
    json!({"driver":driver,"hz":hz,"base":recommended_base(hz,1,ceiling),"base2":recommended_base(hz,2,ceiling),"vendor":vendor,"gpu":gpu,"vram":vram,"ram":ram>>20,"cpu":cpu.trim_matches('\0').trim(),"threads":threads,"reach":reach})
}
fn graphics(c: &mut Command, profile: &Value, pc: &Value) {
    let nv = pc["vendor"] == 0x10de;
    let reflex = match profile["reflex"].as_str() {
        Some("boost") if nv => "boost",
        Some("on") if nv => "on",
        _ => "off",
    };
    let cache = match (pc["ram"].as_u64().unwrap_or(0), high_profile(profile, pc)) {
        (0..=14, _) => "0",
        (24.., true) => "512",
        (_, true) => "192",
        _ => "64",
    };
    let ram = pc["ram"].as_u64().unwrap_or(0);
    let video = pc["vram"].as_u64().unwrap_or(0);
    let gtx = pc["gpu"].as_str().is_some_and(|g| g.contains("GTX"));
    let small = gtx || (1..=6).contains(&video);
    let auto = profile["memory"] != "standard";
    let cache = if auto && ram >= 15 && (small || ram <= 16) {
        if small {
            "8"
        } else {
            "16"
        }
    } else {
        cache
    };
    if auto && (small || (15..=16).contains(&ram)) {
        c.env("LARP_ARENA_KEEP", if small { "32" } else { "64" });
    }
    if auto && !small && ram > 16 {
        c.env("LARP_ARENA_KEEP", "256");
    }
    if auto && (small || (1..=8).contains(&video)) {
        c.env("LARP_CARD_HEAP_MB", "32")
            .env("LARP_TEX_BLOCK_MB", "16");
    }
    c.env("LARP_REFLEX", reflex)
        .env(
            "LARP_DISPLAY_MODE",
            if profile["windowMode"] == "windowed" {
                "windowed"
            } else {
                "borderless"
            },
        )
        .env("LARP_INFLATE_CACHE_MB", cache)
        .env(
            "LARP_TEXTURE_DETAIL",
            match profile["textures"].as_str() {
                Some("Low") => "2",
                Some("Medium") => "1",
                _ => "0",
            },
        );
    for (k, key) in [
        ("draw", "LARP_DRAW_SCALE"),
        ("ped", "LARP_CROWD_DENSITY"),
        ("traffic", "LARP_TRAFFIC_DENSITY"),
    ] {
        c.env(
            key,
            format!("{}%", profile[k].as_u64().unwrap_or(100).clamp(20, 100)),
        );
    }
}
fn high_profile(profile: &Value, pc: &Value) -> bool {
    // The page warns about Pro and X on a small card. The choice stays the player's.
    let _ = pc;
    profile["series"] == "X" || profile["series"] == "Pro"
}
/// Put the PS5 Pro or the light engine settings in, or take ours back out. A
/// marker for each keeps other profiles from ever touching settings.ini.
fn detail_profile(root: &Path, pro: bool, light: bool) -> Result<()> {
    use crate::tuning::{detail_settings, LIGHT_DETAIL, PRO_DETAIL};
    let mut all = [
        ("user/ps5-pro.applied", PRO_DETAIL, pro && !light),
        ("user/light.applied", LIGHT_DETAIL, light),
    ];
    // What goes out goes first: both lists hold some of the same keys.
    all.sort_by_key(|(_, _, on)| *on);
    if all.iter().all(|(marker, _, on)| !on && !Path::new(marker).exists()) {
        return Ok(());
    }
    let dir = root.join("data/7952987A");
    fs::create_dir_all(&dir)?;
    let path = dir.join("settings.ini");
    let old = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let mut new = old.clone();
    for (marker, detail, on) in all {
        if on || Path::new(marker).exists() {
            new = detail_settings(&new, detail, on);
        }
    }
    if new != old {
        let tmp = dir.join("settings.ini.veyr");
        fs::write(&tmp, new)?;
        fs::rename(tmp, path)?;
    }
    for (marker, _, on) in all {
        if on {
            fs::write(marker, b"")?;
        } else if Path::new(marker).exists() {
            fs::remove_file(marker)?;
        }
    }
    Ok(())
}
fn scale_ratio(mode: &str) -> &'static str {
    match mode {
        "balanced" => "0.58",
        "performance" => "0.5",
        "ultra performance" => "0.3333333333333333",
        _ => "0.6666666666666666",
    }
}

/// `auto` follows the display and this PC: an even rate the card can hold,
/// halved for the display when one frame is generated to each.
fn cap(profile: &Value, pc: &Value, generating: bool) -> u64 {
    if profile["cap"] == "auto" {
        let key = if generating { "base2" } else { "base" };
        return pc[key].as_u64().unwrap_or(40).clamp(20, 240);
    }
    limit(profile)
}
/// The base rate for the steady rate the player chose, if one is chosen.
fn steady(profile: &Value, shown: u64) -> Option<u64> {
    let target = profile["steady"].as_u64().filter(|n| *n >= 20)?;
    Some(crate::tuning::steady_base(target, shown).unwrap_or(20))
}
#[test]
fn automatic_cap() {
    assert_eq!(steady(&json!({}), 2), None);
    assert_eq!(steady(&json!({"steady":0}), 1), None);
    assert_eq!(steady(&json!({"steady":120}), 3), Some(40));
    assert_eq!(steady(&json!({"steady":30}), 2), Some(20));
    let pc = json!({"base":40,"base2":30});
    assert_eq!(cap(&json!({"cap":"auto"}), &pc, true), 30);
    assert_eq!(cap(&json!({"cap":"auto"}), &pc, false), 40);
    assert_eq!(cap(&json!({"cap":"60"}), &pc, true), 60);
}
fn limit(profile: &Value) -> u64 {
    profile["cap"]
        .as_u64()
        .or_else(|| profile["cap"].as_str().and_then(|n| n.parse().ok()))
        .unwrap_or(60)
        .clamp(20, 240)
}
fn resolve(path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    if !p.is_absolute() {
        return None;
    }
    [p.to_path_buf(), p.join("game")].into_iter().find(|g| {
        [
            GAME,
            "common.rpf",
            "script.rpf",
            "levels.rpf",
            "shaders.rpf",
            "appdata0.rpf",
        ]
        .iter()
        .all(|n| g.join(n).is_file())
    })
}
/// Local drives only. A mapped network drive can block for a long time.
fn drives() -> Vec<PathBuf> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    ('C'..='Z')
        .map(|c| format!(r"{c}:\"))
        .filter(|root| {
            let wide: Vec<u16> = root.encode_utf16().chain([0]).collect();
            matches!(unsafe { GetDriveTypeW(wide.as_ptr()) }, 2 | 3)
        })
        .map(PathBuf::from)
        .collect()
}
/// Walks the folders level by level, nearest first, until the time is up.
fn search(roots: Vec<PathBuf>, depth: usize, limit: std::time::Duration) -> Option<PathBuf> {
    let from = Instant::now();
    let mut level = roots;
    for _ in 0..=depth {
        let mut next = Vec::new();
        for dir in level {
            if from.elapsed() > limit {
                return None;
            }
            if dir.join(GAME).is_file() {
                if let Some(found) = dir.to_str().and_then(resolve) {
                    return Some(found);
                }
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                let skip = name.starts_with(['$', '.'])
                    || ["windows", "programdata", "appdata", "node_modules", "system volume information", "windowsapps"]
                        .contains(&name.as_str());
                if !skip && e.file_type().is_ok_and(|t| t.is_dir()) {
                    next.push(e.path());
                }
            }
        }
        // Likely names first, so the usual places answer at once.
        next.sort_by_key(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
            !n.contains("game")
        });
        level = next;
    }
    None
}
fn find_game() -> Option<PathBuf> {
    let drives = drives();
    let parents = ["Games", "Game", "XboxGames", "Downloads", "Program Files", r"SteamLibrary\steamapps\common"];
    // Any folder one or two levels down in the usual places, whatever its name.
    drives
        .iter()
        .flat_map(|d| parents.iter().map(move |p| d.join(p)))
        .find_map(|p| search(vec![p], 2, std::time::Duration::from_secs(1)))
        .or_else(|| search(drives.clone(), 5, std::time::Duration::from_secs(10)))
}
#[test]
fn search_finds_a_nested_game_and_ignores_incomplete_ones() {
    let root = std::env::temp_dir().join(format!("veyr-search-{}", std::process::id()));
    let full = root.join("a/My copy/game");
    fs::create_dir_all(&full).unwrap();
    fs::create_dir_all(root.join("b")).unwrap();
    fs::write(root.join("b").join(GAME), b"").unwrap();
    for n in [GAME, "common.rpf", "script.rpf", "levels.rpf", "shaders.rpf", "appdata0.rpf"] {
        fs::write(full.join(n), b"").unwrap();
    }
    let t = std::time::Duration::from_secs(5);
    assert_eq!(search(vec![root.clone()], 4, t), Some(full));
    assert_eq!(search(vec![root.join("b")], 4, t), None);
    fs::remove_dir_all(root).unwrap();
}
unsafe fn pick_game() -> Option<String> {
    let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    d.SetOptions(FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST).ok()?;
    d.SetFileName(windows::core::w!("game_scarlett_master.exe")).ok()?;
    d.Show(None).ok()?;
    let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0.cast()));
    s
}
unsafe fn pick(h: HWND) -> Option<String> {
    let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
        .ok()?;
    d.Show(if h.0.is_null() { None } else { Some(h) }).ok()?;
    let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0.cast()));
    s
}
fn host() -> bool {
    Path::new(HOST).is_file()
        && include_str!("shaders.txt").lines().all(|name| {
            Path::new("engine/shader-replace")
                .join(name)
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() > 0)
        })
}
fn statuses() -> Value {
    let mut v = json!({"host":host(),"vc":install::vc()});
    for x in install::packages() {
        v[x["id"].as_str().unwrap()] = json!(install::ready(&x));
    }
    v
}
fn prefs() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Veyr/launcher.json"))
}
fn save(v: &Value) -> Result<()> {
    if testing() {
        return Ok(());
    }
    fs::write("user/profile.tmp", serde_json::to_vec_pretty(v)?)?;
    fs::rename("user/profile.tmp", "user/profile.json")?;
    if v["setup"] == true {
        if let Some(p) = prefs() {
            let _ = fs::create_dir_all(p.parent().unwrap());
            let _ = fs::write(p, json!({"lang":v["lang"],"setup":true}).to_string());
        }
    }
    Ok(())
}
fn memory_sample(log: &str) -> Option<Value> {
    let log = &crate::tuning::plain(log);
    log.lines().rev().filter(|l|l.contains("card memory summary")).find_map(|l|{
 let field=|k:&str|l.split_whitespace().find_map(|v| v.strip_prefix(k)?.parse::<u64>().ok());
 Some(json!({"ram":field("ram_mb=")?,"card":field("card_mb=")?,"budget":field("budget_mb=")}))
 })
}
fn previous_memory() -> Option<Value> {
    use std::io::{Seek, SeekFrom};
    let mut file = fs::File::open("user/session.log").ok()?;
    file.seek(SeekFrom::Start(
        file.metadata().ok()?.len().saturating_sub(65536),
    ))
    .ok()?;
    let mut bytes = Vec::new();
    file.take(65536).read_to_end(&mut bytes).ok()?;
    memory_sample(&String::from_utf8_lossy(&bytes))
}
#[test]
fn last_complete_memory_sample() {
    let m=memory_sample("card memory summary ram_mb=500 card_mb=200\ncard memory summary pc_ram_mb=23 ram_mb=444 card_mb=128 budget_mb=4096\ncard memory summary ram_mb=8").unwrap();
    assert_eq!(m, json!({"ram":444,"card":128,"budget":4096}));
    assert!(memory_sample("ram_mb=1 card_mb=5").is_none());
}
/// What the last session measured, for the home page. Reads the last 16 MB.
fn last_session() -> Value {
    use std::io::{Seek, SeekFrom};
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = fs::File::open("user/session.log")?;
        let start = file.metadata()?.len().saturating_sub(16 << 20);
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let Ok(bytes) = read() else {
        return Value::Null;
    };
    let s = crate::tuning::session(&String::from_utf8_lossy(&bytes));
    if s.fps.is_empty() {
        return Value::Null;
    }
    // What it ran with, so the page can tell whether it says anything about the settings now.
    let run = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)])
        .lines()
        .find_map(|l| l.strip_prefix("Veyr launch request: ").map(str::to_owned));
    json!({"run":run,"fps":s.fps,"p99":s.p99_ms,"hitches":s.hitches,"lists":s.lists,"shaders":s.shaders,"other":s.other,"free":s.free_mb})
}
pub struct State {
    session: Value,
    previous: Option<Value>,
    profile: Value,
    pc: Value,
    installed: Value,
    game: Option<Child>,
    channel: mpsc::Receiver<Value>,
    tx: mpsc::Sender<Value>,
    job: Option<install::Stop>,
    last: Instant,
}
impl State {
    pub fn new() -> Self {
        if !testing() {
            install::reuse_local();
        }
        let _ = fs::create_dir_all("user");
        let mut profile: Value = fs::read(if testing() {
            "user/test-profile.json"
        } else {
            "user/profile.json"
        })
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .filter(Value::is_object)
        .unwrap_or(json!({}));
        if !testing() && profile["lang"].is_null() {
            if let Some(p) = prefs() {
                if let Some(v) = fs::read(p)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                {
                    profile["lang"] = v["lang"].clone();
                    profile["setup"] = v["setup"].clone();
                }
            }
        }
        if profile["folder"].is_null() {
            profile["setup"] = json!(false);
            profile["folder"] = json!(["C", "D", "E", "F"]
                .into_iter()
                .find_map(|drive| search(vec![PathBuf::from(format!(r"{drive}:\Games"))], 2, std::time::Duration::from_millis(300)))
                .unwrap_or_default());
        }
        let (tx, channel) = mpsc::channel();
        Self {
            profile,
            previous: previous_memory(),
            session: last_session(),
            pc: detect(),
            installed: statuses(),
            game: None,
            channel,
            tx,
            job: None,
            last: Instant::now(),
        }
    }
    pub fn cancel(&self) {
        if let Some(stop) = &self.job {
            stop.store(true, Ordering::Relaxed)
        }
    }
    fn info(&self) -> Value {
        json!({"event":"info","features":["xess","autocap","unlocker","cap240","steady","light"],"session":self.session,"library":crate::library::summary(),"previous":self.previous,"shaderCache":crate::cache::summary(),"pc":self.pc,"settings":self.profile,"installed":self.installed,"testing":std::env::args().any(|a|a=="--ui-test"),"testpage":if testing(){std::env::args().nth(2)}else{None},"game":self.game.is_some(),"valid":resolve(self.profile["folder"].as_str().unwrap_or("")).is_some()})
    }
    pub fn handle(&mut self, v: Value, h: HWND) -> Option<Value> {
        let fail = |s: &str| Some(json!({"event":"error","message":s}));
        match v["op"].as_str()? {
            "info" => return Some(self.info()),
            "catalog" => {
                return Some(json!({"event":"catalog","library":crate::library::summary()}))
            }
            "copySlots" => {
                if self.game.is_some() || self.job.is_some() {
                    return fail("Busy");
                }
                let path = if v["manual"] == true {
                    match crate::library::manual(PathBuf::from(unsafe { pick(h) }?)) {
                        Ok(p) => p,
                        Err(_) => return fail("No compatible saves"),
                    }
                } else {
                    let Some((_, p)) = crate::library::sources()
                        .into_iter()
                        .find(|(_, p)| v["path"] == json!(p))
                    else {
                        return fail("No compatible saves");
                    };
                    p
                };
                match crate::library::import(&path, &crate::library::target()) {
                    Ok(count) => {
                        return Some(
                            json!({"event":"catalog","copied":count,"library":crate::library::summary()}),
                        )
                    }
                    Err(_) => return fail("Save import failed"),
                }
            }
            "detect" => {
                if let Some(p) = find_game() {
                    self.profile["folder"] = json!(p);
                    if save(&self.profile).is_err() {
                        return fail("Cannot save profile");
                    }
                }
                return Some(self.info());
            }
            "pick" => {
                let path = if v["exe"] == true {
                    let file = PathBuf::from(unsafe { pick_game() }?);
                    file.parent()?.to_string_lossy().into_owned()
                } else {
                    unsafe { pick(h) }?
                };
                let within = || search(vec![PathBuf::from(&path)], 3, std::time::Duration::from_secs(5));
                let Some(p) = resolve(&path).or_else(within) else {
                    return fail("Game files incomplete");
                };
                self.profile["folder"] = json!(p);
                if save(&self.profile).is_err() {
                    return fail("Cannot save profile");
                }
                return Some(self.info());
            }
            "save" => {
                if v["data"].is_object() {
                    let folder = self.profile["folder"].clone();
                    self.profile = v["data"].clone();
                    self.profile["folder"] = folder;
                    if save(&self.profile).is_err() {
                        return fail("Cannot save profile");
                    }
                }
            }
            "cancel" => self.cancel(),
            "import" => {
                if self.game.is_some() || self.job.is_some() {
                    return fail("Busy");
                }
                let Some(path) = (unsafe { pick(h) }) else {
                    return None;
                };
                let base = PathBuf::from(path);
                let mut n = 0;
                for x in install::packages() {
                    if install::ready(&x) {
                        continue;
                    }
                    let dir = base.join(x["folder"].as_str()?);
                    for item in x["items"].as_array()? {
                        let name = item["name"].as_str()?;
                        let source = if dir.join(name).is_file() {
                            dir.join(name)
                        } else {
                            base.join(name)
                        };
                        if install::matches_file(&source, item) {
                            let dest = install::path(&x);
                            let _ = fs::create_dir_all(&dest);
                            let tmp = dest.join(format!("{name}.part"));
                            if fs::copy(source, &tmp).is_ok()
                                && install::matches_file(&tmp, item)
                                && fs::rename(&tmp, dest.join(name)).is_ok()
                            {
                                n += 1
                            }
                            let _ = fs::remove_file(tmp);
                        }
                    }
                }
                self.installed = statuses();
                return Some(json!({"event":"end","installed":self.installed,"imported":n}));
            }
            "install" => {
                if self.game.is_some() || self.job.is_some() {
                    return fail("Another task is running");
                }
                let id = v["id"].clone();
                if self.installed[id.as_str()?] == true {
                    return fail("Already installed");
                }
                let pkg = if id == "vc" {
                    json!({"id":"vc"})
                } else {
                    install::packages().into_iter().find(|x| x["id"] == id)?
                };
                let stop = Arc::new(AtomicBool::new(false));
                self.job = Some(stop.clone());
                let tx = self.tx.clone();
                thread::spawn(move || {
                    let error = install::run(&pkg, &stop, &tx).err().map(|e| e.to_string());
                    let _ = tx.send(json!({"event":"end","error":error,"installed":statuses()}));
                });
            }
            "rescan" => {
                self.installed = statuses();
                return Some(self.info());
            }
            "play" => {
                if self.profile["setup"] != true
                    || !["host", "agility", "vc"]
                        .iter()
                        .all(|i| self.installed[*i] == true)
                {
                    return fail("Setup required");
                }
                if let Err(e) = self.launch() {
                    return fail(&e.to_string());
                }
                return Some(self.info());
            }
            "mods" | "logs" | "saves" => {
                let dir = if v["op"] == "saves" {
                    "engine/data/7952987A/saves"
                } else if v["op"] == "mods" {
                    "engine/mods"
                } else {
                    "user"
                };
                let _ = fs::create_dir_all(dir);
                if let Ok(p) = fs::canonicalize(dir) {
                    let _ = Command::new(
                        install::system("explorer.exe")
                            .parent()?
                            .parent()?
                            .join("explorer.exe"),
                    )
                    .arg(p.to_string_lossy().trim_start_matches(r"\\?\"))
                    .spawn();
                }
            }
            _ => {}
        }
        None
    }
    pub fn launch(&mut self) -> Result<()> {
        if self.job.is_some() || self.game.is_some() {
            return Err("Busy".into());
        }
        let folder = resolve(self.profile["folder"].as_str().unwrap_or(""))
            .ok_or("Choose the game folder")?;
        if self.pc["ram"].as_u64().unwrap_or(0) < 16
            || self.pc["vram"].as_u64().unwrap_or(0) < 6
            || !(self.pc["vendor"] == 0x1002
                || self.pc["gpu"]
                    .as_str()
                    .is_some_and(|g| g.contains("RTX") || g.contains("GTX 16")))
        {
            return Err(
                "Requires AMD Radeon, NVIDIA RTX or GTX 16 with at least 6 GB VRAM and 16 GB RAM"
                    .into(),
            );
        }
        if !host() {
            return Err("Extract the whole Veyr archive, including engine".into());
        }
        if self.installed["agility"] != true || !install::vc() {
            return Err("Install Direct3D 12 Agility and Visual C++ first".into());
        }
        let slots = crate::library::target();
        if slots.is_dir() && crate::library::needs_repair(&slots) {
            crate::library::import(&slots, &slots)?;
        }
        let root = std::env::current_dir()?.join("engine");
        let mut c = Command::new(root.join("veyr-host.exe"));
        c.current_dir(&root)
            .arg("run")
            .arg(folder.join(GAME))
            .args([
                "--execute",
                "--console",
                if high_profile(&self.profile, &self.pc) {
                    "series-x"
                } else {
                    "series-s"
                },
            ])
            .creation_flags(0x08000000);
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("LARP_") {
                c.env_remove(name);
            }
        }
        for (name, path) in [
            ("DATA_DIR", "data"),
            ("MODS_DIR", "mods"),
            ("SHADER_REPLACE", "shader-replace"),
        ] {
            fs::create_dir_all(root.join(path))?;
            c.env(format!("LARP_{name}"), root.join(path));
        }
        if self.profile["disableMods"] == true {
            c.env("LARP_NO_MODS", "1");
        }
        // Our own threads translate the game's draw commands. The other way
        // round (an option until 0.9.8) left an RTX 3060 Ti half idle and cost
        // about a quarter of the frame rate at 4,500 draws.
        c.env("LARP_DEFER_LISTS", "1")
            .env("LARP_CARD_CLOCK", "1")
            .env("LARP_OVERLAY_THEME", "veyr");
        crate::cache::configure(&mut c, &self.profile, &self.pc)?;
        let choice = |k: &str, opts: &[&str]| {
            self.profile[k]
                .as_str()
                .filter(|s| opts.contains(s))
                .unwrap_or(opts[0])
                .to_owned()
        };
        let res = choice(
            "resolution",
            &["1920x1080", "1280x720", "2560x1440", "3840x2160"],
        );
        let mut up = choice("scale", &["off", "dlss", "fsr"]);
        graphics(&mut c, &self.profile, &self.pc);
        if self.installed[&up] != true
            || (up == "dlss"
                && (self.pc["vendor"] != 0x10de
                    || !self.pc["gpu"].as_str().unwrap_or("").contains("RTX")))
        {
            up = "off".to_string();
        }
        let fg = choice("fg", &["off", "fsr", "xess", "2x", "3x", "4x"]);
        let gpu = self.pc["gpu"].as_str().unwrap_or("");
        let frames = crate::tuning::frame_plan(
            &fg,
            gpu,
            up != "off",
            crate::tuning::Installed {
                streamline: self.installed["streamline"] == true,
                fsr: self.installed["fsr"] == true,
                xess: self.installed["xess"] == true,
                unlocker: self.installed["mfg"] == true,
                int8: self.installed["int8"] == true && self.profile["int8"] != false,
            },
        );
        let (maker, rate) = (frames.maker, frames.rate);
        if frames.int8 {
            c.env("LARP_DLSS_INT8", "auto-precision")
                .env("LARP_DLSS_INT8_FG", "1")
                .env("LARP_DLSS_INT8_DIR", root.join("dlss-int8"));
        }
        if frames.unlocker {
            c.env("LARP_MFG_UNLOCKER", root.join("mfg/MFGUnlocker.dll"));
            // Veyr sets the rate itself: keep the unlocker's own first-run menu closed.
            let ini = root.join("RTX40MFG-UI.ini");
            if !ini.exists() {
                fs::write(ini, "[Overlay]\r\nFirstLaunchMenuShown=1\r\n")?;
            }
        }
        let light = self.profile["light"] == true;
        detail_profile(&root, self.profile["series"] == "Pro", light)?;
        let shown = match rate {
            "2x" => 2,
            "3x" => 3,
            "4x" => 4,
            _ => 1,
        };
        let base = steady(&self.profile, shown)
            .unwrap_or_else(|| cap(&self.profile, &self.pc, rate != "off"));
        for (key, dir) in [
            ("DLSS_PATH", "dlss"),
            ("FSR_PATH", "fsr"),
            ("STREAMLINE_DIR", "streamline"),
            ("XESS_PATH", "xess"),
        ] {
            if self.installed[dir] == true
                || (dir == "dlss"
                    && (self.installed["rr"] == true || self.installed["warp"] == true))
            {
                c.env(format!("LARP_{key}"), root.join(dir));
            }
        }
        // Up to 8 GB of unpacked game data on the disk, written during play. It gained nothing here.
        c.env("LARP_DSTORAGE_STORE_ZLIB", "0");
        // No gain when measured, both of them.
        c.env("VEYR_BUFFER_AHEAD", "0");
        c.env("VEYR_TITLE_PRIORITIES", "0");
        // The title's constants go straight into the card's memory, so the card no longer
        // waits for the copy queue before every submission: 38 FPS against 35 in the city
        // on an RTX 3060 Ti with an i7-12700F. On 6 cores the copies were measured faster,
        // and a card without resizable BAR falls back to them by itself.
        if self.pc["vendor"] == 0x10de && self.pc["threads"].as_u64().unwrap_or(0) >= 16 {
            c.env("LARP_HEAP_DIRECT", "auto");
        }
        // The same switch: background work waits, and short frames are held to the usual pace.
        // 80 and not the engine's 60: the parked city scene on an RTX 3060 Ti kept its 34 FPS
        // and the frame times moved less (95th percentile 33 ms against 36).
        c.env("VEYR_SMOOTH", if self.profile["pacing"] == false { "0" } else { "80" });
        c.env(
            "VEYR_PACING",
            if self.profile["pacing"] == false {
                "0"
            } else {
                "1"
            },
        )
        .env("LARP_FRAME_RATE", base.to_string())
        .env("LARP_GAME_DIR", &folder)
        .env("LARP_RESOLUTION", &res)
        .env("LARP_UPSCALER", &up)
        .env(
            "LARP_PERF_OVERLAY",
            if self.profile["hud"] == false {
                "off"
            } else {
                "mini"
            },
        )
        .env("VEYR_FRAME_GENERATOR", maker)
        .env("VEYR_FRAME_GENERATION", rate);
        if rate != "off" {
            // The dark corners belong to the screen. A generator takes them for part of the
            // scene and drags their edge along the road at speed.
            for key in ["LARP_VIGNETTE", "LARP_AIM_VIGNETTE", "LARP_DARK_EDGES"] {
                c.env(key, "off");
            }
        }
        if up != "off" {
            c.env(
                "LARP_UPSCALER_SCALE",
                scale_ratio(self.profile["quality"].as_str().unwrap_or("quality")),
            );
        }
        let plan = crate::cache::plan(&mut c, &self.pc, &self.profile);
        // Keep one previous session for comparing hitches, even if the UI exits before the game.
        let log = Path::new("user/session.log");
        if log.is_file() {
            fs::rename(log, "user/session.previous.log")?;
        }
        let mut f = fs::File::create(log)?;
        use std::io::Write;
        writeln!(f, "Veyr start {}", plan)?;
        let ratio = if up == "off" {
            "default"
        } else {
            scale_ratio(self.profile["quality"].as_str().unwrap_or("quality"))
        };
        let generator = if rate == "off" { "off" } else { maker };
        writeln!(f, "Veyr launch request: resolution={res} upscaler={up} scale={ratio} generator={generator} rate={rate} base={base} light={light}")?;
        c.stdout(Stdio::from(f.try_clone()?)).stderr(Stdio::from(f));
        self.game = Some(c.spawn()?);
        Ok(())
    }
    /// Whether the game this launcher started is still running.
    pub fn playing(&mut self) -> bool {
        self.game
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }
    /// The running game's process, for its window.
    pub fn game_pid(&mut self) -> Option<u32> {
        if self.playing() { self.game.as_ref().map(Child::id) } else { None }
    }
    /// Whether a download or import is under way.
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn poll(&mut self) -> Option<Value> {
        if let Ok(v) = self.channel.try_recv() {
            if v["event"] == "end" {
                self.job = None;
                self.installed = v["installed"].clone();
            }
            return Some(v);
        }
        if self.last.elapsed().as_millis() < 750 {
            return None;
        }
        self.last = Instant::now();
        if let Some(child) = &mut self.game {
            if let Ok(Some(exit)) = child.try_wait() {
                self.game = None;
                self.session = last_session();
                self.previous = previous_memory();
                return Some(json!({"event":"exit","code":exit.code(),"session":self.session,"shaderCache":crate::cache::summary()}));
            }
            let mut f = fs::File::open("user/session.log").ok()?;
            use std::io::{Seek, SeekFrom};
            let _ = f.seek(SeekFrom::Start(
                f.metadata().ok()?.len().saturating_sub(32768),
            ));
            let mut b = Vec::new();
            f.read_to_end(&mut b).ok()?;
            let t = String::from_utf8_lossy(&b);
            let mut frame = latest_frame(&t)?;
            frame["releaseUI"] = json!(frame["value"].as_f64().unwrap_or_default() > 0.0);
            return Some(frame);
        }
        None
    }
}

fn latest_frame(log: &str) -> Option<Value> {
    let log = &crate::tuning::plain(log);
    log.lines().rev().find_map(|line| {
        let row = line.split_once("larp_gpu::host: ")?.1;
        let fps = row.split_once(" fps,")?.0.parse::<f32>().ok()?;
        if !fps.is_finite() || fps < 0.0 {
            return None;
        }
        let pending = row
            .split_once(" being made)")
            .and_then(|(s, _)| s.rsplit_once('('))
            .and_then(|(_, num)| num.parse::<u64>().ok());
        Some(json!({"event":"fps","value":fps,"pending":pending}))
    })
}
#[test]
fn logs_use_the_latest_complete_host_sample() {
    let line =
        "INFO larp_gpu::host: 59.9 fps, 16.7 ms/frame 0 without a host pipeline (2132 being made)";
    let r = latest_frame(line).unwrap();
    assert_eq!(r["pending"], 2132);
    let newer = latest_frame(&format!(
        "{line}\nINFO larp_gpu::host: 60.0 fps, 16.6 ms/frame"
    ))
    .unwrap();
    assert!(newer["pending"].is_null());
    assert!(latest_frame("unrelated: 30 fps,").is_none());
    let coloured = "\u{1b}[2mlarp_gpu::host\u{1b}[0m\u{1b}[2m:\u{1b}[0m 36.1 fps, 27.7 ms/frame";
    assert_eq!(latest_frame(coloured).unwrap()["event"], "fps");
}
#[cfg(test)]
mod tests {
    #[test]
    fn memory_profiles() {
        for (gpu, vram, ram, mode, cache, arena, texture) in [
            ("GTX 1660 Ti", 6, 16, "auto", "8", Some("32"), Some("16")),
            ("RTX 3060 Ti", 8, 16, "auto", "16", Some("64"), Some("16")),
            ("RTX 3060 Ti", 8, 16, "standard", "64", None, None),
            ("RX 6600", 8, 32, "auto", "64", Some("256"), Some("16")),
            ("RTX 4080", 16, 32, "auto", "64", Some("256"), None),
        ] {
            let mut c = Command::new("test");
            graphics(
                &mut c,
                &json!({"memory":mode,"series":"S"}),
                &json!({"gpu":gpu,"ram":ram,"vram":vram}),
            );
            for (k, want) in [
                ("LARP_INFLATE_CACHE_MB", Some(cache)),
                ("LARP_ARENA_KEEP", arena),
                ("LARP_TEX_BLOCK_MB", texture),
            ] {
                assert_eq!(
                    c.get_envs()
                        .find(|(a, _)| a == &k)
                        .and_then(|(_, b)| b)
                        .and_then(|b| b.to_str()),
                    want
                );
            }
        }
    }
    #[test]
    fn graphics_modes() {
        for (v, series, mode, reflex, cache) in [
            (0x1002, "S", "borderless", "off", "64"),
            (0x10de, "X", "windowed", "boost", "512"),
        ] {
            let mut c = Command::new("test");
            graphics(
                &mut c,
                &json!({"windowMode":mode,"series":series,"reflex":"boost","draw":77,"textures":"Medium"}),
                &json!({"vendor":v,"ram":32}),
            );
            for (k, w) in [
                ("LARP_DISPLAY_MODE", mode),
                ("LARP_INFLATE_CACHE_MB", cache),
                ("LARP_REFLEX", reflex),
                ("LARP_DRAW_SCALE", "77%"),
                ("LARP_TEXTURE_DETAIL", "1"),
            ] {
                assert!(c.get_envs().any(|(a, b)| a == k && b.unwrap() == w));
            }
        }
    }
    use super::*;
    #[test]
    fn numeric_scales() {
        for (m, n) in [
            ("quality", 2.0 / 3.0),
            ("balanced", 0.58),
            ("performance", 0.5),
            ("ultra performance", 1.0 / 3.0),
        ] {
            assert_eq!(scale_ratio(m).parse::<f64>().unwrap(), n);
        }
    }
    #[test]
    fn cap_bounds() {
        for (n, v) in [(0, 20), (30, 30), (120, 120), (144, 144), (240, 240), (500, 240)] {
            assert_eq!(limit(&json!({"cap":n})), v);
        }
        assert_eq!(
            limit(
                &json!({"cap":"120","reflex":"on","series":"S","windowMode":"windowed","textures":"Medium","draw":80,"ped":70,"traffic":60})
            ),
            120
        );
        assert_eq!(limit(&json!({})), 60);
    }
    #[test]
    fn components() {
        let packages = install::packages();
        assert_eq!(packages.len(), 10);
        for name in ["rr", "warp"] {
            let pkg = packages.iter().find(|p| p["id"] == name).unwrap();
            assert_eq!(pkg["folder"], "dlss");
            assert_eq!(pkg["items"][0]["sha"].as_str().unwrap().len(), 64);
        }
        assert!(install::packages()
            .iter()
            .filter(|x| x["id"] == "agility")
            .all(install::ready));
        assert!(host());
        assert!(!resolve("").is_some());
        assert!(!resolve("C:\\Windows").is_some());
    }
    #[test]
    fn cancel_before_request() {
        let stop = Arc::new(AtomicBool::new(true));
        let (tx, _) = mpsc::channel();
        let p = install::packages()
            .into_iter()
            .find(|p| p["id"] == "fsr")
            .unwrap();
        assert_eq!(
            install::run(&p, &stop, &tx).unwrap_err().to_string(),
            "Cancelled"
        );
    }
    #[test]
    #[ignore]
    fn session() {
        let mut state = State::new();
        state.profile = json!({"folder":std::env::var("VEYR_TEST_GAME").unwrap_or_default(),"pacing":true,"scale":"off","fg":"off","resolution":"1920x1080","hud":true,"cap":"120","reflex":"on","series":"S","windowMode":"windowed","textures":"Medium","draw":80,"ped":70,"traffic":60});
        state.profile["warm"] = json!(std::env::var("VEYR_TEST_WARM").unwrap_or_default());
        if std::env::var("VEYR_TEST_X").as_deref() == Ok("1") {
            state.profile["series"] = json!("X");
        }
        if std::env::var("VEYR_TEST_STEADY").as_deref() == Ok("1") {
            for (k, v) in [("light", json!(true)), ("steady", json!(60)), ("cap", json!("60")), ("fg", json!("fsr")), ("scale", json!("fsr"))] {
                state.profile[k] = v;
            }
        }
        state.launch().unwrap();
        let mut proc = state.game.take().unwrap();
        let start = Instant::now();
        let mut title = String::new();
        unsafe extern "system" fn find(w: HWND, p: LPARAM) -> windows::core::BOOL {
            let x = &mut *(p.0 as *mut (u32, String));
            let mut id = 0;
            GetWindowThreadProcessId(w, Some(&mut id));
            if id == x.0 && IsWindowVisible(w).as_bool() {
                let mut b = [0u16; 256];
                let n = GetWindowTextW(w, &mut b);
                let caption = String::from_utf16_lossy(&b[..n as usize]);
                if caption.contains("Americas") {
                    x.1 = caption;
                }
            }
            windows::core::BOOL(1)
        }
        while start.elapsed().as_secs() < 40 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            if let Some(status) = proc.try_wait().unwrap() {
                panic!("Host exited {status}")
            }
            let mut x = (proc.id(), String::new());
            unsafe {
                let _ = EnumWindows(Some(find), LPARAM((&mut x as *mut (u32, String)) as isize));
            }
            if !x.1.is_empty() {
                title = x.1
            }
            if title.starts_with("Americas | Veyr, ") && start.elapsed().as_secs() > 24 {
                break;
            }
        }
        println!("Observed title {title:?}");
        unsafe {
            let _ = EnumWindows(Some(close), LPARAM(proc.id() as isize));
        }
        unsafe extern "system" fn close(w: HWND, p: LPARAM) -> windows::core::BOOL {
            let mut id = 0;
            GetWindowThreadProcessId(w, Some(&mut id));
            if id == p.0 as u32 && IsWindowVisible(w).as_bool() {
                let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            windows::core::BOOL(1)
        }
        for _ in 0..10 {
            if proc.try_wait().unwrap().is_some() {
                break;
            }
            thread::sleep(std::time::Duration::from_secs(1));
        }
        assert!(
            title.starts_with("Americas | Veyr, ")
                && title.contains(" FPS, GPU ")
                && title.contains("%, CPU ")
                && title.ends_with("%"),
            "{title}"
        );
    }
}
