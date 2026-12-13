//! A dedicated server: `fast-fps --dedicated`. The game's server code with no
//! window, no GPU, no sound and no player of its own.
//!
//! It hosts as soon as it starts, takes console commands on stdin, and
//! reports on stdout for whoever started it (the lobby, in `lobby/`):
//!
//! ```text
//! @fastfps ready port=27100 max=16 wt=27200 cert=<sha-256 of its certificate>
//! @fastfps status players=2 mode=duel
//! ```
//!
//! The game's log (`server/log.rs`) goes to stdout too, a line each, and
//! every [`STATUS_SECS`] while anyone is playing a line on how they are
//! connected and how fast the server is keeping up:
//!
//! ```text
//! log 12:04 wave 3: 7 zombies (walker 5, crawler 2), 2 cracks, 3 players up
//! log 12:30 status shaun#0 41ms 0.0% 18KB/s 100hp, player#1 88ms 1.5% 21KB/s 40hp; tick 2.1ms avg 9.8 max
//! ```
//!
//! With nobody in the game for [`Dedicated::idle_secs`] it exits, so an
//! abandoned game cleans itself up.
//!
//! Options (before any `+command`):
//!
//! | | |
//! |---|---|
//! | `--port <n>` | UDP port to listen on (default `DEFAULT_PORT`) |
//! | `--public <host:port>` | the address clients reach it at, for connect tokens |
//! | `--idle <secs>` | exit after this long empty (default `IDLE_SECS`) |
//! | `--webtransport <port>` | also take browser players over WebTransport on this UDP port |
//! | `--owned` | exit when stdin closes: started by the lobby, which is gone |
//! | `--protocol` | print `@fastfps protocol netcode=<id> replicon=<hash>` and exit |
//!
//! With `FASTFPS_KEY` set (64 hex characters) only clients holding a connect
//! token signed with that key can join; without it anyone can, as on a LAN.

// In a browser only the `Dedicated` type is used (other modules check for
// it); the server itself never runs there.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::{
    io::{BufRead, Write},
    net::{SocketAddr, ToSocketAddrs},
    sync::{Mutex, mpsc},
};

use bevy::{platform::time::Instant, prelude::*};
use bevy_replicon::prelude::*;

use crate::{
    config::{DEFAULT_PORT, IDLE_SECS, MAX_CLIENTS, PROTOCOL_ID},
    console::{Console, Print},
    net::{GameMode, Health, HostOptions, Player, PlayerName, protocol_text, start_server},
    server::{
        PlayerClient,
        log::{GameLog, who},
        players::Joined,
    },
};

/// How often the log says how everyone is connected.
pub const STATUS_SECS: f32 = 30.0;

/// Present only in a dedicated server, inserted before any plugin is added
/// so plugins can check for it while they build.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Dedicated {
    pub port: u16,
    /// Where clients reach this server, if it differs from the bound socket
    /// (behind NAT or Docker). Connect tokens must name this address.
    pub public: Option<SocketAddr>,
    /// The connect token key. `None` accepts anyone.
    pub key: Option<[u8; 32]>,
    pub idle_secs: f32,
    /// A UDP port for browser players over WebTransport (`--webtransport`).
    pub webtransport: Option<u16>,
    /// Exit when stdin closes (`--owned`).
    pub owned: bool,
    /// Only say which protocol this build speaks, then exit (`--protocol`).
    pub protocol_only: bool,
}

impl Dedicated {
    /// `Ok(None)` unless `--dedicated` is among the arguments.
    pub fn from_args(args: &[String], key: Option<&str>) -> Result<Option<Self>, String> {
        if !args.iter().any(|a| a == "--dedicated") {
            return Ok(None);
        }
        let value = |flag: &str| -> Result<Option<&str>, String> {
            match args.iter().position(|a| a == flag) {
                None => Ok(None),
                Some(i) => args
                    .get(i + 1)
                    .map(|v| Some(v.as_str()))
                    .ok_or_else(|| format!("{flag} needs a value")),
            }
        };
        let port = match value("--port")? {
            Some(p) => p.parse().map_err(|_| format!("bad --port '{p}'"))?,
            None => DEFAULT_PORT,
        };
        let public = match value("--public")? {
            Some(p) => Some(
                p.to_socket_addrs()
                    .map_err(|e| format!("bad --public '{p}': {e}"))?
                    .find(SocketAddr::is_ipv4)
                    .ok_or_else(|| format!("--public '{p}' has no IPv4 address"))?,
            ),
            None => None,
        };
        let idle_secs = match value("--idle")? {
            Some(s) => s.parse().map_err(|_| format!("bad --idle '{s}'"))?,
            None => IDLE_SECS,
        };
        let key = key.filter(|k| !k.is_empty()).map(parse_key).transpose()?;
        let webtransport = match value("--webtransport")? {
            Some(p) => Some(p.parse().map_err(|_| format!("bad --webtransport '{p}'"))?),
            None => None,
        };
        let flag = |name: &str| args.iter().any(|a| a == name);
        Ok(Some(Self {
            port,
            public,
            key,
            idle_secs,
            webtransport,
            owned: flag("--owned"),
            protocol_only: flag("--protocol"),
        }))
    }
}

/// 64 hex characters to the 32-byte key.
pub fn parse_key(hex: &str) -> Result<[u8; 32], String> {
    let hex = hex.trim();
    if hex.len() != 64 || !hex.is_ascii() {
        return Err("FASTFPS_KEY must be 64 hex characters".into());
    }
    let mut key = [0; 32];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)
            .map_err(|_| "FASTFPS_KEY must be 64 hex characters".to_string())?;
    }
    Ok(key)
}

pub(super) fn plugin(app: &mut App) {
    if app.world().resource::<Dedicated>().protocol_only {
        app.add_systems(Startup, say_protocol);
        return;
    }
    let (send, lines) = mpsc::channel();
    // Lines typed into the server's terminal, or written by the lobby.
    // `None` means stdin closed.
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if send.send(Some(line)).is_err() {
                return;
            }
        }
        let _ = send.send(None);
    });
    app.insert_resource(Stdin(Mutex::new(lines)))
        .add_systems(Startup, host)
        .add_systems(PreUpdate, read_stdin)
        .add_systems(Update, (report, idle_exit))
        .init_resource::<FrameStart>()
        .add_systems(First, |mut start: ResMut<FrameStart>| {
            start.0 = Instant::now()
        })
        .add_systems(Last, (status, write_log).chain());
}

/// When this frame's work began, to time it for the status line.
#[derive(Resource)]
struct FrameStart(Instant);

impl Default for FrameStart {
    fn default() -> Self {
        Self(Instant::now())
    }
}

/// The game's clock for the log: minutes and seconds since the server
/// started.
fn clock(secs: f32) -> String {
    let s = secs as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// The game's log, a line each on stdout.
fn write_log(time: Res<Time<Real>>, mut lines: MessageReader<GameLog>) {
    if lines.is_empty() {
        return;
    }
    let at = clock(time.elapsed_secs());
    let mut out = std::io::stdout().lock();
    for line in lines.read() {
        let _ = writeln!(out, "log {at} {}", line.0);
    }
    let _ = out.flush();
}

/// Every [`STATUS_SECS`] while anyone is playing: each player's ping,
/// packet loss, what the server sends them a second and their health, and how long the server took over each frame
/// (its work, not the wait for the next tick).
fn status(
    time: Res<Time<Real>>,
    start: Res<FrameStart>,
    players: Query<(
        &Player,
        &PlayerClient,
        Option<&PlayerName>,
        Option<&Joined>,
        Option<&Health>,
    )>,
    stats: Query<&ConnectedClientStats>,
    mut frames: Local<(f32, f32, u32, f32)>,
    mut log: MessageWriter<GameLog>,
) {
    // Time since the last line, the longest frame's work, frames, their
    // total.
    let work = start.0.elapsed().as_secs_f32();
    let (since, worst, count, total) = &mut *frames;
    *since += time.delta_secs();
    *worst = worst.max(work);
    *count += 1;
    *total += work;
    if *since < STATUS_SECS {
        return;
    }
    let mut here: Vec<_> = players.iter().filter(|p| !p.0.is_bot()).collect();
    if !here.is_empty() {
        here.sort_by_key(|p| p.3.map_or(u64::MAX, |j| j.0));
        let each: Vec<String> = here
            .iter()
            .map(|(_, client, name, joined, health)| {
                let s = client.0.entity().and_then(|e| stats.get(e).ok());
                format!(
                    "{} {:.0}ms {:.1}% {:.0}KB/s {:.0}hp",
                    who(*name, *joined),
                    s.map_or(0.0, |s| s.0.rtt * 1000.0),
                    s.map_or(0.0, |s| s.0.packet_loss * 100.0),
                    s.map_or(0.0, |s| s.0.sent_bps / 1024.0),
                    health.map_or(0.0, |h| h.0),
                )
            })
            .collect();
        log.write(GameLog(format!(
            "status {}; tick {:.1}ms avg {:.1} max",
            each.join(", "),
            *total / *count as f32 * 1000.0,
            *worst * 1000.0,
        )));
    }
    *frames = (0.0, 0.0, 0, 0.0);
}

#[derive(Resource)]
struct Stdin(Mutex<mpsc::Receiver<Option<String>>>);

/// For the lobby, which hands out tokens for this build and checks that
/// players' games speak the same protocol.
fn say_protocol(hash: Res<ProtocolHash>, mut exit: MessageWriter<AppExit>) {
    announce(&format!(
        "protocol netcode={PROTOCOL_ID} replicon={}",
        protocol_text(&hash)
    ));
    exit.write(AppExit::Success);
}

/// One line on stdout for the lobby, flushed at once.
fn announce(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "@fastfps {line}");
    let _ = out.flush();
}

fn host(
    dedicated: Res<Dedicated>,
    mut commands: Commands,
    channels: Res<RepliconChannels>,
    mut print: MessageWriter<Print>,
    mut exit: MessageWriter<AppExit>,
) {
    let options = HostOptions {
        port: dedicated.port,
        key: dedicated.key,
        public: dedicated.public,
        // Only an open server is for the LAN to find.
        beacon: dedicated.key.is_none(),
        webtransport: dedicated.webtransport,
    };
    match start_server(&mut commands, &channels, &options) {
        Ok(cert) => {
            let secure = if dedicated.key.is_some() {
                "secure"
            } else {
                "open"
            };
            let mut ready = format!("ready port={} max={MAX_CLIENTS}", dedicated.port);
            let mut line = format!("dedicated server on UDP {} ({secure})", dedicated.port);
            if let (Some(port), Some(hash)) = (dedicated.webtransport, cert) {
                let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
                ready.push_str(&format!(" wt={port} cert={hex}"));
                line.push_str(&format!(", browsers on UDP {port} (WebTransport)"));
            }
            print.write(Print(line));
            announce(&ready);
        }
        Err(e) => {
            print.write(Print::error(format!("could not host: {e}")));
            announce(&format!("failed {e}"));
            exit.write(AppExit::error());
        }
    }
}

fn read_stdin(
    stdin: Res<Stdin>,
    dedicated: Res<Dedicated>,
    mut console: ResMut<Console>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(lines) = stdin.0.lock() else { return };
    while let Ok(line) = lines.try_recv() {
        match line {
            Some(line) if !line.trim().is_empty() => console.exec(line),
            Some(_) => {}
            // The lobby that started this game has gone.
            None if dedicated.owned => {
                announce("exit orphaned");
                exit.write(AppExit::Success);
            }
            None => {}
        }
    }
}

/// Real players connected right now (bots don't count).
fn players_here(players: &Query<&Player, With<PlayerClient>>) -> usize {
    players.iter().filter(|p| !p.is_bot()).count()
}

/// Tell the lobby how many are playing, what, and (in survival) the wave
/// they're on, whenever that changes.
fn report(
    players: Query<&Player, With<PlayerClient>>,
    mode: Query<&GameMode>,
    runs: Query<&crate::survival::protocol::Survival>,
    mut last: Local<Option<(usize, String, u16)>>,
) {
    let mode = mode.single().map_or("ffa", |m| m.0.as_str());
    let wave = runs.single().map_or(0, |r| r.wave);
    let now = (players_here(&players), mode.to_string(), wave);
    if last.as_ref() != Some(&now) {
        let line = format!("status players={} mode={} wave={}", now.0, now.1, now.2);
        *last = Some(now);
        announce(&line);
    }
}

/// Exit once the game has been empty for a while, including when nobody
/// ever joined.
fn idle_exit(
    time: Res<Time>,
    dedicated: Res<Dedicated>,
    players: Query<&Player, With<PlayerClient>>,
    mut empty_for: Local<f32>,
    mut exit: MessageWriter<AppExit>,
    mut print: MessageWriter<Print>,
) {
    if players_here(&players) > 0 {
        *empty_for = 0.0;
        return;
    }
    let before = *empty_for;
    *empty_for += time.delta_secs();
    if before < dedicated.idle_secs && *empty_for >= dedicated.idle_secs {
        print.write(Print::new("nobody here; shutting down"));
        announce("exit idle");
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn not_dedicated_without_the_flag() {
        assert_eq!(Dedicated::from_args(&args("+host"), None), Ok(None));
    }

    #[test]
    fn reads_options() {
        let key = "ab".repeat(32);
        let d = Dedicated::from_args(
            &args("--dedicated --port 27100 --public 127.0.0.1:27100 --idle 5 --webtransport 27200 +mode duel"),
            Some(&key),
        )
        .unwrap()
        .unwrap();
        assert_eq!(d.port, 27100);
        assert_eq!(d.public, Some("127.0.0.1:27100".parse().unwrap()));
        assert_eq!(d.idle_secs, 5.0);
        assert_eq!(d.webtransport, Some(27200));
        assert_eq!(d.key, Some([0xab; 32]));
        assert!(!d.owned && !d.protocol_only);
        let d = Dedicated::from_args(&args("--dedicated --owned --protocol"), None)
            .unwrap()
            .unwrap();
        assert!(d.owned && d.protocol_only);
    }

    #[test]
    fn defaults() {
        let d = Dedicated::from_args(&args("--dedicated"), Some(""))
            .unwrap()
            .unwrap();
        assert_eq!(d.port, DEFAULT_PORT);
        assert_eq!(d.public, None);
        assert_eq!(d.key, None);
        assert_eq!(d.idle_secs, IDLE_SECS);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Dedicated::from_args(&args("--dedicated --port"), None).is_err());
        assert!(Dedicated::from_args(&args("--dedicated --port x"), None).is_err());
        assert!(Dedicated::from_args(&args("--dedicated"), Some("abc")).is_err());
        assert!(parse_key(&"zz".repeat(32)).is_err());
    }
}
