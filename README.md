# Underglow

A Windows app for customizing Rocket League on Steam and Epic Games. It changes how the game looks on your own PC only, and puts every original file back with one button.

Website: https://underglow.fayber.dev

This is an early version. Most features have not been tested in game yet.

## What it does

- **Item swaps.** Show any car, wheels, boost, goal explosion, topper and more in place of an item you own, with a paint color, a second color on items that have one, and glow strength.
- **Custom decals.** Paint over a decal you own with your own image, with a live 3D preview on the car body and a choice of paint finish. Any custom decal can also be turned into an AlphaConsole pack.
- **Ball and boost meter.** Ready-made ball looks or your own image, and a recolorable boost meter with a live preview, named presets, and local AlphaConsole boost meter pack imports (`.zip` or folder).
- **Skies, stadium colours, pictures and sounds.** One sky of your own over every map, stadium recolouring for supported arenas (team accents, turf tint, lighting and fog, and boost pads), your own image on banners, avatar borders, antenna flags and loading screens, and swapped or muted game sounds.
- **Graphics presets.** Darker textures, more frames per second or a cleaner look, written to the game's own settings file and undone with one click.
- **Match stats.** Live score with your team's boost, wins, losses, streak and goals for the session, a saved match history, a small overlay over the game, and your own sound when you score, save, demo, win or lose. All of it comes from the match data Rocket League itself shares on your PC; Underglow only reads it. An optional setting (off by default) adds a Peak tag to every player: hover it for their highest 1v1, 2v2 and 3v3 rating, click it to copy the rating of your main mode (2v2 unless you pick another), and the player with the highest peak in that mode gets a crown. The game does not share ratings, so this one setting looks each player up on rlstats.net, which means the names in your match are sent there.
- **Workshop maps.** Browse and download workshop maps through Modify and other supported sources, or add your own files. The chosen map loads in place of Underpass in free play.
- **BakkesMod plugins.** Turn installed plugins on and off, uninstall them, install from a zip, or browse and install from Modify.
- **AlphaConsole packs and custom 3D cars.** Turn decal packs on and off, add packs from a zip, delete them, or import local AlphaConsole custom 3D car packs (`.zip` or folder) and assign them to an owned car body while keeping its normal hitbox.
- **Presets.** Save whole setups, switch between them, and share them as a short code or as a `.ugpreset` file that also carries your images.

## Play online, play offline, restore

- **Play offline** puts the original files back, applies your whole setup, starts BakkesMod if you want it, and starts Rocket League without Easy Anti-Cheat (`-noeac`). On Epic the launch option is set in the Epic Games Launcher settings, which needs the launcher closed for a moment.
- **Play online** removes `-noeac` again and starts Rocket League normally with anti-cheat. With "Keep my changes when playing online" (Settings, on by default) it puts your swaps, decals, ball, boost meter and map into the game first; switch that off and Play online puts every original file back instead.
- **Restore originals** puts every changed game file back without starting anything.
- **Restore after the game** (Settings) puts the originals back by itself once Rocket League closes.

Underglow keeps a journal of every file it touches, so restoring works even after a crash. Using changed game files in online matches may break Psyonix's rules and put your account at risk. The game starts fine with anti-cheat on and changed files, but whether that is safe for your account is not known, so switch that setting off if you do not accept the risk.

## Building

Requirements: Node 22 or newer, Rust stable, and on Linux `cargo-xwin` for Windows builds.

```sh
npm install
npm run build          # typecheck and bundle the UI
npm run tauri build    # on Windows
```

Cross-building the Windows installer from Linux:

```sh
npm run tauri build -- --runner cargo-xwin --target x86_64-pc-windows-msvc
```

`npm run dev` in a normal browser shows the interface with sample data, which is handy for design work.

## Updates and releases

Underglow asks GitHub for a newer version when it starts and every few hours (can be switched off in Settings), and installs it only after you agree. An update is accepted only when it is signed with the project's private key.

`scripts/release.sh <version> <notes-file>` publishes a version: signed installer, GitHub release with `latest.json`, and the website's download links. If you build your own variant, change `plugins.updater` in `src-tauri/tauri.conf.json` (address and public key), or your build will offer the official release as its update.

## Layout

- `src/` the React interface
- `src-tauri/` the Tauri app: commands, the `ug://` image protocol
- `crates/underglow-core/` setup model, file journal, launching, BakkesMod, AlphaConsole, presets
- `crates/rl-core/` the game file engine, vendored from RL Swapper

## Credits

The game file engine in `crates/rl-core` comes from [RL Swapper](https://github.com/c1yq/RL-Swapper) by c1ya, used under the MIT license (see `crates/rl-core/LICENSE` and `crates/rl-core/VENDORED.md`).

Underglow is not affiliated with Psyonix, Epic Games, Valve, BakkesMod or AlphaConsole.

## License

You may use, change and share Underglow for noncommercial purposes. You may not use it commercially or release it under another name. The full terms are in [LICENSE.md](LICENSE.md). The engine in `crates/rl-core` keeps its own MIT license.
