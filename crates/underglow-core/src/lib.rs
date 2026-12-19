//! Underglow's own logic: the backup journal, the setup model and presets, BakkesMod plugin
//! and AlphaConsole pack management, and launching. The UPK engine itself lives in `rl_swapper`.
//! Nothing here depends on Tauri, so it is unit tested on any OS.

pub mod after_game;
pub mod ac_imports;
pub mod alphaconsole;
pub mod assets;
pub mod bakkes;
pub mod game;
pub mod graphics;
pub mod journal;
pub mod launch;
pub mod overlay;
pub mod paths;
pub mod presets;
pub mod ranks;
pub mod setup;
pub mod discord;
pub mod sounds;
pub mod stats;
pub mod util;

pub use rl_swapper;
