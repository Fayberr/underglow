# Feature parity plan

What other Rocket League clients (LARP first, then Bakkboard, Alphy, rlbuddy, Hebnix, RocketSwap)
advertise and Underglow did not have. Their features were read from public descriptions, not tested.
No code is copied from any of them.

## Phase 1: changes to local game files

| Feature | State |
| --- | --- |
| Own sky per arena, or one for every arena | Built, written and put back on a copy of a real arena file, not yet seen in game |
| Own picture on banners, avatar borders, antenna flags | Built, written and put back on copies of real files, not yet seen in game |
| Own loading screen and startup window | Built, written and put back on copies of real files, not yet seen in game |
| Sound swaps, own sounds, muting | Built, written and put back on copies of real files, not yet heard in game. The two empty soundbanks in the game folder are hidden |
| Two-tone paint and glow | Built, written on a copy of a real wheel file, not yet seen in game |
| Put originals back by itself after the game closes | Built, not yet tried on a real game |
| Graphics presets | Built, set and put back on a copy of the real settings file |

How phase 1 was checked (2026-12-04): 22 MB of real game files were copied from the PC, every change
above was written into the copies, each changed package was read back by the engine's own check, and
Restore Originals gave back every file byte for byte.

## Phase 2: Rocket League's official Stats API

Only the documented local feed (https://www.rocketleague.com/developer/stats-api).

| Feature | State |
| --- | --- |
| Switch the feed on from the app | Built (it was already on, on the one PC checked) |
| Live score with boost for your own team | Built, format checked against a live online match |
| Session stats and match history | Built, not yet tried through a full match |
| Overlay window during a match | Built; stays over the game window (also while another screen has the focus), behind any window in front of the game; layout checked on a Windows desktop with made-up windows (`tools/overlay-stack-test`), not yet seen over the real game |
| Own goal, save, demo, win and loss sounds | Built, not yet heard in game |
| Fastest goal speed | Built (session and history) |
| Controller input in the overlay | Built: drawn as an Xbox or PlayStation controller (automatic, or chosen). Reads XInput, so PlayStation controllers need Steam Input or DS4Windows; keyboards are not read |
| Discord status | Built (Rich Presence). Uses Underglow's own Discord application, with its title, picture and a website button; shows menus, free play, training or the match mode the whole time the game runs. The player only switches it on, on the Stats page |
| Peak MMR tag | Built (0.2.31, off by default, setting "Show peak MMR" on the Stats page). The game's feed has no rank, so each player's highest 2v2 rating is read from their public rlstats.net profile (highest Doubles value on its chart, so the highest rating that site has seen). One page at a time, 5 s apart as its robots.txt asks, answers kept for hours, only while the setting is on; the names of the players in the match are sent to rlstats.net. Hover the Peak tag for the 1v1, 2v2 and 3v3 peaks (one page holds all three, so no extra requests). The "Main MMR" choice (default 2v2) decides which mode gets the crown, worn by the player with the highest peak of the match once every lookup is in (two rated players needed), and which number a click copies. Other sites (tracker.gg) stay out: they do not allow apps to read them without permission |

## Phase 3: checked, not built

Looked at the game's file list on 2026-12-04:

- **Cube ball.** The ball is not its own file. It sits inside the game mode packages
  (`GameInfo_*_SF.upk`) together with the rules of the mode, so a cube ball means rewriting the
  game mode. Online the server would still play a round ball, so your screen would disagree with
  the match. Ball pictures (already built) stay the safe way to change the ball.
- **Menu background.** The main menu is its own map (`MENU_Main_p.upk`). An arena put in its
  place has no spot for your car or the menu camera, so the menu would most likely break (not tried). Not built.
- **Scoreboard and HUD colours.** The scoreboard is most likely a Flash (Scaleform) file inside `GFX_HudMatchInfo_SF.upk`.
  Recolouring it means editing that Flash file, which the engine cannot do yet. The boost meter,
  which the engine can edit, is built.
- **Titles.** Titles come from the game's servers while it runs. Changing what you see would need
  changing the running game's memory, which is left out (see below).

## Left out on purpose

These put the account at risk or deceive other players:

- Reading or writing the running game's memory, injecting into a game protected by Easy Anti-Cheat
- Spawning items or changing the game live
- Faking rank, name, ping or friends for other players to see
- Pressing keys for the player (quick chat, auto GG, instant suite, replay saver)
- Removing chat or name filtering
- Bypassing Easy Anti-Cheat

Also left out because they are large projects of their own: a Lua plugin SDK and RLBot.
