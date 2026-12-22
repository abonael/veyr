# Building Veyr

You need Windows 10 or 11 x64 and:

- [Rust](https://rustup.rs) (stable, MSVC)
- Visual Studio 2022 Build Tools with the C++ workload
- Windows 11 SDK, which includes `dxc.exe`
- Node.js, only if you edit the interface

Then run:

```bat
Build.cmd
```

The first run builds the game host too, which can take a long time and several GB of RAM. The result is `release\Veyr-<version>-Windows.zip`. Use `Build.cmd host` to build the host again.

Keep `VODKA_BUILD_ID` as it is in `Build.cmd` unless the shader pipeline changed. It is part of the cache key, so a new value makes every player prepare shaders again.

## Layout

| Folder | Contents |
|---|---|
| `portable/` | `Veyr.exe`: the window, taskbar identity and local interface server |
| `core/` | Settings, launch rules, runtime downloads, saves and session reports |
| `ui/` | The interface. `node build.mjs` writes `dist/index.html` |
| `src/locales/` | Translations from VODKA. Veyr's own text is in `ui/strings.json` |
| `VeyrHost/` | The game host, forked from VODKA 0.8.1 |
| `engine/` | Files shipped beside the host |
| `package/` | Notices shipped in the zip |

## Editing the interface

```bat
node build.mjs
node preview.mjs
```

`build.mjs` fails if a translation is missing. `preview.mjs` writes `preview.html`, which opens in a browser with sample data and cannot start anything.

The rules in `core/src/tuning.rs` have plain tests that need no graphics card and no game.
