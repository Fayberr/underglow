# Overlay stack test

Runs `src-tauri/src/stack.rs` (the code that finds the game's window and keeps the overlay directly in front of it)
against made-up windows on a real Windows desktop, and checks the order of the windows after every step: another app in
front of the game, the game coming back to the front, a topmost window like Task Manager, a topmost game, moving the
overlay, finding the game by its program name, minimized and closed windows.

Run it after any change to `stack.rs` or `crates/underglow-core/src/overlay.rs`. On the Windows machine it needs no game:

```
cargo xwin build --release --target x86_64-pc-windows-msvc      # in this folder, on Linux
# copy target/x86_64-pc-windows-msvc/release/overlay-stack-test.exe to the PC under any name except RocketLeague.exe
# and run it. It prints PASS or FAIL per step and exits 0 only when all passed.
```

Run it on a desktop that is not in use (it opens a few plain windows), for example the invisible one of the `xylink`
agent desktop (`xylink winpc exec --as user ...`). Do not name it `RocketLeague.exe`: with the real game running, the
lookup would find the real game.
