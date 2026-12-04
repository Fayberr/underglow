//! Decides when to put the original files back by itself: after Rocket League was seen running
//! and has since closed.

use serde::{Deserialize, Serialize};

/// Looks without the game before it counts as closed. The game's process can vanish for a moment
/// while it hands over to itself during startup.
const GONE_LOOKS: u8 = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AfterGame {
    /// The game has been seen running since Underglow started it.
    pub seen: bool,
    #[serde(skip)]
    gone: u8,
}

impl AfterGame {
    /// Takes one look at whether the game runs. True when it is time to restore.
    pub fn look(&mut self, running: bool) -> bool {
        if running {
            self.seen = true;
            self.gone = 0;
        } else if self.seen {
            self.gone = self.gone.saturating_add(1);
        }
        self.gone >= GONE_LOOKS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_only_after_the_game_ran_and_stayed_closed() {
        let mut w = AfterGame::default();
        for _ in 0..20 {
            assert!(!w.look(false), "the game has not started yet");
        }
        assert!(!w.look(true));
        assert!(!w.look(false));
        assert!(!w.look(false));
        assert!(!w.look(true), "it came back");
        assert!(!w.look(false));
        assert!(!w.look(false));
        assert!(w.look(false));
        assert!(w.look(false), "stays due until it was done");
    }
}
