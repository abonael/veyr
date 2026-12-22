<p align="center"><img src="docs/images/banner.png" alt="Veyr launcher"></p>

<p align="center">
  <a href="https://github.com/abonael/veyr/releases"><b>Download</b></a> &nbsp;|&nbsp;
  <a href="#geforce-rtx-support">RTX support</a> &nbsp;|&nbsp;
  <a href="#performance">Performance</a> &nbsp;|&nbsp;
  <a href="#options">Options</a> &nbsp;|&nbsp;
  <a href="docs/TROUBLESHOOTING.md">Troubleshooting</a> &nbsp;|&nbsp;
  <a href="README.ar.md">العربية</a>
</p>

Veyr runs your own Xbox Series copy of Americas on a Windows PC. It pairs a game host, with its own launcher that picks settings for your graphics card, installs what it needs and shows what caused each stutter.

> [!IMPORTANT]
> **No game files are included.** You need your own copy with `game_scarlett_master.exe`. Veyr is a fan project, This is a release candidate, so back up your saves.

**Disclaimer:** I disclaim all responsibility for any content displayed in the game, including anything that may be considered sinful. I do not endorse or condone such content. **Use at your own responsibility.**

## Features

- Mods Supported using 'larp' layers
- DLSS and FSR upscaling, with DLSS, FSR and XeSS frame generation
- DLSS frame generation on every GeForce RTX series, from RTX 20 to RTX 50
- Series S, Series X and PS5 Pro quality profiles
- Shader cache reused between launches
- A report after each session: rendered FPS, hitches and their cause
- In-game menu on <kbd>F10</kbd> and performance panel on <kbd>F9</kbd>
- Save import from other launchers, without overwriting your saves
- 14 languages, including Arabic with a full right-to-left layout

<p align="center"><img src="docs/images/launcher-graphics.png" width="49%" alt="Graphics page"> <img src="docs/images/launcher-graphics-ar.png" width="49%" alt="Graphics page in Arabic"></p>

## Requirements

| | Minimum | Recommended for Series X and PS5 Pro profiles |
|---|---|---|
| Graphics | NVIDIA RTX, GTX 16 or AMD Radeon, 6 GB VRAM | GeForce RTX, 12 GB VRAM |
| Memory | 16 GB | 24 GB |
| Processor | x64 with AVX2 | 12 threads or more |
| System | Windows 10 or 11, 64-bit | Windows 11 |

GeForce RTX is the focus. AMD Radeon support comes from the original host and is experimental.

## Install

1. Download `Veyr-0.9.8-Windows.zip` from [Releases](https://github.com/abonael/veyr/releases).
2. Extract all of it to a new folder, outside the game folder.
3. Open `Veyr.exe`. Setup finds the game and installs the components your card needs.
4. Press **Play**. The first launch prepares shaders and can take 20 minutes or so.

To update, extract the new version to a new folder and bring your progress over from **Saves**.

## GeForce RTX support

| Series | DLSS upscaling | DLSS 2× | DLSS 3× and 4× | Extra components for frame generation |
|---|:---:|:---:|:---:|---|
| RTX 50 | Yes | Yes | Yes | Streamline |
| RTX 40 | Yes | Yes | With unlocker | Streamline, plus MFG-Unlocker for 3× and 4× |
| RTX 30 | Yes | With unlocker | With unlocker | Streamline and MFG-Unlocker |
| RTX 20 | Yes | With unlocker | With unlocker | Streamline and MFG-Unlocker |

FSR 2× and XeSS 2× need neither Streamline nor the unlocker. [Universal MFG-Unlocker](https://github.com/dashdogy/MFG-Unlocker) is a third-party tool. NVIDIA does not officially support these modes on older cards. Veyr downloads it only when you ask, and checks its SHA-256.

### Starting point by video memory

The **Apply recommended settings** button in the launcher follows these rules.

| VRAM | Examples | Preset | Console quality | Frame generation |
|---|---|---|---|---|
| 6 GB | RTX 2060 | Performance | Series S | Off |
| 8 to 11 GB | RTX 2070, 2080 Ti, 3060 Ti, 3070, 4060, 5060 | Balanced | Series S | DLSS 2× |
| 12 GB or more | RTX 3060 12 GB, 4070, 4080, 4090, 5070, 5080, 5090 | Balanced | Series X with 24 GB of RAM and 12 CPU threads, otherwise Series S | DLSS 2× |

These are starting points, not tested results for each card.

## Performance

Only the RTX 3060 Ti has been measured so far. These are full play sessions read from the logs, not a controlled benchmark: the scenes, versions and lengths differ, so **do not compare the rows with each other**.

**RTX 3060 Ti 8 GB, Core i7-12700F, 16 GB RAM, Windows 11, driver 621.47.** 1080p output, DLSS Balanced, Series S quality.

| Version | Frame generation | Limit | Session | Rendered FPS, median | Range | Hitches |
|---|---|---|---|:---:|:---:|:---:|
| 0.9.1 | FSR 2× | 120 | about 1 min | 34 | 24 to 38 | 14 |
| 0.9.5 | DLSS 3× | Auto (30) | about 4 min | 30 | 20 to 30 | 23 |
| 0.9.8 | DLSS 4× | 240 | ≈16 min | 25 | 25 to 37 | 751 |

The 0.9.8 session ran without a useful limit and spent several minutes in very dense areas, where the frame rate fell to between 12 and 20. Whether version 0.9.8 itself is slower is still being checked. On this card, use the Auto limit with 2× or 3×.

**Rendered FPS** is what the game really draws and what your controls respond to. Frame generation multiplies the number on screen, up to 2×, 3× or 4×, but does not make the controls faster. It feels best from 40 rendered FPS up.

| Shader preparation, RTX 3060 Ti | Time |
|---|:---:|
| First launch, everything | about 18 min |
| Later launches, reusing the cache | 69 to 94 s |

Have another card? [Send a benchmark](https://github.com/abonael/veyr/issues/new?template=benchmark.yml) with your `session.log` and it can be added here.

## Options

### Presets

With Series S quality on a PC with 16 GB of RAM:

| Preset | Output | Upscaling mode | Textures | Draw distance | Pedestrians | Traffic |
|---|---|---|---|:---:|:---:|:---:|
| Max FPS | 720p | Ultra Performance | Low | 40% | 30% | 30% |
| Performance | 720p | Performance | Low | 60% | 50% | 40% |
| Balanced | 1080p | Balanced | Medium | 60% | 50% | 40% |
| Quality | 1080p | Quality | Medium | 90% | 80% | 70% |
| Custom | Your choice | Your choice | Your choice | Your choice | Your choice | Your choice |

Series X and PS5 Pro raise these values, up to 4K output on PS5 Pro with 12 GB of VRAM and 24 GB of RAM.

### Graphics

| Option | Choices | What it does |
|---|---|---|
| Console quality | Series S, Series X, PS5 Pro | Base quality. Series S saves VRAM, the others want 12 GB or more |
| Upscaling | TAAU, DLSS, FSR | Renders lower and rebuilds a sharp picture. TAAU is the game's own |
| Upscaling mode | Ultra Performance, Performance, Balanced, Quality | Lower modes give more FPS |
| Texture quality | Low, Medium, High | Lower it if VRAM runs out |
| Frame generation | Off, FSR 2×, XeSS 2×, DLSS 2×, 3×, 4× | Adds frames for smoother motion. Needs DLSS or FSR upscaling |
| Frame rate limit | Auto, 30 to 240 | A steady limit feels smoother than an unstable high rate |
| NVIDIA Reflex | Off, On, On + Boost | Lower input delay |
| Draw distance, pedestrians, traffic | Sliders | Lower values reduce CPU load, most of all in the city |

### Display, game and launcher

| Option | Choices | What it does |
|---|---|---|
| Resolution | 720p, 1080p, 1440p, 4K | Output resolution |
| Display mode | Borderless, Windowed | <kbd>Alt</kbd>+<kbd>Enter</kbd> switches in the game |
| Performance overlay | On, Off | The FPS counter |
| Reduce hitches | On, Off | Runs draw commands on the game's own threads |
| Ease background work when frames slow | On, Off | Shader work waits while a frame runs long |
| Save system memory | On, Off | Smaller caches, for 16 GB PCs |
| Shader preparation | Auto, Full | Auto reuses the cache |
| Minimize while playing | On, Off | The launcher returns when the game closes |

### In the game

| Key | Action |
|---|---|
| <kbd>F9</kbd> | Performance panel |
| <kbd>F10</kbd> | Settings menu |
| <kbd>F11</kbd> | Dismiss a notice |
| <kbd>Alt</kbd>+<kbd>Enter</kbd> | Borderless or windowed |

The counter in the top left corner shows **white** for rendered frames. A **green** number appears beside it while frame generation runs, for frames on screen.

<p align="center"><img src="docs/images/in-game.png" width="90%" alt="F10 menu, FPS counter and notices"></p>
<p align="center"><sub>The in-game interface drawn with sample values. The numbers are not a benchmark.</sub></p>

## Build from source

Run `Build.cmd` on Windows with Rust, the Visual C++ tools and the Windows SDK. See [docs/BUILDING.md](docs/BUILDING.md).

## Credits and licence

Veyr is free software under [GPL-3.0-or-later](LICENSE). It builds on VODKA, larp-frontier, larp-more-better and PengVIn. See [CREDITS.md](CREDITS.md) and the [changelog](CHANGELOG.md).
