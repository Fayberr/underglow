# Feature parity plan

What other Rocket League clients (LARP first, then Bakkboard, Alphy, rlbuddy, Hebnix, RocketSwap)
advertise and Underglow did not have. Their features were read from public descriptions, not tested.
No code is copied from any of them.

## Phase 1: changes to local game files

| Feature | State |
| --- | --- |
| Own sky per arena, or one for every arena | Built, not yet seen in game |
| Own picture on banners, avatar borders, antenna flags | Built, not yet seen in game |
| Own loading screen and startup window | Built, not yet seen in game |
| Sound swaps, own sounds, muting | Built, not yet seen in game |
| Two-tone paint and glow | Built, not yet seen in game |
| Put originals back by itself after the game closes | Built, not yet tried on a real game |
| Graphics presets | Built, not yet tried on a real game |

## Phase 2: Rocket League's official Stats API

Only the documented local feed (https://www.rocketleague.com/developer/stats-api).

| Feature | State |
| --- | --- |
| Switch the feed on from the app | Built (on most PCs it is already on, measured on one) |
| Live score with boost for your own team | Built, format checked against a live online match |
| Session stats and match history | Built, not yet tried through a full match |
| Overlay window during a match | Built, not yet seen over the game |
| Own goal, save, demo, win and loss sounds | Built, not yet heard in game |
| Fastest goal speed | Built (session and history) |
| Input overlay | Not built: would need reading the controller, left for later |
| Discord status | Needs a Discord application ID |
| Ranks and MMR | Needs a third-party source, none checked yet |

## Phase 3: not sure it can be done well

Scoreboard and HUD colours, cube ball, team and arena colours, menu backgrounds, titles.

## Left out on purpose

These put the account at risk or deceive other players:

- Reading or writing the running game's memory, injecting into a game protected by Easy Anti-Cheat
- Spawning items or changing the game live
- Faking rank, name, ping or friends for other players to see
- Pressing keys for the player (quick chat, auto GG, instant suite, replay saver)
- Removing chat or name filtering
- Bypassing Easy Anti-Cheat

Also left out because they are large projects of their own: a Lua plugin SDK and RLBot.
