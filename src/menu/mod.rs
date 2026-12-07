//! The game menu: join a game in the online lobby, start one, play offline,
//! play on the LAN, and set your name, without typing a command. It's up when
//! the game starts (unless it was started with commands to run), after
//! leaving an online game, and whenever M is pressed.
//!
//! Every button runs the console command a player would type (`join 3`,
//! `create survival`, `mode survival`, `host`, `find`, `connect <ip>`,
//! `name <name>`), so the menu and the console can't drift apart; `ui.rs`
//! draws it. While it's up the mouse is free and the game takes no input
//! (`player/input.rs`).
//!
//! For scripts: `menu <0|1>` shows or hides it, and `menu_press <button>`
//! presses one: `join <row>`, `create <mode>`, `refresh`, `offline`, `lan`,
//! `online`, `host`, `find`, `connect <row>`.

mod ui;

use std::net::SocketAddr;

use bevy::{
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
};
use bevy_replicon::prelude::*;
use bevy_replicon_renet2::netcode::{NetcodeClientTransport, NetcodeServerTransport};

use crate::{
    console::{Console, ConsoleAppExt, ConsoleCommand, Print},
    debug::probe::Probe,
    net::{AskGames, Discovery, Listed, LocalName},
    platform,
};

/// Seconds between asking the lobby for its games while the menu is up.
const REFRESH_SECS: f32 = 8.0;
/// Seconds after a button press that what the console says shows under the
/// list.
const FOLLOW_SECS: f32 = 6.0;
/// The longest name the game keeps (`name` in `net/session.rs`).
const NAME_MAX: usize = 20;

pub fn plugin(app: &mut App) {
    app.init_resource::<Menu>()
        .add_systems(Startup, open_at_launch)
        // Back after leaving a game, unless it was left to go somewhere.
        .add_systems(OnExit(ClientState::Connected), |mut menu: ResMut<Menu>| {
            if menu.pending.is_none() {
                menu.show(true);
            }
        })
        .add_systems(OnEnter(ClientState::Connected), |mut menu: ResMut<Menu>| {
            menu.show(false);
        })
        .add_systems(
            Update,
            (keys, commands, act, refresh, follow, probe)
                .chain()
                .before(ui::Draw),
        )
        .add_observer(clicked);
    ui::plugin(app);
    app.console_command("menu", "[0|1]", "show or hide the game menu (M)")
        .console_command(
            "menu_press",
            "<join n|create mode|refresh|offline|lan|online|host|find|connect n>",
            "press a button in the game menu, for scripts",
        );
}

/// Which list the left panel shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    #[default]
    Online,
    Lan,
}

/// What a button does.
#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Join(u32),
    Create(&'static str),
    Refresh,
    Offline,
    Lan,
    Online,
    Host,
    Find,
    Connect(SocketAddr),
    EditName,
}

/// A line under the list: what the last button led to.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Status {
    pub text: String,
    pub error: bool,
}

#[derive(Resource, Default)]
pub struct Menu {
    pub open: bool,
    pub view: View,
    /// The name being typed, while the name field has the keyboard.
    pub typing: Option<String>,
    pub status: Status,
    /// Buttons pressed since the last frame.
    pressed: Vec<Action>,
    /// A command to run once the current game has been left, and whether
    /// the menu closes then.
    pending: Option<(String, bool)>,
    /// Seconds until the next refresh.
    refresh: f32,
    /// Seconds left showing what the console says, since a button was
    /// pressed.
    listening: f32,
}

impl Menu {
    fn show(&mut self, open: bool) {
        if self.open != open {
            self.open = open;
            self.typing = None;
            self.status = Status::default();
            self.listening = 0.0;
            // Fresh games as soon as it opens.
            self.refresh = 0.0;
        }
    }
}

/// A button, and what it does.
#[derive(Component, Clone)]
pub struct Press(pub Action);

/// Up when the game starts, unless it was started to do something
/// (`+connect`, `?c=mode survival`) or by the test harness.
fn open_at_launch(mut menu: ResMut<Menu>) {
    let scripted = std::env::var_os("HARNESS").is_some() || !platform::launch_lines().is_empty();
    menu.show(!scripted);
}

fn clicked(click: On<PointerClick>, buttons: Query<&Press>, mut menu: ResMut<Menu>) {
    if click.button != PointerButton::Primary {
        return;
    }
    if let Ok(press) = buttons.get(click.entity) {
        menu.pressed.push(press.0.clone());
    }
}

/// M opens and closes it, Esc closes it; typing a name takes every key.
fn keys(
    mut keyboard: MessageReader<KeyboardInput>,
    name: Res<LocalName>,
    mut menu: ResMut<Menu>,
    mut cmds: ResMut<Console>,
) {
    for event in keyboard.read() {
        if event.state != ButtonState::Pressed || cmds.open {
            continue;
        }
        if let Some(typed) = menu.typing.as_mut() {
            match &event.logical_key {
                Key::Enter => {
                    let typed = typed.trim().to_string();
                    menu.typing = None;
                    if !typed.is_empty() && typed != name.0 {
                        cmds.exec(format!("name {typed}"));
                    }
                }
                Key::Escape => menu.typing = None,
                Key::Backspace => {
                    typed.pop();
                }
                _ => {
                    let Some(text) = &event.text else { continue };
                    for ch in text.chars() {
                        if !ch.is_control()
                            && ch != '`'
                            && ch != '~'
                            && typed.chars().count() < NAME_MAX
                        {
                            typed.push(ch);
                        }
                    }
                }
            }
            continue;
        }
        if event.repeat {
            continue;
        }
        match event.key_code {
            KeyCode::KeyM => {
                let open = !menu.open;
                menu.show(open);
            }
            KeyCode::Escape if menu.open => menu.show(false),
            _ => {}
        }
    }
}

/// `menu` and `menu_press`.
fn commands(
    mut cmds: MessageReader<ConsoleCommand>,
    listed: Res<Listed>,
    discovery: Res<Discovery>,
    mut menu: ResMut<Menu>,
    mut print: MessageWriter<Print>,
) {
    for cmd in cmds.read() {
        match cmd.name.as_str() {
            "menu" => {
                let open = match cmd.arg(0) {
                    Some("0") => false,
                    Some("1") => true,
                    _ => !menu.open,
                };
                menu.show(open);
            }
            "menu_press" => match press_named(&cmd.args, &listed, &discovery) {
                Ok(action) => menu.pressed.push(action),
                Err(why) => {
                    print.write(Print::error(why));
                }
            },
            _ => {}
        }
    }
}

/// The button `menu_press` names. Rows count from 1, as shown.
fn press_named(args: &[String], listed: &Listed, discovery: &Discovery) -> Result<Action, String> {
    let row = |i: Option<&String>| {
        i.and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| n.checked_sub(1))
            .ok_or("which row? from 1")
    };
    Ok(match args.first().map(String::as_str) {
        Some("join") => {
            let i = row(args.get(1))?;
            let game = listed.games.get(i).ok_or("no such game in the menu")?;
            Action::Join(game.id)
        }
        Some("connect") => {
            let i = row(args.get(1))?;
            let found = discovery
                .found()
                .get(i)
                .ok_or("no such LAN game in the menu")?;
            Action::Connect(found.0)
        }
        Some("create") => match args.get(1).map(String::as_str) {
            Some("survival") => Action::Create("survival"),
            Some("ffa") => Action::Create("ffa"),
            Some("duel") => Action::Create("duel"),
            _ => return Err("create survival, ffa or duel".into()),
        },
        Some("refresh") => Action::Refresh,
        Some("offline") => Action::Offline,
        Some("lan") => Action::Lan,
        Some("online") => Action::Online,
        Some("host") => Action::Host,
        Some("find") => Action::Find,
        _ => return Err("no such button".into()),
    })
}

/// Do what was pressed: run its command, leaving the current game first
/// where it has to.
fn act(
    mut menu: ResMut<Menu>,
    mut console: ResMut<Console>,
    name: Res<LocalName>,
    listed: Res<Listed>,
    client: Option<Res<NetcodeClientTransport>>,
    server: Option<Res<NetcodeServerTransport>>,
) {
    let busy = client.is_some() || server.is_some();
    if !busy && let Some((line, close)) = menu.pending.take() {
        console.exec(line);
        if close {
            menu.show(false);
        }
    }
    let pressed = std::mem::take(&mut menu.pressed);
    for action in pressed {
        // Clicking anywhere else keeps a name being typed.
        if action != Action::EditName
            && let Some(typed) = menu.typing.take()
        {
            let typed = typed.trim().to_string();
            if !typed.is_empty() && typed != name.0 {
                console.exec(format!("name {typed}"));
            }
        }
        let (line, leave, close) = match &action {
            Action::EditName => {
                menu.typing = Some(name.0.clone());
                continue;
            }
            Action::Refresh => {
                menu.refresh = 0.0;
                continue;
            }
            Action::Lan => {
                menu.view = View::Lan;
                (Some("find".to_string()), false, false)
            }
            Action::Online => {
                menu.view = View::Online;
                menu.refresh = 0.0;
                continue;
            }
            Action::Find => (Some("find".to_string()), false, false),
            Action::Join(id) => {
                let name = listed
                    .games
                    .iter()
                    .find(|g| g.id == *id)
                    .map(|g| g.name.clone());
                menu.status = Status {
                    text: format!("joining '{}'...", name.unwrap_or_default()),
                    error: false,
                };
                (Some(format!("join {id}")), true, false)
            }
            Action::Create(mode) => {
                menu.status = Status {
                    text: format!("starting a {} game...", mode_name(mode).to_lowercase()),
                    error: false,
                };
                (Some(format!("create {mode}")), true, false)
            }
            Action::Connect(addr) => (Some(format!("connect {addr}")), true, false),
            Action::Host => (Some("host".to_string()), true, true),
            Action::Offline => (Some("mode survival".to_string()), true, true),
        };
        menu.listening = FOLLOW_SECS;
        let Some(line) = line else { continue };
        if leave && busy {
            console.exec("disconnect");
            menu.pending = Some((line, close));
        } else {
            console.exec(line);
            if close {
                menu.show(false);
            }
        }
    }
}

/// Ask the lobby for its games now and then while the list is up.
fn refresh(time: Res<Time>, mut menu: ResMut<Menu>, mut ask: MessageWriter<AskGames>) {
    if !menu.open || menu.view != View::Online {
        return;
    }
    menu.refresh -= time.delta_secs();
    if menu.refresh <= 0.0 {
        menu.refresh = REFRESH_SECS;
        ask.write(AskGames);
    }
}

/// What the console says after a button: shown under the list, errors in
/// red.
fn follow(time: Res<Time>, mut prints: MessageReader<Print>, mut menu: ResMut<Menu>) {
    menu.listening = (menu.listening - time.delta_secs()).max(0.0);
    for Print(line) in prints.read() {
        // Not the console's echo of what ran, nor the lobby being asked.
        if menu.listening <= 0.0
            || line.starts_with("] ")
            || line.starts_with("asking ")
            || line.starts_with("searching")
        {
            continue;
        }
        menu.status = match line.strip_prefix("error: ") {
            Some(why) => Status {
                text: capitalized(why),
                error: true,
            },
            None => Status {
                text: capitalized(line),
                error: false,
            },
        };
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// How a mode is named in the menu.
pub fn mode_name(mode: &str) -> &'static str {
    match mode {
        "survival" => "SURVIVAL",
        "duel" => "DUEL",
        _ => "FREE FOR ALL",
    }
}

fn probe(menu: Res<Menu>, listed: Res<Listed>, mut probe: ResMut<Probe>) {
    probe.set("menu", u8::from(menu.open));
    probe.set("menu_games", listed.games.len());
    probe.set(
        "menu_view",
        match menu.view {
            View::Online => "online",
            View::Lan => "lan",
        },
    );
    probe.set("menu_error", u8::from(menu.status.error));
}
