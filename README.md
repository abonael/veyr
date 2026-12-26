<p align="center"><img src="docs/images/banner.png" alt="Veyr launcher"></p>

<p align="center">
  <a href="https://github.com/abonael/veyr/releases"><b>Download</b></a> &nbsp;|&nbsp;
  <a href="#graphics-cards">Graphics cards</a> &nbsp;|&nbsp;
  <a href="#options">Options</a> &nbsp;|&nbsp;
  <a href="docs/TROUBLESHOOTING.md">Troubleshooting</a> &nbsp;|&nbsp;
  <a href="README.ar.md">العربية</a> &nbsp;|&nbsp;
  <a href="https://discord.gg/fJkjUHHJBP">Discord</a>
</p>

Veyr runs your own copy of Americas on a Windows PC. It pairs a game host with its own launcher, which picks settings for your graphics card, installs what it needs and shows what caused each stutter.

> [!IMPORTANT]
> **No game files are included.** You need your own copy. Veyr is a fan project and a release candidate, so back up your saves.

**Disclaimer:** I disclaim all responsibility for any content displayed in the game, including anything that may be considered sinful. I do not endorse or condone such content. **Use at your own responsibility.**

## Features

- **Fast shader preparation.** What the game draws first is prepared first, the rest while you sit at the menu or play. Later launches reuse it, also after you change settings or move the folder
- **One look everywhere.** The launcher, the in-game menu, the counter and the notices share the same design, letters and colours
- **Steadier frames.** Short and long frames are evened out, new textures no longer hold up the drawing threads, working memory is kept instead of being made again, the automatic frame rate limit fits your screen and card, and background work waits when a frame runs long
- **Frame generation**: DLSS 2×, 3× and 4×, FSR 2× and XeSS 2×
- DLSS and FSR upscaling
- Series S, Series X and PS5 Pro quality profiles
- **Steady frame rate** mode: pick a rate and Veyr holds the game there, generated frames included
- **Optimize for weaker GPUs**: one switch that lowers the heaviest settings, and gives yours back when you turn it off
- A report after each session with every hitch and its cause
- In-game menu on <kbd>F10</kbd> and performance panel on <kbd>F9</kbd>
- Mods, using 'larp' layers
- Save import from other launchers, without overwriting your saves
- 14 languages, including Arabic with a full right-to-left layout

<p align="center"><img src="docs/images/launcher-graphics.png" width="49%" alt="Graphics page"> <img src="docs/images/launcher-graphics-ar.png" width="49%" alt="Graphics page in Arabic"></p>

## Requirements

| | Minimum | Recommended for Series X and PS5 Pro profiles |
|---|---|---|
| Graphics | RTX, GTX 16 or Radeon, 6 GB VRAM | GeForce RTX, 12 GB VRAM |
| Memory | 16 GB | 24 GB |
| Processor | x64 with AVX2 | 12 threads or more |
| System | Windows 10 or 11, 64-bit | Windows 11 |

Veyr supports Windows with the cards listed below. Other systems and cards are not supported.

## Install

1. Download the Windows zip from [Releases](https://github.com/abonael/veyr/releases).
2. Extract all of it to a new folder, outside the game folder.
3. Open `Veyr.exe`. Setup has three steps: pick your language, let it find the game, and install the components your card needs.
4. Press **Play**. The first launch prepares shaders and takes several minutes. Later ones are much shorter.

To update, extract the new version to a new folder and bring your progress over from **Saves**.

<p align="center"><img src="docs/images/setup.png" width="80%" alt="First step of the setup"></p>

## Graphics cards

| Card | Upscaling | Frame generation | Extra components |
|---|---|---|---|
| RTX 50 | DLSS, FSR | DLSS 2× to 4×, FSR 2×, XeSS 2× | Streamline |
| RTX 40 | DLSS, FSR | DLSS 2× to 4×, FSR 2×, XeSS 2× | Streamline, plus MFG-Unlocker for 3× and 4× |
| RTX 20 and 30 | DLSS, FSR | DLSS 2× to 4×, FSR 2×, XeSS 2× | Streamline and MFG-Unlocker |
| GTX 16 | FSR | FSR 2×, XeSS 2× | None |
| Radeon, experimental | FSR | FSR 2×, XeSS 2× | None |

The DLSS modes need Streamline, which the launcher downloads. [Universal MFG-Unlocker](https://github.com/dashdogy/MFG-Unlocker) and [DLSS INT8 Accelerator](https://github.com/sdli1995/dlssg_for_sm86) are third-party tools that the maker of the card does not support. Veyr downloads them only when you ask, and checks their SHA-256.

Frame generation adds pictures between those the game draws. Motion looks smoother, but the controls do not answer faster. It feels best from 40 rendered frames per second up.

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
| Steady frame rate | Off, 30, 60, 90, 120, 144, 165, 240 | Holds one rate and picks how many frames to generate for it |
| Optimize for weaker GPUs | On, Off | Lowers the heaviest settings at once |
| Texture quality | Low, Medium, High | Lower it if VRAM runs out |
| Frame generation | Off, FSR 2×, XeSS 2×, DLSS 2×, 3×, 4× | Adds frames for smoother motion. Needs DLSS or FSR upscaling |
| Frame rate limit | Auto, 30 to 240 | A steady limit feels smoother than an unstable high rate |
| Reflex | Off, On, On + Boost | Lower input delay |
| Draw distance, pedestrians, traffic | Sliders | Lower values reduce CPU load, most of all in the city |

### Display, game and launcher

| Option | Choices | What it does |
|---|---|---|
| Resolution | 720p, 1080p, 1440p, 4K | Output resolution |
| Display mode | Borderless, Windowed | <kbd>Alt</kbd>+<kbd>Enter</kbd> switches in the game |
| Performance overlay | On, Off | The FPS counter |
| DLSS INT8 acceleration | On, Off | Shown on RTX 20 and 30 when its component is installed. Experimental |
| Ease background work when frames slow | On, Off | Shader work waits while a frame runs long, and frame times are evened out |
| Save system memory | On, Off | Smaller caches, for 16 GB PCs |
| Shader preparation | Auto, Full | Auto prepares what the game draws first and the rest while you play. Full prepares everything before play |
| Minimize while playing | On, Off | The launcher returns when the game closes |

### In the game

| Key | Action |
|---|---|
| <kbd>F9</kbd> | Performance panel |
| <kbd>F10</kbd> | Settings menu |
| <kbd>F11</kbd> | Dismiss a notice |
| <kbd>Alt</kbd>+<kbd>Enter</kbd> | Borderless or windowed |

The counter in the top left corner shows **white** for rendered frames. A **green** number appears beside it while frame generation runs, for frames on screen.

<p align="center"><img src="docs/images/in-game.png" width="90%" alt="F10 menu, frame counter and notices"></p>
<p align="center"><sub>The in-game interface, drawn with sample values.</sub></p>

## Build from source

Run `Build.cmd` on Windows with Rust, the Visual C++ tools and the Windows SDK. See [docs/BUILDING.md](docs/BUILDING.md).

## Credits and licence

Veyr is free software under [GPL-3.0-or-later](LICENSE). It builds on VODKA, larp-frontier, larp-more-better and PengVIn. The licence asks for these credits to stay. See [CREDITS.md](CREDITS.md).
