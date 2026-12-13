# Console commands

Press `~` in game. Tab completes command names, up and down recall history, and `help` prints
this list from the running game (which is always right, if this page drifts).

Launch arguments are console commands with a `+`: `cargo run -- +name alice +host`.
`exec FILE` runs a file of commands; that is how `tests/harness/*.cfg` and `cfg/bots.cfg` work.

## Playing

| Command | |
|---|---|
| `host [port]` | Start a LAN server (default port 27015). |
| `connect [ip[:port]]` | Join a server. With no address, joins the first one found on the LAN. |
| `disconnect` | Leave the server, or stop hosting. |
| `find` | Look for servers on the LAN. |
| `status` | Show connection and scores. |
| `lobby [url]` | Show or set the online lobby (default `https://fps.lastra.us`). Saved. |
| `games` | List the games in the lobby. |
| `create [ffa\|duel\|survival] [name]` | Start a game in the lobby and join it. You run it: the host-only commands work for you. |
| `join <id\|name>` | Join a game in the lobby, by its number or (the start of) its name. |
| `name <name>` | Set your player name. Saved. |
| `sens <value>` | Mouse sensitivity (default 0.07). Saved. |
| `fov <degrees>` | Field of view (default 80). Saved. |
| `sky [night\|dusk\|dawn\|day\|next]` | Time of day (default dusk). Saved. |
| `weapon <ak\|mp5\|glock\|shotgun\|sniper\|knife\|grenade\|flintlock>` | Switch weapons (also keys 1-8, the wheel, and Q). In a duel only the flintlock. |
| `reload` | Reload (also R). |
| `scoreboard <0\|1>` | Keep the scoreboard up (holding Tab also shows it). |
| `zoom <level>` | Sniper scope level; 0 is unscoped (also right click). |
| `kill` | Respawn somewhere else. In a duel, back to your start or watching spot. |
| `draw` | In a duel, after "Draw!": draw your pistol (also Space). Fired before it's fully up, a shot goes low. |
| `mode [ffa\|duel\|survival]` | The game mode (host or offline, or whoever runs an online game): free-for-all, a flintlock duel, or co-op survival against zombies. The current mode again starts it over. With no argument, prints the current one. |
| `pick <1\|2\|3>` | In survival, take one of the cards on offer (also keys 1-3). |
| `revive <on\|off>` | In survival, hold (or let go of) the revive key, E. |
| `quit` | Exit. |

Saved settings live in `~/.config/<game name>/config.cfg`, which is itself a list of console
commands run at startup.

## Bots

| Command | |
|---|---|
| `bot [x y z yaw]` | Spawn a practice bot (host or offline, or whoever runs an online game). With no arguments: 5 m in front of you, or at a spawn point online. |
| `bot_do <id\|all> <order> [arg]` | `idle walk run strafe back crouch stand jump reload fire weapon look pin free remove` |
| `bot_duel_aim <0..1>` | How often a dueling bot hits: 0 never, 1 always (default 0.5). In a duel, bots walk to their marks and fire back on their own. |

## Survival (hosting or offline)

| Command | |
|---|---|
| `give_card <name>` | Take a card now, if it could be offered (`give_card Twin Belt`). |
| `zombie [walker\|runner\|brute\|crawler\|bloater\|leaper] [x z [y]]` | A zombie now, 6 m in front of you or at x z, going for the nearest player. A y drops it from that height. |
| `next_wave` | End the breather now. |
| `end_wave` | Clear the wave's zombies now. |
| `offer <card>, <card>[, <card>]` | Offer these cards now, to try them out. |

[survival.md](survival.md) lists the cards and the probe values survival publishes.

## Scripts and tests

| Command | |
|---|---|
| `exec <file>` | Run a script of console commands. |
| `wait <seconds>` | Pause a script, in game time. |
| `state [key ...]` | Print probe values (all of them with no keys). |
| `assert <key> <op> <value>` | Check a probe value now. Ops: `== != < <= > >=`. |
| `wait_until <key> <op> <value> [seconds]` | Pause a script until a probe value matches (default 10 s). |
| `screenshot <name>` | Save a PNG (into `$SCREENSHOT_DIR` if set). |
| `tp <x> <y> <z>` | Teleport your character. |
| `look <yaw> <pitch>` | Set view angles in degrees. |
| `aim_mob <0\|1>` | Keep aiming at the nearest living mob's head as it's drawn here, so a test's shots go where a player would aim. |
| `sv_unlag [0\|1]` | On the server: judge shots at mobs where the shooter saw them (default 1), or, with 0, where they are now. For tests. |
| `spin <deg/s>` | Turn steadily; 0 stops. |
| `walk <secs> [right forward]` | Hold the movement keys from a script: forward, or that way (`1 0` is right). |
| `jump` | Jump, from a script. |
| `fire [shots]` | Pull the trigger from a script (a knife slash, a grenade throw). |
| `fire_alt [times]` | Right click from a script: knife stab, grenade lob. |
| `fire_hold <seconds> [alt]` | Hold the left (or right) button: charge a grenade for that long. |
| `pos` | Print your position and view angles. |
| `echo <text>`, `clear`, `help` | Print text, clear the console, list commands. |
| `hud <on\|off>` | Hide every overlay, for clean screenshots of the world. Commands still work while it is off. |
| `showgun <weapon\|off>` | A weapon's color portrait (its picture on survival's cards), full size. |
| `inspect <weapon\|off> [left\|right\|below\|above\|front\|back]` | A weapon's model filling the screen, straight on from one side, in an even light: for checking a model. |
| `perf_reset` | Start a performance measurement. |
| `perf [label]` | Print frame, CPU and GPU times since `perf_reset`. |
| `vid_fullscreen <0\|1>` | Borderless fullscreen on the current display. |

`docs/harness.md` explains how these fit together; `docs/perf.md` covers measuring speed.

## Graphics

| Command | |
|---|---|
| `r_quality <low\|medium\|high>` | Graphics preset, saved (default high). `low` is for laptops. |

The switches below change one thing at a time, for tracking down visual bugs and measuring
what each effect costs. They last until you quit.

| Command | |
|---|---|
| `r_aa <smaa\|taa\|fxaa\|off>` | Anti-aliasing (default smaa). |
| `r_ssao <0\|1>` | Screen-space ambient occlusion. |
| `r_bloom <0\|1>` | Bloom. |
| `r_fog <0\|1>` | Distance fog. |
| `r_contact <0\|1>` | Contact shadows. |
| `r_shadows <0\|1>` | Shadow maps on every light. |
| `r_lamp_shadows <count>` | How many of the lamps nearest you cast shadows (default 2). |
| `r_cascades <1-4>` | Shadow cascades for the sun or moon (default 4). |
| `r_viewmodel <0\|1>` | Draw your own gun. |
| `r_ambient <brightness>` | Flat fill light for inspecting models; 0 is off, 12 is a good test value. |
