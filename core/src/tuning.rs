//! Launch policy and session-log reading. Plain std only, so every rule here
//! can be tested without a GPU, the game or Windows.
use std::borrow::Cow;

/// The host's log carries terminal colours (`write_failed ESC[0m ESC[2m= ESC[0m0`),
/// so a literal search for `write_failed=0` never matched and a finished shader
/// cache was never accepted. Read every line through this.
pub fn plain(s: &str) -> Cow<'_, str> {
    if !s.contains('\u{1b}') {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
        } else if chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
    }
    Cow::Owned(out)
}

/// GeForce RTX generation: 20, 30, 40 or 50. Workstation names map to the
/// generation whose frame-generation hardware they share.
pub fn rtx_series(gpu: &str) -> Option<u32> {
    let rest = gpu.split_once("RTX")?.1.trim_start();
    if gpu.contains("Blackwell") {
        return Some(50);
    }
    if gpu.contains("Ada") {
        return Some(40);
    }
    if gpu.contains("Quadro") {
        return Some(20);
    }
    if rest.starts_with('A') {
        return Some(30);
    }
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    match (digits.len(), digits.get(..2)?) {
        (4, "20") => Some(20),
        (4, "30") => Some(30),
        (4, "40") => Some(40),
        (4, "50") => Some(50),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Installed {
    pub streamline: bool,
    pub fsr: bool,
    pub xess: bool,
    pub unlocker: bool,
    /// The INT8 package, which has a frame generator of its own.
    pub int8: bool,
}

/// What generates frames in this run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FramePlan {
    pub maker: &'static str,
    pub rate: &'static str,
    /// Load the frame-generation unlocker, which RTX 20/30 need for any DLSS
    /// rate and RTX 40 for 3x and 4x.
    pub unlocker: bool,
    /// RTX 20/30 with the INT8 package: it generates the frames. It and the
    /// unlocker both hook NGX and crash together, so never both.
    pub int8: bool,
}

/// The generator and multiplier that will really run. Missing packages fall
/// back to a generator that is there, never to a rate that is not.
pub fn frame_plan(asked: &str, gpu: &str, upscaler: bool, have: Installed) -> FramePlan {
    let plan = |maker, rate| FramePlan { maker, rate, unlocker: false, int8: false };
    if !upscaler || !matches!(asked, "fsr" | "xess" | "2x" | "3x" | "4x") {
        return plan("fsr", "off");
    }
    if asked == "xess" && have.xess {
        return plan("xess", "2x");
    }
    let rate = match asked {
        "2x" => Some("2x"),
        "3x" => Some("3x"),
        "4x" => Some("4x"),
        _ => None,
    };
    if let (Some(rate), Some(series), true) = (rate, rtx_series(gpu), have.streamline) {
        match series {
            50 => return plan("dlss", rate),
            40 if rate == "2x" => return plan("dlss", rate),
            20 | 30 if have.int8 => return FramePlan { maker: "dlss", rate, unlocker: false, int8: true },
            _ if have.unlocker => return FramePlan { maker: "dlss", rate, unlocker: true, int8: false },
            40 => return plan("dlss", "2x"),
            _ => {}
        }
    }
    if have.fsr {
        plan("fsr", "2x")
    } else if have.xess {
        plan("xess", "2x")
    } else {
        plan("fsr", "off")
    }
}

/// The PS5 Pro profile: Series X with these engine settings, as VODKA 0.8.1
/// defines it (graphics-presets.ts, adapted there from Tequila 0.3.0 and
/// larp-more-better 0.6.3, GPL-3.0).
pub const PRO_DETAIL: &[(&str, &str)] = &[
    ("bvh_quality", "ultra"),
    ("rt_directional_shadows", "low"),
    ("rt_lod_light_shadows", "on"),
    ("rt_dynamic_shadows", "on"),
    ("global_illumination_quality", "high"),
    ("reflection_quality", "high"),
    ("mirror_quality", "high"),
    ("directional_shadow_quality", "high"),
    ("local_shadow_quality", "high"),
    ("shadow_soft_shadows", "high"),
    ("directional_screen_space_shadow_quality", "2"),
    ("lighting_quality", "high"),
    ("particle_quality", "high"),
    ("subsurface_scatter_quality", "high"),
    ("tessellation", "high"),
    ("texture_quality", "high"),
    ("volumetrics_quality", "medium"),
    ("water_quality", "high"),
    ("async_compute_enabled", "on"),
    ("damage_models_enabled", "on"),
    ("decal_quality", "high"),
    ("decoration_resolution_shift", "0"),
    ("deepsurface_quality", "high"),
    ("fur_display_quality", "high"),
    ("hair_gpu_memory_budget", "high"),
    ("hair_simulation_quality", "high"),
    ("texture_streaming_quality", "medium"),
    ("ped_max_texture_quality", "high"),
    ("ped_prop_max_texture_quality", "high"),
    ("pom_quality", "high"),
    ("shadow_alpha_shadow_quality", "high"),
    ("shadow_alpha_tinted_shadows", "on"),
    ("shadow_grass_shadows", "high"),
    ("shadow_long_shadows", "on"),
    ("shadow_particle_shadows", "on"),
    ("tree_tessellation_enabled", "off"),
    ("vehicle_max_texture_quality", "ultra"),
    ("vehicle_hd_count", "2"),
    ("volumetrics_lighting_quality", "medium"),
    ("volumetrics_raymarch_resolution_unclamped", "on"),
    ("water_lighting_quality", "high"),
    ("water_simulation_quality", "high"),
    ("water_surface_wave_sim_quality", "high"),
    ("weapon_max_texture_quality", "medium"),
    ("map_msaa", "on"),
    ("vrs_enabled", "on"),
    ("timecycle_quality", "medium"),
];

/// The "Optimize for weaker GPUs" switch: what the title draws at the least
/// cost, with the picture still readable. Shadows and reflections go down, the
/// world keeps its shape.
pub const LIGHT_DETAIL: &[(&str, &str)] = &[
    ("directional_shadow_quality", "low"),
    ("global_illumination_quality", "low"),
    ("local_shadow_quality", "low"),
    ("mirror_quality", "low"),
    ("particle_quality", "low"),
    ("reflection_quality", "low"),
    ("subsurface_scatter_quality", "low"),
    ("volumetrics_quality", "low"),
    ("water_quality", "low"),
    ("deepsurface_quality", "low"),
    ("directional_screen_space_shadow_quality", "0"),
    ("fur_display_quality", "low"),
    ("hair_simulation_quality", "low"),
    ("pom_quality", "low"),
    ("shadow_alpha_shadow_quality", "low"),
    ("shadow_grass_shadows", "low"),
    ("shadow_long_shadows", "off"),
    ("shadow_particle_shadows", "off"),
    ("shadow_soft_shadows", "low"),
    ("volumetrics_lighting_quality", "low"),
    ("water_lighting_quality", "low"),
    ("water_simulation_quality", "low"),
    ("bvh_quality", "low"),
    ("rt_directional_shadows", "low"),
    ("rt_local_shadows", "low"),
    ("rt_lod_light_shadows", "off"),
    ("rt_dynamic_shadows", "off"),
    ("ssro_sample_count", "1"),
    ("water_reflection_ssr", "off"),
    ("lighting_quality", "low"),
    ("tessellation", "low"),
    ("decal_quality", "low"),
    ("grass_lod", "0.5"),
    ("lod_scale", "0.5"),
    ("small_cull_threshold", "2"),
    ("tree_quality", "low"),
    ("tree_tessellation_enabled", "off"),
    ("imposter_quality", "low"),
    ("vehicle_hd_count", "1"),
];

/// The base rate behind a steady `target` on screen, when each rendered frame
/// is shown as `times` frames. `None` when that leaves too few rendered ones.
pub fn steady_base(target: u64, times: u64) -> Option<u64> {
    let base = target.min(240) / times.max(1);
    (base >= 20).then_some(base)
}

/// `ini` (the host's settings.ini) with the settings of `detail` put in, or
/// taken back to default. A value the player changed in F10 is not ours to reset.
pub fn detail_settings(ini: &str, detail: &[(&str, &str)], on: bool) -> String {
    let end = if ini.contains("\r\n") { "\r\n" } else { "\n" };
    let mut left: Vec<&(&str, &str)> = detail.iter().collect();
    let mut out = String::with_capacity(ini.len() + 2048);
    for line in ini.lines() {
        let found = line.split_once('=').and_then(|(key, value)| {
            let key = key.trim();
            let at = left.iter().position(|(name, _)| *name == key)?;
            Some((left.remove(at), value.trim()))
        });
        match found {
            Some(((key, pro), _)) if on => out.push_str(&format!("{key} = {pro}")),
            Some(((key, pro), value)) if value.eq_ignore_ascii_case(pro) => out.push_str(&format!("{key} = default")),
            _ => out.push_str(line),
        }
        out.push_str(end);
    }
    if on {
        for (key, pro) in left {
            out.push_str(&format!("{key} = {pro}{end}"));
        }
    }
    out
}

/// `all` keeps about 48,000 pipelines resident. On a 16 GB PC that left under
/// 2 GB of commit during play. `auto` is the engine's own Windows default.
pub fn preload(ram_gb: u64) -> &'static str {
    if ram_gb >= 28 { "all" } else { "auto" }
}

/// What a finished session measured, from the host's 5-second reports.
#[derive(Debug, Default, PartialEq)]
pub struct Session {
    /// Base frame rate of each report with the world on screen.
    pub fps: Vec<f32>,
    /// Slowest report of the 99th percentile frame times, in ms.
    pub p99_ms: f32,
    pub hitches: u32,
    /// Hitches whose longest measured wait was each of these.
    pub lists: u32,
    pub shaders: u32,
    pub other: u32,
    /// Least free Windows commit during play, in MB.
    pub free_mb: Option<u64>,
}

fn number(line: &str, key: &str) -> Option<f32> {
    let at = line
        .match_indices(key)
        .find(|(i, _)| *i == 0 || line.as_bytes()[i - 1] == b' ')?
        .0;
    let rest = &line[at + key.len()..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

pub fn session(log: &str) -> Session {
    const WORLD: f32 = 500.0; // menus and loading screens draw far less
    let mut s = Session::default();
    let mut p99 = 0.0;
    let mut playing = false;
    // The usual frame time of the last report, in ms.
    let mut usual = 0.0;
    for raw in log.lines() {
        let line = plain(raw);
        if line.contains("times between presents over") {
            p99 = number(&line, "99th ").unwrap_or(0.0);
        } else if let Some((_, row)) = line.split_once("larp_gpu::host: ") {
            if row.starts_with("hitch:") {
                if number(row, "draws=").unwrap_or(0.0) < WORLD {
                    continue;
                }
                // The host notes every frame over about 65 ms. At 17 FPS that
                // is nearly all of them: slow, but even. A hitch stands out
                // from the frames around it.
                let dt = number(row, "dt_ms=").unwrap_or(0.0);
                if dt < usual * 1.6 {
                    continue;
                }
                s.hitches += 1;
                let shaders = number(row, "pso_wait_ms=").unwrap_or(0.0);
                let lists = number(row, "thin_wait_ms=").unwrap_or(0.0);
                if shaders >= dt * 0.4 {
                    s.shaders += 1;
                } else if lists >= dt * 0.4 {
                    s.lists += 1;
                } else {
                    s.other += 1;
                }
            } else if let Some((fps, _)) = row.split_once(" fps,") {
                let draws = row
                    .split_once(" draws/frame")
                    .and_then(|(a, _)| a.rsplit(' ').next()?.parse::<f32>().ok())
                    .unwrap_or(0.0);
                playing = draws >= WORLD;
                if let (true, Ok(fps)) = (playing, fps.trim().parse::<f32>()) {
                    usual = if fps >= 1.0 { 1000.0 / fps } else { 0.0 };
                    if fps.is_finite() && s.fps.len() < 4096 {
                        s.fps.push(fps);
                        s.p99_ms = s.p99_ms.max(p99);
                    }
                }
            }
        } else if playing && line.contains("card memory summary") {
            if let Some(mb) = number(&line, "pc_commit_free_mb=") {
                let mb = mb as u64;
                s.free_mb = Some(s.free_mb.map_or(mb, |old| old.min(mb)));
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: Installed = Installed { streamline: true, fsr: true, xess: true, unlocker: true, int8: false };

    #[test]
    fn a_steady_rate_counts_generated_frames() {
        assert_eq!(steady_base(120, 3), Some(40));
        assert_eq!(steady_base(144, 4), Some(36));
        assert_eq!(steady_base(30, 1), Some(30));
        assert_eq!(steady_base(30, 2), None);
        assert_eq!(steady_base(999, 1), Some(240));
        assert_eq!(steady_base(60, 0), Some(60));
    }
    #[test]
    fn the_light_settings_go_in_and_out() {
        let ini = "[picture]\r\nvehicle_hd_count = default\r\nfur_display_quality = high\r\n";
        let on = detail_settings(ini, LIGHT_DETAIL, true);
        assert!(on.contains("vehicle_hd_count = 1\r\n"));
        let off = detail_settings(&on, LIGHT_DETAIL, false);
        assert!(off.contains("vehicle_hd_count = default\r\n"));
        for (i, (key, _)) in LIGHT_DETAIL.iter().enumerate() {
            assert!(!LIGHT_DETAIL[..i].iter().any(|(k, _)| k == key), "{key} twice");
        }
    }
    #[test]
    fn colours_are_removed() {
        let raw = "\u{1b}[3mwrite_failed\u{1b}[0m\u{1b}[2m=\u{1b}[0m0 تم";
        assert_eq!(plain(raw), "write_failed=0 تم");
        assert!(matches!(plain("made=1"), Cow::Borrowed(_)));
        assert_eq!(plain("cut\u{1b}["), "cut");
    }
    #[test]
    fn every_rtx_card_has_a_series() {
        for (name, series) in [
            ("NVIDIA GeForce RTX 2060", Some(20)),
            ("NVIDIA GeForce RTX 2080 SUPER", Some(20)),
            ("NVIDIA GeForce RTX 3060 Ti", Some(30)),
            ("NVIDIA GeForce RTX 3050 Laptop GPU", Some(30)),
            ("NVIDIA GeForce RTX 4070 Ti SUPER", Some(40)),
            ("NVIDIA GeForce RTX 4090", Some(40)),
            ("NVIDIA GeForce RTX 5060", Some(50)),
            ("NVIDIA GeForce RTX 5090 Laptop GPU", Some(50)),
            ("NVIDIA RTX 5000 Ada Generation", Some(40)),
            ("NVIDIA RTX A2000", Some(30)),
            ("Quadro RTX 5000", Some(20)),
            ("NVIDIA RTX PRO 6000 Blackwell", Some(50)),
            ("NVIDIA GeForce GTX 1660 Ti", None),
            ("AMD Radeon RX 9070 XT", None),
        ] {
            assert_eq!(rtx_series(name), series, "{name}");
        }
    }
    #[test]
    fn every_rtx_card_reaches_4x_with_the_unlocker() {
        let run = |asked, gpu, have| {
            let p = frame_plan(asked, gpu, true, have);
            (p.maker, p.rate, p.unlocker)
        };
        for asked in ["2x", "3x", "4x"] {
            assert_eq!(run(asked, "RTX 2070", ALL), ("dlss", asked, true));
            assert_eq!(run(asked, "RTX 3060 Ti", ALL), ("dlss", asked, true));
            assert_eq!(run(asked, "RTX 4070", ALL), ("dlss", asked, asked != "2x"));
            assert_eq!(run(asked, "RTX 5070", ALL), ("dlss", asked, false));
            assert_eq!(run(asked, "AMD Radeon RX 7800", ALL), ("fsr", "2x", false));
            let locked = Installed { unlocker: false, ..ALL };
            assert_eq!(run(asked, "RTX 3060 Ti", locked), ("fsr", "2x", false));
            assert_eq!(run(asked, "RTX 4070", locked), ("dlss", "2x", false));
            assert_eq!(run(asked, "RTX 5070", locked), ("dlss", asked, false));
            let no_streamline = Installed { streamline: false, ..ALL };
            assert_eq!(run(asked, "RTX 3060 Ti", no_streamline), ("fsr", "2x", false));
        }
        assert_eq!(run("xess", "RTX 3060 Ti", ALL), ("xess", "2x", false));
        assert_eq!(run("off", "RTX 5090", ALL).1, "off");
        assert_eq!(run("4x", "RTX 5090", Installed::default()).1, "off");
        assert_eq!(frame_plan("4x", "RTX 5090", false, ALL).rate, "off");
    }
    #[test]
    fn int8_replaces_the_unlocker_on_rtx_20_and_30_only() {
        let have = Installed { int8: true, ..ALL };
        for gpu in ["NVIDIA GeForce RTX 2070", "NVIDIA GeForce RTX 3060 Ti"] {
            let p = frame_plan("3x", gpu, true, have);
            assert_eq!((p.maker, p.rate, p.unlocker, p.int8), ("dlss", "3x", false, true));
        }
        let p = frame_plan("3x", "NVIDIA GeForce RTX 4070", true, have);
        assert!(p.unlocker && !p.int8);
    }
    #[test]
    fn pro_profile_round_trip() {
        let ini = "# help\r\nreflection_quality = default\r\nwater_quality = ultra\r\nframe_rate = default\r\n";
        let on = detail_settings(ini, PRO_DETAIL, true);
        assert!(on.contains("# help\r\nreflection_quality = high\r\nwater_quality = high\r\nframe_rate = default\r\n"));
        for (key, value) in PRO_DETAIL {
            assert_eq!(on.lines().filter(|l| *l == format!("{key} = {value}")).count(), 1, "{key}");
        }
        assert_eq!(detail_settings(&on, PRO_DETAIL, true), on);
        let changed = on.replace("water_quality = high", "water_quality = ultra");
        let off = detail_settings(&changed, PRO_DETAIL, false);
        assert!(off.contains("reflection_quality = default") && off.contains("water_quality = ultra"));
        assert_eq!(detail_settings(ini, PRO_DETAIL, false), ini);
    }
    /// VEYR_QA_INI: a real settings.ini. Every Pro key must exist in it.
    #[test]
    fn real_ini() {
        let Some(p) = std::env::var_os("VEYR_QA_INI") else { return };
        let ini = std::fs::read_to_string(p).unwrap();
        let on = detail_settings(&ini, PRO_DETAIL, true);
        assert_eq!(on.lines().count(), ini.lines().count());
        assert_eq!(detail_settings(&on, PRO_DETAIL, false).replace("\r\n", "\n"), ini.replace("\r\n", "\n"));
    }
    #[test]
    fn preload_by_memory() {
        assert_eq!([16, 24, 32, 64].map(preload), ["auto", "auto", "all", "all"]);
    }
    #[test]
    fn hitch_causes() {
        let log = "x larp_gpu::host: hitch: dt_ms=100 thin_wait_ms=80 pso_wait_ms=0.0 draws=900\nx larp_gpu::host: hitch: dt_ms=100 thin_wait_ms=60 pso_wait_ms=60 draws=900\nx larp_gpu::host: hitch: dt_ms=100 thin_wait_ms=0 pso_wait_ms=0 draws=4";
        let s = session(log);
        assert_eq!((s.hitches, s.lists, s.shaders, s.other), (2, 1, 1, 0));
    }
    #[test]
    fn slow_even_frames_are_not_hitches() {
        let row = |dt| format!("x larp_gpu::host: hitch: dt_ms={dt} draws=900\n");
        let report = "x larp_gpu::host: 15.0 fps, 66.7 ms/frame (9.0 ms preparing), 900 draws/frame\n";
        let log = format!("{report}{}{}{}", row(68), row(70), row(180));
        assert_eq!(session(&log).hitches, 1);
    }
    /// VEYR_QA_LOG: a session.log to print a summary of.
    #[test]
    fn real_log() {
        let Some(p) = std::env::var_os("VEYR_QA_LOG") else { return };
        let s = session(&String::from_utf8_lossy(&std::fs::read(p).unwrap()));
        println!("{s:?}");
        assert!(!s.fps.is_empty());
    }
}
