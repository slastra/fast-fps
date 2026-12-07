//! Playing online: the `lobby`, `games`, `create` and `join` commands.
//!
//! The lobby (`lobby/` in this repository) is a small web service. It lists
//! the games running on it, starts a dedicated server for each new one, and
//! hands out the connect tokens those servers require. This side asks it
//! over HTTP, then connects to the game with the token.
//!
//! Requests run in the background; their answers come back through a
//! channel and are handled in [`answers`].

use std::sync::{Mutex, mpsc};

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use bevy_replicon_renet2::netcode::{ConnectToken, NetcodeClientTransport, NetcodeServerTransport};
use serde::{Deserialize, Serialize};

use crate::{
    config::DEFAULT_LOBBY,
    console::{ConsoleAppExt, ConsoleCommand, Print, SaveSetting},
    debug::probe::Probe,
    net::{
        protocol_text,
        session::{LocalId, LocalName},
        transport::{Route, start_client_secure},
    },
    platform,
};

pub(super) fn plugin(app: &mut App) {
    let (send, receive) = mpsc::channel();
    app.insert_resource(Lobby {
        url: platform::default_lobby().unwrap_or_else(|| DEFAULT_LOBBY.into()),
        send,
        receive: Mutex::new(receive),
        listed: 0,
    })
    .init_resource::<Listed>()
    .add_message::<AskGames>()
    .add_systems(Update, (lobby_commands, answers));

    app.console_command("lobby", "[url]", "show or set the online lobby")
        .console_command("games", "", "list the games in the lobby")
        .console_command(
            "create",
            "[ffa|duel|survival] [name]",
            "start a game in the lobby and join it",
        )
        .console_command("join", "<id|name>", "join a game in the lobby");
}

#[derive(Resource)]
struct Lobby {
    url: String,
    send: mpsc::Sender<Answer>,
    receive: Mutex<mpsc::Receiver<Answer>>,
    /// How many games the last `games` listed, for test scripts.
    listed: usize,
}

/// A game as the lobby lists it.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct GameInfo {
    pub id: u32,
    pub name: String,
    pub mode: String,
    pub players: u32,
    pub max: u32,
    /// The wave a survival game is on (0 for none; an older lobby sends
    /// nothing).
    #[serde(default)]
    pub wave: u32,
}

/// The games the lobby listed last, for the menu (`menu/`). `asked` counts
/// the answers, so a change is easy to spot even when the list is the same.
#[derive(Resource, Default)]
pub struct Listed {
    pub games: Vec<GameInfo>,
    pub answers: u32,
    /// Where they were asked for.
    pub lobby: String,
    /// Why the last quiet ask failed, if it did.
    pub error: Option<String>,
    /// The game the lobby last gave this player a ticket to.
    pub joined: Option<String>,
}

/// Ask the lobby for its games without printing them: the menu's refresh.
#[derive(Message, Clone, Copy)]
pub struct AskGames;

#[derive(Deserialize)]
struct Listing {
    games: Vec<GameInfo>,
}

/// A ticket into a game. A browser's also says where the game takes
/// WebTransport and its certificate's hash.
#[derive(Deserialize)]
struct Ticket {
    name: String,
    token: String,
    #[serde(default)]
    wt_addr: Option<String>,
    #[serde(default)]
    cert_hash: Option<String>,
}

/// How this build connects: UDP natively, WebTransport in a browser.
const TRANSPORT: &str = if cfg!(target_arch = "wasm32") {
    "webtransport"
} else {
    "udp"
};

#[derive(Deserialize)]
struct Refusal {
    error: String,
}

#[derive(Serialize)]
struct CreateBody<'a> {
    name: &'a str,
    mode: &'a str,
    player: &'a str,
    protocol: &'a str,
    transport: &'a str,
}

#[derive(Serialize)]
struct JoinBody<'a> {
    player: &'a str,
    protocol: &'a str,
    transport: &'a str,
}

/// What came back from the lobby.
enum Answer {
    /// The list of games, to print (unless `quiet`), or to find `join`'s
    /// game in.
    Games {
        games: Vec<GameInfo>,
        join: Option<String>,
        quiet: bool,
    },
    Ticket(Ticket),
    Failed(String),
    /// A quiet ask failed: the menu shows it, the console doesn't.
    QuietFailed(String),
}

/// Send a request; its answer arrives as an [`Answer`].
fn ask<T: for<'a> Deserialize<'a>>(
    request: ehttp::Request,
    send: &mpsc::Sender<Answer>,
    then: impl FnOnce(T) -> Answer + Send + 'static,
) {
    ask_as(request, send, false, then);
}

/// [`ask`], and if `quiet`, a failure isn't printed.
fn ask_as<T: for<'a> Deserialize<'a>>(
    request: ehttp::Request,
    send: &mpsc::Sender<Answer>,
    quiet: bool,
    then: impl FnOnce(T) -> Answer + Send + 'static,
) {
    let send = send.clone();
    ehttp::fetch(request, move |result| {
        let answer = match result {
            Err(e) => Answer::Failed(format!("can't reach the lobby: {e}")),
            Ok(response) if response.ok => match response.json::<T>() {
                Ok(value) => then(value),
                Err(e) => Answer::Failed(format!("the lobby's answer made no sense: {e}")),
            },
            Ok(response) => Answer::Failed(match response.json::<Refusal>() {
                Ok(refusal) => refusal.error,
                Err(_) => format!(
                    "the lobby said {} {}",
                    response.status, response.status_text
                ),
            }),
        };
        let answer = match answer {
            Answer::Failed(why) if quiet => Answer::QuietFailed(why),
            other => other,
        };
        let _ = send.send(answer);
    });
}

fn list_games(lobby: &Lobby, join: Option<String>, quiet: bool) {
    let request = ehttp::Request::get(format!("{}/games", lobby.url));
    ask_as(request, &lobby.send, quiet, move |listing: Listing| {
        Answer::Games {
            games: listing.games,
            join,
            quiet,
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn lobby_commands(
    mut cmds: MessageReader<ConsoleCommand>,
    mut quiet_asks: MessageReader<AskGames>,
    mut lobby: ResMut<Lobby>,
    name: Res<LocalName>,
    protocol: Res<ProtocolHash>,
    server: Option<Res<NetcodeServerTransport>>,
    client: Option<Res<NetcodeClientTransport>>,
    mut print: MessageWriter<Print>,
    mut save: MessageWriter<SaveSetting>,
) {
    let busy = server.is_some() || client.is_some();
    if quiet_asks.read().count() > 0 {
        list_games(&lobby, None, true);
    }
    for cmd in cmds.read() {
        match cmd.name.as_str() {
            "lobby" => match cmd.arg(0) {
                None => {
                    print.write(Print(format!("lobby: {}", lobby.url)));
                }
                Some(url) => {
                    lobby.url = url.trim_end_matches('/').to_string();
                    save.write(SaveSetting {
                        key: "lobby",
                        value: lobby.url.clone(),
                    });
                }
            },
            "games" => {
                print.write(Print(format!("asking {}...", lobby.url)));
                list_games(&lobby, None, false);
            }
            "create" | "join" if busy => {
                print.write(Print::error("'disconnect' first"));
            }
            "create" => {
                let (mode, words) = match cmd.arg(0) {
                    Some(m @ ("ffa" | "duel" | "survival")) => (m, &cmd.args[1..]),
                    _ => ("ffa", &cmd.args[..]),
                };
                let protocol = protocol_text(&protocol);
                let body = CreateBody {
                    name: &words.join(" "),
                    mode,
                    player: &name.0,
                    protocol: &protocol,
                    transport: TRANSPORT,
                };
                let Ok(request) = ehttp::Request::post_json(format!("{}/games", lobby.url), &body)
                else {
                    continue;
                };
                print.write(Print(format!("starting a {mode} game...")));
                ask(request, &lobby.send, Answer::Ticket);
            }
            "join" => {
                if cmd.args.is_empty() {
                    print.write(Print::error("usage: join <id|name>"));
                    continue;
                }
                list_games(&lobby, Some(cmd.args.join(" ")), false);
            }
            _ => {}
        }
    }
}

/// The game `wanted` names: its id, its exact name, or the only name that
/// starts with it (ignoring case).
fn find_game<'a>(games: &'a [GameInfo], wanted: &str) -> Result<&'a GameInfo, String> {
    if let Ok(id) = wanted.parse::<u32>()
        && let Some(game) = games.iter().find(|g| g.id == id)
    {
        return Ok(game);
    }
    let wanted = wanted.to_lowercase();
    if let Some(game) = games.iter().find(|g| g.name.to_lowercase() == wanted) {
        return Ok(game);
    }
    let starts: Vec<&GameInfo> = games
        .iter()
        .filter(|g| g.name.to_lowercase().starts_with(&wanted))
        .collect();
    match starts.as_slice() {
        [one] => Ok(one),
        [] => Err(format!("no game called '{wanted}'; try 'games'")),
        _ => Err(format!(
            "more than one game starts with '{wanted}'; use its id"
        )),
    }
}

/// How to reach the game a ticket is for: WebTransport if the ticket says
/// where and gives the certificate's hash, else UDP.
fn route(ticket: &Ticket) -> Result<Route, String> {
    match (&ticket.wt_addr, &ticket.cert_hash) {
        (Some(addr), Some(hash)) => {
            let addr = addr
                .parse()
                .map_err(|_| format!("the lobby sent a bad address '{addr}'"))?;
            let cert_hash = hex_bytes(hash)
                .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
                .ok_or("the lobby sent a bad certificate hash")?;
            Ok(Route::WebTransport { addr, cert_hash })
        }
        _ => Ok(Route::Udp),
    }
}

fn hex_bytes(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn answers(
    mut lobby: ResMut<Lobby>,
    mut commands: Commands,
    channels: Res<RepliconChannels>,
    name: Res<LocalName>,
    protocol: Res<ProtocolHash>,
    mut local_id: ResMut<LocalId>,
    mut listed: ResMut<Listed>,
    mut print: MessageWriter<Print>,
    probe: Option<ResMut<Probe>>,
) {
    let received: Vec<Answer> = match lobby.receive.lock() {
        Ok(receive) => receive.try_iter().collect(),
        Err(_) => return,
    };
    for answer in received {
        match answer {
            Answer::Failed(why) => {
                print.write(Print::error(why));
            }
            Answer::QuietFailed(why) => {
                listed.error = Some(why);
                listed.lobby = lobby.url.clone();
                listed.answers += 1;
            }
            Answer::Games {
                games,
                join: None,
                quiet,
            } => {
                lobby.listed = games.len();
                listed.answers += 1;
                listed.lobby = lobby.url.clone();
                listed.games = games.clone();
                listed.error = None;
                if quiet {
                    continue;
                }
                if games.is_empty() {
                    print.write(Print::new("no games yet; start one with 'create'"));
                }
                for g in &games {
                    print.write(Print(format!(
                        "  {:>3}  {:<24} {:<5} {}/{}",
                        g.id, g.name, g.mode, g.players, g.max
                    )));
                }
            }
            Answer::Games {
                games,
                join: Some(wanted),
                ..
            } => {
                lobby.listed = games.len();
                listed.answers += 1;
                listed.lobby = lobby.url.clone();
                listed.games = games.clone();
                let game = match find_game(&games, &wanted) {
                    Ok(game) => game,
                    Err(why) => {
                        print.write(Print::error(why));
                        continue;
                    }
                };
                let protocol = protocol_text(&protocol);
                let body = JoinBody {
                    player: &name.0,
                    protocol: &protocol,
                    transport: TRANSPORT,
                };
                let url = format!("{}/games/{}/join", lobby.url, game.id);
                if let Ok(request) = ehttp::Request::post_json(url, &body) {
                    print.write(Print(format!("joining '{}'...", game.name)));
                    ask(request, &lobby.send, Answer::Ticket);
                }
            }
            Answer::Ticket(ticket) => {
                listed.joined = Some(ticket.name.clone());
                let token = hex_bytes(&ticket.token)
                    .and_then(|bytes| ConnectToken::read(&mut bytes.as_slice()).ok());
                let Some(token) = token else {
                    print.write(Print::error("the lobby sent a broken ticket"));
                    continue;
                };
                let route = match route(&ticket) {
                    Ok(route) => route,
                    Err(why) => {
                        print.write(Print::error(why));
                        continue;
                    }
                };
                match start_client_secure(&mut commands, &channels, token, route) {
                    Ok(id) => {
                        local_id.0 = id;
                        print.write(Print(format!("connecting to '{}'...", ticket.name)));
                    }
                    Err(e) => {
                        print.write(Print::error(format!("could not connect: {e}")));
                    }
                }
            }
        }
    }
    if let Some(mut probe) = probe {
        probe.set("lobby_games", lobby.listed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn games() -> Vec<GameInfo> {
        ["Duel at Dawn", "duel practice", "Shaun's game"]
            .iter()
            .enumerate()
            .map(|(i, name)| GameInfo {
                id: i as u32 + 1,
                name: name.to_string(),
                mode: "ffa".into(),
                players: 0,
                max: 16,
                wave: 0,
            })
            .collect()
    }

    #[test]
    fn finding_a_game() {
        let games = games();
        assert_eq!(find_game(&games, "3").unwrap().name, "Shaun's game");
        assert_eq!(find_game(&games, "duel at dawn").unwrap().id, 1);
        assert_eq!(find_game(&games, "shaun").unwrap().id, 3);
        assert!(find_game(&games, "duel").is_err());
        assert!(find_game(&games, "nope").is_err());
    }

    #[test]
    fn routes() {
        let ticket = |wt: Option<&str>, cert: Option<String>| Ticket {
            name: "g".into(),
            token: String::new(),
            wt_addr: wt.map(String::from),
            cert_hash: cert,
        };
        assert!(matches!(route(&ticket(None, None)), Ok(Route::Udp)));
        let good = ticket(Some("1.2.3.4:27200"), Some("ab".repeat(32)));
        match route(&good) {
            Ok(Route::WebTransport { addr, cert_hash }) => {
                assert_eq!(addr, "1.2.3.4:27200".parse().unwrap());
                assert_eq!(cert_hash, [0xab; 32]);
            }
            _ => panic!("expected WebTransport"),
        }
        assert!(route(&ticket(Some("nope"), Some("ab".repeat(32)))).is_err());
        assert!(route(&ticket(Some("1.2.3.4:1"), Some("ab".into()))).is_err());
    }

    #[test]
    fn hex() {
        assert_eq!(hex_bytes("00ff10"), Some(vec![0, 255, 16]));
        assert_eq!(hex_bytes("0"), None);
        assert_eq!(hex_bytes("zz"), None);
    }
}
