//! The authoritative game rules.
//!
//! Despite the name this also runs offline: everything here is active
//! whenever this machine is *not* a client, which covers single player and
//! hosting. Clients never run it; they see the results through replication.
//!
//! - [`players`]: joining, leaving, spawning, movement and hitboxes.
//! - [`combat`]: turning `Fire` and `Melee` messages into damage and kills.
//! - [`grenades`]: thrown grenades, their flight and their blast.
//! - [`dummies`]: the practice targets.
//! - [`netmob`]: sending mobs a few at a time, by how much they matter.
//! - [`lagcomp`]: judging shots at mobs where the shooter saw them.
//! - [`bots`]: practice bots driven from the console.
//! - [`rules`]: what game modes share: `Rules`, the `mode` command, deaths.
//! - [`duel`]: the duel game mode (`mode duel`).

mod admin;
mod bots;
pub mod combat;
mod duel;
mod dummies;
mod grenades;
pub mod lagcomp;
pub mod log;
mod netmob;
pub mod noise;
pub mod players;
pub mod rules;
mod survival;

use bevy::prelude::*;
use bevy_replicon::prelude::*;

pub use players::PlayerClient;

use crate::dedicated::Dedicated;
use crate::server::{
    combat::{
        Boom, BotShot, HitLanded, clear_corpses, receive_bot_shots, receive_fire, receive_melee,
    },
    dummies::{ensure_dummies, move_dummies, tick_downed},
    grenades::{receive_throws, tick_grenades},
    players::{
        ensure_local_player, hitboxes_follow_pose, on_client_authorized, on_client_removed,
        receive_moves, receive_names, receive_select, receive_suicide, stamp_joined,
    },
};

pub(super) fn plugin(app: &mut App) {
    let authority = in_state(ClientState::Disconnected);
    log::plugin(app);
    noise::plugin(app);
    app.add_message::<BotShot>()
        .add_message::<HitLanded>()
        .add_message::<Boom>()
        .add_systems(
            PreUpdate,
            (
                // A dedicated server has nobody sitting at it.
                ensure_local_player.run_if(not(resource_exists::<Dedicated>)),
                stamp_joined,
                ensure_dummies,
                receive_names,
                receive_moves,
                receive_fire,
                receive_melee,
                receive_select,
                receive_suicide,
                receive_throws,
            )
                .chain()
                .after(ServerSystems::Receive)
                .run_if(authority.clone()),
        )
        .add_systems(
            FixedUpdate,
            (move_dummies, tick_downed).run_if(authority.clone()),
        )
        .add_systems(
            Update,
            (
                hitboxes_follow_pose,
                tick_grenades,
                receive_bot_shots,
                clear_corpses,
            )
                .run_if(authority),
        )
        .add_observer(on_client_authorized)
        .add_observer(on_client_removed)
        .add_plugins((
            lagcomp::plugin,
            netmob::plugin,
            rules::plugin,
            admin::plugin,
            bots::plugin,
            duel::plugin,
            grenades::plugin,
            survival::plugin,
        ));
}
