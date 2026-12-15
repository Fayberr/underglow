# Vendored engine

This crate is the backend library of [RL Swapper](https://github.com/c1yq/RL-Swapper) by c1ya,
MIT licensed (see `LICENSE`), copied at commit `d6a58c450071738b2461f96cd82ef72d6c43202f`
(2026-12-02).

Changes against upstream:
- Removed the egui desktop binary (`src/bin`) and the GitHub self-updater (`src/updater.rs`).
- New `Cargo.toml` without the GUI dependencies (eframe, egui, rfd, dirs, chrono).

Underglow points the engine's data folder at its own app data through the
`RL_SWAPPER_HUB_OVERRIDE` environment variable, so backups do not land in `Downloads`.
To update: copy `src/` (minus `bin/` and `updater.rs`), `items.json`, `keys.txt` and
`keys_map.json` from a newer upstream commit and rerun the tests.

Catalog data refreshed on 2026-12-15 for Rocket League Season 25 (v2.80): `items.json` and `keys_map.json`
come from upstream commit `c4794f57b` (catalog commits `bac3f9be5` and `f2cb86b62`: +105 items with IDs
90052 to 90156, +105 keys, 6 item names fixed, nothing removed). `keys.txt` is unchanged. The engine code
stays at the commit above; upstream has changed a lot of GUI and audio code since that Underglow does not use.
Test `embedded_catalog_has_season_25_items_with_keys` pins the new IDs.
