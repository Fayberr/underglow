//! The decisions behind the overlay window, kept free of Windows calls so they are tested on any OS:
//! where the overlay sits over the game, where it goes in the stack of windows, and which controller
//! drawing to show. The Windows calls that carry them out are in `src-tauri/src/match_stats.rs`.

use serde::{Deserialize, Serialize};

/// A rectangle in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Px {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Where the overlay window goes: inside `game`, in the chosen corner, `margin` logical pixels from its edges.
/// `width` and `height` are logical pixels; `scale` is the scale factor of the screen the game is on.
pub fn corner_rect(game: Px, scale: f64, width: f64, height: f64, margin: f64, corner: &str) -> Px {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let (w, h) = ((width * scale).round() as i32, (height * scale).round() as i32);
    let m = (margin * scale).round() as i32;
    let x = if corner.ends_with("right") { game.x + game.w - w - m } else { game.x + m };
    let y = if corner.starts_with("bottom") { game.y + game.h - h - m } else { game.y + m };
    // A game window smaller than the overlay still gets it fully on the game's top-left.
    Px { x: x.max(game.x), y: y.max(game.y), w, h }
}

/// Which screen a point is on, from each screen's rectangle and scale factor. The first screen is the fallback.
pub fn scale_at(screens: &[(Px, f64)], x: i32, y: i32) -> f64 {
    screens
        .iter()
        .find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
        .or_else(|| screens.first())
        .map_or(1.0, |(_, s)| *s)
}

/// What to do with the overlay's place in the window stack so it sits directly in front of the game and behind
/// every window that is in front of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Above {
    /// Already directly in front of the game.
    Keep,
    /// First in the game's layer (the game is the front window of its layer).
    Top,
    /// Directly behind this window, which is directly in front of the game.
    After(isize),
}

/// `prev` is the window directly in front of the game, with whether it is a topmost window.
/// The overlay must share the game's layer (topmost or not), so the caller first matches that.
pub fn place_above(game_topmost: bool, prev: Option<(isize, bool)>, overlay: isize) -> Above {
    match prev {
        None => Above::Top,
        Some((h, _)) if h == overlay => Above::Keep,
        // The window in front of the game is in the layer above (topmost windows over a normal game): the front of the
        // game's own layer is directly in front of the game.
        Some((_, top)) if top != game_topmost => Above::Top,
        Some((h, _)) => Above::After(h),
    }
}

/// The two controller drawings in the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PadLayout {
    #[default]
    Xbox,
    Playstation,
}

/// Sony's USB product ids of the controllers: DualShock 3, DualShock 4 (two revisions and the wireless adapter),
/// DualSense and DualSense Edge.
const SONY_PADS: [&str; 6] = ["0268", "05C4", "09CC", "0BA0", "0CE6", "0DF2"];

/// Whether a Windows device name (like `\\?\HID#VID_054C&PID_09CC&...`, or the Bluetooth form `VID&0002054C_PID&09CC`)
/// is a Sony controller.
pub fn is_sony_pad(device_name: &str) -> bool {
    let n = device_name.to_ascii_uppercase();
    (n.contains("VID_054C") || n.contains("VID&0002054C")) && SONY_PADS.iter().any(|p| n.contains(&format!("PID_{p}")) || n.contains(&format!("PID&{p}")))
}

/// The drawing to show: the player's choice ("xbox" or "playstation"), or "auto" to follow the connected controllers.
pub fn resolve_layout(setting: &str, sony_connected: bool) -> PadLayout {
    match setting {
        "xbox" => PadLayout::Xbox,
        "playstation" => PadLayout::Playstation,
        _ if sony_connected => PadLayout::Playstation,
        _ => PadLayout::Xbox,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FHD: Px = Px { x: 0, y: 0, w: 1920, h: 1080 };

    #[test]
    fn corners_of_a_full_screen_game() {
        let r = corner_rect(FHD, 1.0, 280.0, 190.0, 24.0, "top-left");
        assert_eq!(r, Px { x: 24, y: 24, w: 280, h: 190 });
        let r = corner_rect(FHD, 1.0, 280.0, 190.0, 24.0, "top-right");
        assert_eq!(r, Px { x: 1920 - 280 - 24, y: 24, w: 280, h: 190 });
        let r = corner_rect(FHD, 1.0, 280.0, 190.0, 24.0, "bottom-left");
        assert_eq!(r, Px { x: 24, y: 1080 - 190 - 24, w: 280, h: 190 });
        let r = corner_rect(FHD, 1.0, 280.0, 190.0, 24.0, "bottom-right");
        assert_eq!(r, Px { x: 1920 - 280 - 24, y: 1080 - 190 - 24, w: 280, h: 190 });
    }

    #[test]
    fn game_on_a_second_screen_to_the_left_with_scaling() {
        // Left screen is at negative x, 4K at 150 percent.
        let game = Px { x: -3840, y: 0, w: 3840, h: 2160 };
        let r = corner_rect(game, 1.5, 280.0, 190.0, 24.0, "top-right");
        assert_eq!(r, Px { x: -3840 + 3840 - 420 - 36, y: 36, w: 420, h: 285 });
    }

    #[test]
    fn small_windowed_game_keeps_the_overlay_inside() {
        let game = Px { x: 100, y: 200, w: 200, h: 100 };
        let r = corner_rect(game, 1.0, 280.0, 190.0, 24.0, "bottom-right");
        assert!(r.x >= game.x && r.y >= game.y);
    }

    #[test]
    fn bad_scale_is_treated_as_one() {
        assert_eq!(corner_rect(FHD, 0.0, 100.0, 50.0, 10.0, "top-left").w, 100);
        assert_eq!(corner_rect(FHD, f64::NAN, 100.0, 50.0, 10.0, "top-left").w, 100);
    }

    #[test]
    fn scale_of_the_screen_the_point_is_on() {
        let screens = [(Px { x: 0, y: 0, w: 2560, h: 1440 }, 1.25), (Px { x: 2560, y: 0, w: 1920, h: 1080 }, 1.0)];
        assert_eq!(scale_at(&screens, 100, 100), 1.25);
        assert_eq!(scale_at(&screens, 3000, 500), 1.0);
        assert_eq!(scale_at(&screens, 9000, 9000), 1.25);
        assert_eq!(scale_at(&[], 0, 0), 1.0);
    }

    #[test]
    fn overlay_goes_directly_in_front_of_the_game() {
        // Another app's window is in front of the game: the overlay goes right behind that one, so it stays behind it.
        assert_eq!(place_above(false, Some((7, false)), 1), Above::After(7));
        // Nothing in front of the game.
        assert_eq!(place_above(false, None, 1), Above::Top);
        // Already there.
        assert_eq!(place_above(false, Some((1, false)), 1), Above::Keep);
        // A topmost window (like Task Manager) is in front of a normal game: front of the normal layer.
        assert_eq!(place_above(false, Some((7, true)), 1), Above::Top);
        // A game that is itself topmost, with another topmost window in front of it.
        assert_eq!(place_above(true, Some((7, true)), 1), Above::After(7));
    }

    #[test]
    fn sony_controllers_are_found_in_device_names() {
        assert!(is_sony_pad(r"\\?\HID#VID_054C&PID_09CC#7&2d4b6c5&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"));
        assert!(is_sony_pad(r"\\?\hid#vid_054c&pid_0ce6&col01#8&1e7b2c1&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"));
        assert!(is_sony_pad(r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054C_PID&05C4#9&abc&0&0000"));
        // Other Sony devices, other makers and an Xbox controller.
        assert!(!is_sony_pad(r"\\?\HID#VID_054C&PID_0001#7&2d4b6c5&0&0000"));
        assert!(!is_sony_pad(r"\\?\HID#VID_045E&PID_02FF&IG_00#9&bd4b8a5&0&0000"));
        assert!(!is_sony_pad(""));
    }

    #[test]
    fn layout_follows_the_choice_or_the_controller() {
        assert_eq!(resolve_layout("auto", false), PadLayout::Xbox);
        assert_eq!(resolve_layout("auto", true), PadLayout::Playstation);
        assert_eq!(resolve_layout("xbox", true), PadLayout::Xbox);
        assert_eq!(resolve_layout("playstation", false), PadLayout::Playstation);
        // Anything unknown (an old or edited settings file) behaves like auto.
        assert_eq!(resolve_layout("", true), PadLayout::Playstation);
    }

    #[test]
    fn layout_names_in_json() {
        assert_eq!(serde_json::to_string(&PadLayout::Playstation).unwrap(), "\"playstation\"");
        assert_eq!(serde_json::to_string(&PadLayout::Xbox).unwrap(), "\"xbox\"");
    }
}
