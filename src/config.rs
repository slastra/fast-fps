//! The game's identity and the numbers you are most likely to tune.
//!
//! Two other places hold most of the remaining "content":
//! - weapons: `weapon/defs.rs`
//! - the map: `world/arena.rs`

use bevy::math::Vec3;

/// The game's name, taken from `Cargo.toml`. It names the window, the settings
/// folder and the LAN beacon, and seeds [`PROTOCOL_ID`], so renaming the
/// package is all it takes to make a copy of this project its own game.
pub const GAME_NAME: &str = env!("CARGO_PKG_NAME");

// --- Network ---------------------------------------------------------------

/// UDP port a host listens on unless `host <port>` says otherwise.
pub const DEFAULT_PORT: u16 = 27015;
/// UDP port for the "a game is hosted here" LAN broadcast.
pub const DISCOVERY_PORT: u16 = 27016;
pub const MAX_CLIENTS: usize = 16;
/// Peers must agree on this to connect. It is a hash of [`GAME_NAME`], so two
/// different games built from this project never join each other.
pub const PROTOCOL_ID: u64 = fnv1a(GAME_NAME);
/// Seconds a lobby's connect token stays valid. A game server also refuses
/// tokens older than this.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // no tokens in a browser yet
pub const CONNECT_TOKEN_SECS: u16 = 30;
/// The online lobby that lists games and starts new ones (`lobby/`).
/// Players can point at another with the `lobby` command.
pub const DEFAULT_LOBBY: &str = "https://fps.lastra.us";
/// How many times a second a dedicated server (`--dedicated`) runs its game
/// loop. A listen server runs at its frame rate instead.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // no server in a browser
pub const DEDICATED_TICK_HZ: f64 = 60.0;
/// A dedicated server with no players for this many seconds shuts down.
pub const IDLE_SECS: f32 = 120.0;

/// At most this many mobs' states are sent each tick, the ones that matter
/// most first (`server/netmob.rs`). Replication ticks 64 times a second, so
/// with 90 zombies near ones go about 30 times a second and far ones about
/// 8, in under 30 KB/s a client.
pub const NET_MOB_BUDGET: usize = 24;
/// A mob within this many meters of a player is near, and sent most often;
/// within [`NET_MOB_MID`], half as often; farther, a quarter.
pub const NET_MOB_NEAR: f32 = 15.0;
pub const NET_MOB_MID: f32 = 40.0;
/// Clients draw mobs this far in the past, between two states the server
/// sent, so a lost packet or two never shows (`avatar/interp.rs`).
pub const NET_INTERP_SECS: f32 = 0.1;
/// Past the newest state it has, a client carries a mob on along its
/// velocity for at most this long, then holds it.
pub const NET_EXTRAPOLATE_SECS: f32 = 0.15;
/// The server judges a shot against where mobs were on the shooter's
/// screen, as far back as this (`server/lagcomp.rs`). Longer would let a
/// laggy player hit zombies that have already got round a corner.
pub const NET_UNLAG_SECS: f32 = 0.25;

// --- Player ----------------------------------------------------------------

pub const MAX_HEALTH: f32 = 100.0;
/// How wide a player's body is, from its middle.
pub const PLAYER_RADIUS: f32 = 0.4;
/// Top running speed in m/s. Quake-fast by default.
pub const RUN_SPEED: f32 = 12.0;
/// Running speed with the knife out, as a multiple of [`RUN_SPEED`].
pub const KNIFE_SPEED_SCALE: f32 = 1.1;
/// Crouch-walking speed as a fraction of [`RUN_SPEED`].
pub const CROUCH_SPEED_SCALE: f32 = 1.0 / 3.0;
/// How high a jump goes, in meters.
pub const JUMP_HEIGHT: f32 = 1.8;
/// Downward acceleration in m/s².
pub const GRAVITY: f32 = 29.0;
/// Degrees turned per mouse count, until `sens` changes it.
pub const DEFAULT_SENS: f32 = 0.07;
/// Vertical field of view in degrees, until `fov` changes it.
pub const DEFAULT_FOV: f32 = 80.0;
/// Fall below this height and you respawn.
pub const KILL_HEIGHT: f32 = -15.0;

// --- Combat ----------------------------------------------------------------

/// How far a bullet travels, in meters.
pub const SHOT_RANGE: f32 = 250.0;
/// How long a practice dummy stays down.
pub const DUMMY_DOWN_SECS: f32 = 3.0;

// --- Duel (`mode duel`, see server/duel.rs) --------------------------------

/// Where each round starts: the duelists stand back to back here, in the
/// open yard south of the keep. Collider-center height, like `SPAWNS`.
pub const DUEL_START: Vec3 = Vec3::new(0.0, 1.2, 15.0);
/// The two marks the duelists walk to, one each way along the yard.
pub const DUEL_MARKS: [Vec3; 2] = [Vec3::new(0.0, 0.0, 9.0), Vec3::new(0.0, 0.0, 21.0)];
/// How close to the center of a mark counts as standing on it, in meters.
pub const DUEL_MARK_RADIUS: f32 = 0.9;
/// Seconds from both duelists reaching their marks to "Draw!", picked at
/// random in this range so nobody can count it.
pub const DUEL_STEADY_SECS: (f32, f32) = (1.5, 3.0);
/// After "Draw!", a round with no winner ends after this long.
pub const DUEL_ROUND_SECS: f32 = 45.0;
/// How long the round's result and the duel's result stay on screen.
pub const DUEL_ROUND_OVER_SECS: f32 = 3.0;
pub const DUEL_OVER_SECS: f32 = 5.0;
/// Where everyone who isn't dueling watches from: the yard's west edge.
pub const DUEL_WATCH: Vec3 = Vec3::new(-9.5, 1.2, 15.0);
/// From the bell until "Draw!" is over, a duelist can't leave their mark: the
/// body stays within this distance of its center, in meters, and can't jump.
/// That leaves room to lean aside, not to run.
pub const DUEL_ROOM: f32 = 0.6;
/// Seconds to bring the pistol up from the holster once you draw (Space).
pub const DUEL_RAISE_SECS: f32 = 0.5;
/// How far below your aim a shot goes if fired the moment you draw, in
/// degrees. It shrinks to nothing as the pistol comes up.
pub const DUEL_LOW_DEG: f32 = 25.0;

// --- Survival (`mode survival`, see server/survival/) ----------------------

/// Zombies in the first wave for one player; each wave after brings
/// `SURVIVAL_WAVE_GROWTH` more. Each player past the first adds
/// `SURVIVAL_EXTRA_PLAYER` of that again.
pub const SURVIVAL_WAVE_START: u16 = 9;
pub const SURVIVAL_WAVE_GROWTH: u16 = 6;
pub const SURVIVAL_EXTRA_PLAYER: f32 = 0.6;
/// Every kind's health is this much of its table value (`zombies::KINDS`):
/// a horde of many weaker zombies rather than a few sponges.
pub const SURVIVAL_HORDE_HEALTH: f32 = 0.6;
/// Each zombie walks this much faster or slower than its kind, at random,
/// so a crowd spreads out instead of marching in step.
pub const SURVIVAL_PACE_SPREAD: f32 = 0.15;
/// How far to one side of the shared way each zombie keeps (meters, at
/// most), so a crowd comes as a front rather than a file.
pub const SURVIVAL_LANE: f32 = 1.0;
/// Seconds between waves (the draft), and before the very first wave.
/// From wave `SURVIVAL_LATE_WAVE` on, the breather is
/// `SURVIVAL_LATE_BREATHER_SECS` instead.
pub const SURVIVAL_BREATHER_SECS: f32 = 15.0;
pub const SURVIVAL_FIRST_BREATHER_SECS: f32 = 5.0;
pub const SURVIVAL_LATE_WAVE: u16 = 10;
pub const SURVIVAL_LATE_BREATHER_SECS: f32 = 8.0;
/// Each wave makes zombies this much tougher than the last (0.04 is 4%).
pub const SURVIVAL_HEALTH_GROWTH: f32 = 0.04;
/// Every this many waves another zombie perk joins the run's pool
/// (`survival/perks.rs`), and about half that wave has it.
pub const SURVIVAL_PERK_EVERY: u16 = 5;
/// A zombie's chance of a perk from the pool: this much a wave past wave 3,
/// up to `SURVIVAL_PERK_MOST`; each more perk at half the chance of the
/// last, up to `SURVIVAL_MAX_PERKS`.
pub const SURVIVAL_PERK_CHANCE: f32 = 0.03;
pub const SURVIVAL_PERK_MOST: f32 = 0.6;
pub const SURVIVAL_MAX_PERKS: u32 = 3;
/// What the perks do: Keen Ears hears this much farther; Frenzy swings this
/// much more often below half health; Regrowth heals this share of its
/// health a second after this long unhit; Thick Skull takes this much of a
/// body shot; Rise Again gets up this long after dying.
pub const PERK_KEEN_EARS: f32 = 1.5;
pub const PERK_FRENZY: f32 = 1.5;
pub const PERK_REGROWTH: f32 = 0.03;
pub const PERK_REGROWTH_AFTER: f32 = 3.0;
pub const PERK_THICK_SKULL: f32 = 0.5;
pub const PERK_RISE_SECS: f32 = 3.0;
/// A Volatile zombie's gas when it dies: how far it reaches, how long it
/// lingers, and what it does each half second.
pub const PERK_VOLATILE_RADIUS: f32 = 1.8;
pub const PERK_VOLATILE_SECS: f32 = 2.5;
pub const PERK_VOLATILE_TICK: f32 = 3.0;
/// Special waves: the first, and every this many after (rush, brutes,
/// blackout, in turn).
pub const SURVIVAL_SPECIAL_FROM: u16 = 8;
pub const SURVIVAL_SPECIAL_EVERY: u16 = 5;
/// Ammo drops thin out this much a wave, down to this share of the usual.
pub const SURVIVAL_AMMO_FADE: f32 = 0.01;
pub const SURVIVAL_AMMO_FLOOR: f32 = 0.7;
/// Seconds the end of a run stays on screen before the next one starts.
pub const SURVIVAL_OVER_SECS: f32 = 10.0;
/// At most this many zombies at once; the rest wait at the cracks.
pub const SURVIVAL_MAX_ALIVE: usize = 72;
/// Seconds between zombies coming through the cracks (each from another
/// crack than the last).
pub const SURVIVAL_SPAWN_SECS: f32 = 0.37;
/// A downed player bleeds out after this long, unless revived.
pub const SURVIVAL_BLEED_SECS: f32 = 30.0;
/// Holding the revive key (E) this long, this close, brings them back.
pub const SURVIVAL_REVIVE_SECS: f32 = 3.0;
pub const SURVIVAL_REVIVE_RANGE: f32 = 1.8;
/// Health after a revive (the Rally perk gives more).
pub const SURVIVAL_REVIVE_HEALTH: f32 = 40.0;
/// Spare magazines a new gun comes with, and a run starts with for the Glock.
pub const SURVIVAL_START_MAGS: u16 = 3;
/// How often a killed zombie drops an ammo box, or a medkit, and the same
/// with the Scavenger perk. There are many zombies, so a drop is rarer.
pub const SURVIVAL_AMMO_DROP: f32 = 0.15;
pub const SURVIVAL_MED_DROP: f32 = 0.03;
pub const SURVIVAL_SCAVENGER_AMMO_DROP: f32 = 0.3;
pub const SURVIVAL_SCAVENGER_MED_DROP: f32 = 0.12;
/// The tallest step a zombie walks up (a curb, a ramp's lip). Anything
/// taller is a wall to it.
pub const SURVIVAL_ZOMBIE_STEP: f32 = 0.45;
/// Walk within this of a pickup to take it; it lasts this long.
pub const SURVIVAL_PICKUP_RANGE: f32 = 1.3;
pub const SURVIVAL_PICKUP_SECS: f32 = 30.0;
/// Health a medkit gives back. It also cures bites.
pub const SURVIVAL_MEDKIT: f32 = 35.0;
/// Each zombie bite drains a point of health this often, until the wave
/// ends, a medkit or a revive; bites stack up to this many. The drain never
/// takes the last point (`server/survival/infection.rs`).
pub const SURVIVAL_BITE_SECS: f32 = 3.0;
pub const SURVIVAL_MAX_BITES: u8 = 5;
/// Pressing up against a zombie is a bite too, at most once this often
/// (`server/survival/infection.rs`). You can't walk through one: its body
/// stops you (`avatar/mob.rs`).
pub const SURVIVAL_TOUCH_BITE_SECS: f32 = 1.5;
/// How much further than bodies touching still counts, so a zombie you're
/// pushed up against bites.
pub const SURVIVAL_TOUCH_SLACK: f32 = 0.15;
/// A bloater leaves a puddle of goo every this many meters it walks, and a
/// wide one where it bursts. Standing in goo is a bite every
/// `SURVIVAL_GOO_BITE_SECS`. The goo stays until the wave ends; past
/// `SURVIVAL_GOO_MAX` puddles the oldest dries up (`server/survival/goo.rs`).
pub const SURVIVAL_GOO_SPACING: f32 = 1.8;
pub const SURVIVAL_GOO_BITE_SECS: f32 = 2.0;
pub const SURVIVAL_GOO_MAX: usize = 96;
pub const SURVIVAL_GOO_BURST: f32 = 1.5;
/// How much damage takes off a zombie's leg, and an arm, against its full
/// health (`server/survival/limbs.rs`).
pub const SURVIVAL_LEG_HEALTH: f32 = 0.35;
pub const SURVIVAL_ARM_HEALTH: f32 = 0.25;
/// A zombie without a leg crawls at this much of its speed. One without an
/// arm hits for this much, and one without either only bites, for less.
pub const SURVIVAL_LEGLESS_SPEED: f32 = 0.45;
pub const SURVIVAL_ONE_ARM_DAMAGE: f32 = 0.6;
pub const SURVIVAL_ARMLESS_DAMAGE: f32 = 0.3;

// --- Noise and zombie minds (`server/noise.rs`, `server/survival/`) ---------

/// How far away each noise is heard, in meters (half that through a wall).
pub const NOISE_LIGHT_GUN: f32 = 24.0;
pub const NOISE_RIFLE: f32 = 30.0;
pub const NOISE_HEAVY_GUN: f32 = 40.0;
pub const NOISE_BLAST: f32 = 45.0;
pub const NOISE_KNIFE: f32 = 4.0;
pub const NOISE_RUN: f32 = 8.0;
pub const NOISE_LANDING: f32 = 6.0;
/// A zombie that spots someone calls the others this far around.
pub const NOISE_ALERT: f32 = 10.0;
/// Running faster than this (m/s) is heard, every this many seconds.
pub const NOISE_RUN_SPEED: f32 = 6.0;
pub const NOISE_RUN_EVERY: f32 = 0.4;
/// A zombie that has seen or heard nothing this long goes looking for the
/// nearest player, this much slower than when it hunts.
pub const SURVIVAL_QUIET_SECS: f32 = 8.0;
pub const SURVIVAL_DRIFT_SPEED: f32 = 0.7;
/// A hunting zombie that hasn't seen its prey this long goes to where it last
/// saw them; one that reaches a noise looks around this long.
pub const SURVIVAL_LOSE_SECS: f32 = 6.0;
pub const SURVIVAL_LOOK_SECS: f32 = 3.0;

/// Where players start, and come back after bleeding out: inside the keep.
pub const SURVIVAL_KEEP: [Vec3; 4] = [
    Vec3::new(-2.0, 1.2, 2.5),
    Vec3::new(-2.0, 1.2, -2.5),
    Vec3::new(2.0, 1.2, 2.5),
    Vec3::new(2.0, 1.2, -2.5),
];

// --- Corpses ---------------------------------------------------------------

/// Corpses falling under physics at once; past this the oldest settles
/// early. Settled corpses cost nothing to simulate, so many more can lie
/// around: past `MAX_BODIES` the oldest starts sinking early.
pub const MAX_RAGDOLLS: usize = 6;
pub const MAX_BODIES: usize = 32;
/// Seconds before a corpse stops moving, and before it sinks into the
/// ground and is gone.
pub const RAGDOLL_SETTLE_SECS: f32 = 5.0;
pub const RAGDOLL_SECS: f32 = 12.0;
/// A killed mob (a game mode's enemy) stays this long before the server
/// removes it, so every client has made its ragdoll by then.
pub const MOB_CORPSE_SECS: f32 = 1.5;

/// FNV-1a, usable in a `const`.
const fn fnv1a(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    hash
}
