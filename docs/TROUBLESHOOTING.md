# Troubleshooting

Logs are in the `user` folder. Open it from **Health > Open Logs Folder**.

- `launcher.log`: what the launcher did
- `session.log`: what the game host did in the last run

| Problem | Try this |
|---|---|
| The first launch takes many minutes | Shaders are being prepared. It took about 18 minutes on an RTX 3060 Ti. Later launches reuse the cache. Do not delete it when you update |
| Stutter in busy areas | Set the frame rate limit to Auto, turn on Reduce hitches, then lower draw distance, pedestrians and traffic |
| Low frame rate after turning on frame generation | Look at the white number. If it is under 40, lower the upscaling mode or resolution first, then use 2× or 3× instead of 4× |
| "VRAM nearly full" or blurry textures | Set textures to Low or Medium and console quality to Series S |
| Windows slows down or runs out of memory | Turn on Save system memory and close browsers. 16 GB is the minimum |
| DLSS frame generation falls back to FSR | Open Runtimes and install Streamline. RTX 20 and 30 also need MFG-Unlocker, as does RTX 40 for 3× and 4× |
| The game folder is not accepted | Choose the folder that contains `game_scarlett_master.exe` |
| Windows shows a SmartScreen warning | The build is not signed. Download only from this repository's releases, and compare the SHA-256 with the release notes |
| A crash or an odd picture with mods | Turn off **Load mods with the game** and try again |

Still stuck? Open an issue with both logs. Folder paths in them can include your Windows user name, so check them first.
