//! The game's log: a line for each thing worth knowing after a session
//! (a wave begun or cleared, a player down, a card taken), written by the
//! rules as it happens. A dedicated server prints each on stdout as
//! `log <mm:ss> <line>` (`dedicated.rs`), which the lobby passes on to the
//! server's log; elsewhere nothing reads them.

use bevy::prelude::*;

use super::players::Joined;
use crate::net::PlayerName;

/// One line for the game's log.
#[derive(Message, Clone, Debug)]
pub struct GameLog(pub String);

/// A player as the log names them: their name and the order they joined
/// in (`shaun#0`), since several may still be called "player".
pub fn who(name: Option<&PlayerName>, joined: Option<&Joined>) -> String {
    let name = name.map_or("?", |n| n.0.as_str());
    match joined {
        Some(j) => format!("{name}#{}", j.0),
        None => name.to_string(),
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_message::<GameLog>();
}
