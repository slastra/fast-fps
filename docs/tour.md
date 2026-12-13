# A tour of the code

Every source file starts with a comment saying what it is for. This page is the map.

## The idea

- **The console is the interface.** Hosting, joining, settings, bots and tests are all console
  commands (`~` in game, `+command` on the command line, or a script). The one menu (M) only
  runs those commands for you, so it can't do anything the console can't.
- **The server decides, clients ask.** One machine is the authority for damage, score and
  spawning. "Server" includes playing offline: the same code runs either way.
- **You move yourself.** Each machine simulates its own character and tells the server where
  it is. That trusts clients, which is fine among friends on a LAN.
- **Looks are generated.** The map, the sky, the guns and their icons and the bodies are all
  built from code at startup. The sounds are recordings made with an AI model
  (`scripts/sounds.py`), embedded in the binary from `assets/sounds/`, as are the HUD font
  and the cards' icons (from game-icons.net, `scripts/card-icons.sh`).
  Nothing is loaded from files at run time, which is also what lets the game run in a
  browser.

## Folders

```
src/
  main.rs        Assembles the app from the plugins below: the game, or with
                 --dedicated, a headless server. Nothing else.
  dedicated.rs   The headless server: options, stdin console, status lines, the game's log.
  platform.rs    What differs in the browser version: settings, launch lines,
                 reading scripts, mouse capture.
  config.rs      The game's name and the numbers you are most likely to tune.
  physics.rs     Collision layers: who can touch whom.
  render.rs      The camera and its post-processing: bloom, shadows, anti-aliasing.
  sky.rs         The four times of day: sky dome, sun or moon, light, fog, exposure.
  duel.rs        The duel as you see it: marks, banners, the bell, the quick draw.

  survival/      Co-op survival (`mode survival`), shared and as you see it.
    cards.rs       The card table, and what a hand of cards adds up to.
    cracks.rs      The cracks (opened breaches in the wall), the keep's doors.
    looks.rs       Each kind of zombie: its eight bodies (the bloater's modeled), dot eyes,
                   gait.
    sounds.rs      Groans, the leaper's screech, the drums and gong, breaking stone, and more.
    protocol.rs    Survival's wire types.
    hud.rs         The tracker, the wave banner, teammates, being down, the revive prompt,
                   the end of a run. All in the HUD's flat style, like the cards.
    bites.rs       Being bitten: green at the screen's edges, the bite count, a green bar.
    perks.rs       The zombie perks: each one's name, tier, and the words on its card.
    marks.rs       A zombie's perks drawn on its body; elites a tenth bigger.
    perk_card.rs   The red card when a new zombie perk joins the run.
    draft_ui.rs    The cards: flat panels, rarity in the bottom edge.
    art.rs         The cards' icons (game-icons.net, listed in art/icons.txt), built in.
    scene.rs       Broken breaches, pickups, burning and frozen zombies, arcs, bursts, gas.
    mod.rs         Card keys, revive key, movement limits while down, probe values.
  lowpoly.rs     The shape kit: beveled blocks, crates, barrels, rocks, pines, grass, lofts.
  kit.rs         Parts for bodies and guns built from those shapes.

  console/       The drop-down console. The whole user interface.
    mod.rs         Commands, the registry, typing, `help`.
    ui.rs          The panel.
    script.rs      Launch arguments, `exec` files, `wait`. The test harness runs on this.
    settings.rs    Values saved to config.cfg between runs.

  net/           Multiplayer plumbing.
    protocol.rs    Everything sent over the network. Start here.
    session.rs     host / connect / disconnect / status / name.
    discovery.rs   Finding games on the LAN.
    lobby.rs       lobby / games / create / join: playing online. Keeps the last list for the menu.
    transport.rs   Opening connections: UDP natively, not yet in a browser.
    admin.rs       Sending host-only commands to the server you're on.

  server/        The rules. Runs when hosting or offline, never on a client.
    mod.rs         The order the rules run in each frame.
    players.rs     Joining, leaving, spawning, positions, hitboxes.
    combat.rs      A shot or knife swing arrives; decide what it hit and what that does.
    grenades.rs    Thrown grenades: their flight, fuse and blast.
    dummies.rs     Practice targets.
    bots.rs        Practice bots and the `bot` commands. Dueling bots fire back.
    rules.rs       Game modes: `mode`, the `Rules`, `Died`, and the other hooks a mode uses.
    duel.rs        The duel game mode (`mode duel`): rounds, marks, who's in and out.
    survival/      Survival's rules: waves, zombies and their kinds and minds, the grid they
                   find their way on (nav.rs), what they hear, bites (infection.rs), the
                   bloater's goo (goo.rs), zombie
                   perks and special waves (perks.rs, waves.rs), going down, drops, the draft,
                   ammo effects, limbs, and its lines in the game's log.
    admin.rs       Who runs a dedicated server's game, and their commands from afar.
    log.rs         The game's log: lines a dedicated server prints for after a session.
    noise.rs       Noises for a mode's creatures to hear: shots, blasts, running, landing.

  player/        The character you control.
    mod.rs         Spawning it, reporting its position, respawning.
    input.rs       Key bindings and mouse capture.
    view.rs        The view rig, sensitivity, field of view.

  weapon/        Guns, the knife, the grenade and the flintlock.
    defs.rs        Stats and spray patterns. Tune or add weapons here.
    armory.rs      What each weapon looks like.
    models.rs      The kit weapons are built from: boxes, tubes, balls, side outlines.
    arsenal.rs     What you're holding, switching, the scope.
    firing.rs      Accuracy, shooting, reloading, recoil.
    knife.rs       Slashes and stabs.
    throw.rs       Throwing the grenade.
    view_model.rs  The gun on your screen and in other players' hands.
    handling.rs    How the gun in your hands moves: each weapon's recoil, its reload, and
                   its moving pieces (slide, bolt, magazine, the flintlock's lock).
    icons.rs       HUD icons and color portraits, rendered from the gun models at startup.
    fx.rs          Tracers, sparks, bullet holes.
    blast.rs       Grenades in flight, explosions and gun smoke, as everyone sees them.

  avatar/        Other players' bodies.
    rig.rs         The skeleton: eleven bones and their boxes.
    ik.rs          Two-bone inverse kinematics.
    anim.rs        Turns "moving at this speed, crouched, aiming up" into a pose.
    physique.rs    People's bodies from a handful of numbers (height, head, shoulders,
                   bust, waist, hips, weight, limbs, hair): a male and a female form.
    ragdoll.rs     Physics corpses, and limbs that have come off.
    mob.rs         Bodies for a mode's enemies (`Mob`): up to eight per kind, each a
                   shared set of meshes; limbs a mob has lost fall off.
    interp.rs      Drawing mobs a moment in the past, between the states the server sent,
                   on a clock of server ticks that shots are judged by.

  world/         The map.
    arena.rs       The layout. Edit this to change the map.
    builder.rs     block, trim, ramp, crate_stack, barrel, rock, bush, pine, pillar;
                   merges static meshes per area (finish).
    lights.rs      Lamps, the campfire, embers and fireflies.
    dummy.rs       How practice dummies look and react.

  hud/           The heads-up display.
    mod.rs         The theme and the layout: every element is spawned here.
    crosshair.rs   Accuracy crosshair, reload bar, scope.
    panels.rs      Health, weapon and ammo, slots, status, scoreboard.
    feed.rs        The kill feed.
  menu/          The game menu (M): join, create, offline, LAN, your name. Its buttons run
                 console commands; `menu` and `menu_press` drive it from scripts.
    mod.rs         What it does: opening, the buttons' commands, the name field.
    ui.rs          How it looks, and hiding the HUD under it.
  sound/         Sound effects, embedded from assets/sounds/, heard from where they're made;
                 footsteps (steps.rs).
  debug/         Commands for testing: screenshot, tp, look, r_* switches, the probe, and fit
                 (state / assert / wait_until).

lobby/           The online lobby: a small program of its own, no Bevy. Lists games,
                 starts a dedicated server for each, hands out connect tokens, and
                 serves the browser version.
web/             The page the browser version runs in (index.html).
Dockerfile       The lobby and the headless game in one image, for hosting.

scripts/
  harness.sh     Run console scripts against the game; PASS or FAIL.
  check.sh       Format, lint, unit tests and every scenario.
  new-game.sh    Start a new game from this project.
  web.sh         Build the browser version into dist/web.
  web-harness.sh Run console scripts in the browser version, in Chrome.
tests/harness/   The scripted scenarios, and suite.txt listing what check.sh runs.
cfg/             Console scripts for players (cfg/bots.cfg).
assets/          The HUD font and its license, sounds, the cards' icons.
```

## What happens when you shoot someone

Following one shot through the code shows how the pieces connect.

1. **`weapon/firing.rs` `fire`** (your machine). You click. It works out the direction from the
   view rig, the spray pattern and the accuracy cone, draws your tracer immediately, and sends
   a `Fire` message with the directions.
2. **`server/combat.rs` `receive_fire`** (the server). It ray casts each direction against the
   world and the hitboxes, with mobs where they were on your screen (`server/lagcomp.rs`). On a hit it lowers `Health`, and on a kill it updates `Score`,
   tells the victim where to respawn (`Respawn`), and writes to the kill feed (`Feed`).
3. The server sends `ShotFx` to everyone else (so they see a tracer), `HitConfirm` to you (so
   your crosshair flashes), and `Damaged` to everyone (so the victim flinches or ragdolls).
4. **`Health` and `Score` are replicated components**, so every machine's copy updates on its
   own. `hud/panels.rs` just reads them.
5. **`avatar/mod.rs` `damaged`** (every machine). On `Damaged` it knocks the victim's upper
   body, or on a kill builds a ragdoll at the position in the message.

A knife swing takes the same road with a `Melee` message (`weapon/knife.rs`, then
`receive_melee` in `server/combat.rs`). A grenade is different because it exists for a while:

1. **`weapon/throw.rs`** charges while the button is held, then sends `Throw` with the strength.
2. **`server/grenades.rs` `receive_throws`** spawns a physics body with a fuse and a
   replicated `Projectile`, so every client sees it fly (`weapon/blast.rs` gives it a model
   and moves it to the replicated position).
3. **`tick_grenades`** sets it off: everyone within range whom no wall shields takes damage
   through the same `Hits` helper the guns use (`server/combat.rs`), so kills, the feed and
   respawns follow one set of rules. Then `Exploded` goes to everyone for the flash, smoke,
   scorch mark and bang.

Two kinds of thing cross the network, both defined in `net/protocol.rs`:

- **Replicated components** (`Player`, `Pose`, `Health`, `Score`, `Loadout`, …): the server
  owns them and every client gets a copy that stays up to date.
- **Messages**: one-off events. Client to server (`MoveInput`, `Fire`, `SetName`, …) to ask
  for something; server to clients (`ShotFx`, `Damaged`, `Respawn`, …) to announce something.

## What runs where

| | Offline | Host | Client |
|---|---|---|---|
| `server/` rules | yes | yes | no |
| Your own movement (`player/`) | yes | yes | yes |
| Drawing others (`avatar/`), effects, HUD | yes | yes | yes |
| Bots | yes | yes | seen as players |

The switch is one run condition, `in_state(ClientState::Disconnected)`, read as "this machine
is not a client". When you `connect`, your local world is thrown away and replaced by the
server's (`net/session.rs`).

A **dedicated server** (`fast-fps --dedicated`, `dedicated.rs`) is the Host column with nobody
sitting at it: the `server/` rules and the world's colliders, with no window, GPU, sound,
HUD or player of its own. Only `console`, `net`, `world`, `server` and `dedicated` are
added (`main.rs`). So **server code must not need the local player**: anything in `server/`
that reads `LocalPlayer`, the camera or a HUD resource has to cope with it being absent, or
the dedicated server panics or quietly does nothing. `tests/harness/dedicated_*.cfg` and
`online_*.cfg` catch that.

## Each frame, roughly

1. **PreUpdate**: input is read; the console issues at most one script line; network messages
   arrive; the server rules run in the order listed in `server/mod.rs`.
2. **Fixed update** (64 times a second): physics and the character controller.
3. **Update**: every console command handler; weapons (the ordered chain in `weapon/mod.rs`);
   animation; effects; HUD.
4. **PostUpdate**: the console prints; replication is sent.

Console commands are issued in PreUpdate so that every handler, in any module, sees them in
Update of the same frame. That is what lets a test script rely on "one line, one frame".
