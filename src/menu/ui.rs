//! How the menu looks: the HUD's own style (`hud/mod.rs`) over the dimmed
//! game. The games running in the lobby down the left, each with its Join;
//! the three kinds of game to start down the right; playing offline or on
//! the LAN under them; your name top right. Laid out for the HUD's 720 px
//! design height, like the rest of it.

use bevy::{camera::visibility::VisibilitySystems, picking::hover::Hovered, prelude::*};
use bevy_replicon::prelude::ClientState;

use super::{Action, Menu, Press, View, mode_name};
use crate::{
    hud::{ACCENT, DANGER, GOLD, HudFont, SOLID, TEXT, label, text},
    net::{Discovery, GameInfo, Listed, LocalName},
};

/// The blue of rare cards: free for all's color.
const BLUE: Color = Color::srgb(0.42, 0.72, 1.0);
/// A faint line or a ghost button's edge.
const LINE: Color = Color::srgba(1.0, 1.0, 1.0, 0.22);
const DIM_TEXT: Color = Color::srgba(0.96, 0.95, 0.93, 0.62);
const DARK: Color = Color::srgb(0.04, 0.04, 0.05);

/// The menu draws after it has decided what to show.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Draw;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Covered>()
        .add_systems(Startup, spawn)
        .add_systems(
            Update,
            (show, rows, name_field, words, hover).chain().in_set(Draw),
        )
        .add_systems(
            PostUpdate,
            cover.before(VisibilitySystems::VisibilityPropagate),
        );
}

/// While the menu is up: every other overlay (the HUD, the survival
/// panels, the cards), and how each was shown before, to put back. The
/// console stays.
#[derive(Resource, Default)]
struct Covered(Option<Vec<(Entity, Visibility)>>);

/// Hide the HUD under the menu, and put it back after.
#[allow(clippy::type_complexity)]
fn cover(
    menu: Res<Menu>,
    mut covered: ResMut<Covered>,
    mut roots: Query<
        (Entity, &mut Visibility, Option<&GlobalZIndex>),
        (With<Node>, Without<ChildOf>, Without<Root>),
    >,
) {
    // The console is drawn over everything, menu included.
    let above = |z: Option<&GlobalZIndex>| z.is_some_and(|z| z.0 >= 100);
    match (menu.open, covered.0.is_some()) {
        (true, false) => {
            covered.0 = Some(
                roots
                    .iter()
                    .filter(|r| !above(r.2))
                    .map(|(e, v, _)| (e, *v))
                    .collect(),
            );
        }
        (false, true) => {
            for (entity, was) in covered.0.take().unwrap_or_default() {
                if let Ok((_, mut v, _)) = roots.get_mut(entity) {
                    *v = was;
                }
            }
        }
        _ => {}
    }
    if menu.open {
        for (_, mut v, z) in &mut roots {
            if !above(z) {
                v.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

#[derive(Component)]
struct Root;
#[derive(Component)]
struct Rows;
#[derive(Component)]
struct NameText;
#[derive(Component)]
struct NameEdge;

/// Text the menu fills in.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Txt {
    Kicker,
    PanelKick,
    PanelTitle,
    Status,
    Counts,
}

/// Shown only in one of the views.
#[derive(Component)]
struct OnlyIn(View);

/// A button's colors at rest and under the mouse.
#[derive(Component, Clone, Copy)]
struct Shade {
    rest: Color,
    hover: Color,
}

fn spawn(mut commands: Commands, font: Res<HudFont>) {
    let font = &*font;
    commands
        .spawn((
            Root,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.015, 0.04, 0.6)),
            GlobalZIndex(90),
            Visibility::Hidden,
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: percent(100),
                max_width: px(1180),
                height: percent(100),
                padding: UiRect::axes(px(56), px(40)),
                flex_direction: FlexDirection::Column,
                row_gap: px(22),
                ..default()
            })
            .with_children(|page| {
                header(page, font);
                page.spawn(Node {
                    flex_grow: 1.0,
                    min_height: px(0),
                    column_gap: px(18),
                    ..default()
                })
                .with_children(|middle| {
                    games_panel(middle, font);
                    side(middle, font);
                });
                footer(page, font);
            });
        });
}

fn header(page: &mut ChildSpawnerCommands, font: &HudFont) {
    page.spawn(Node {
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::FlexEnd,
        ..default()
    })
    .with_children(|row| {
        row.spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(2),
            ..default()
        })
        .with_children(|c| {
            c.spawn((Txt::Kicker, label(font, "ONLINE", DANGER)));
            c.spawn(text(font, "FAST-FPS", 44.0, 800, TEXT));
        });
        row.spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: px(5),
            ..default()
        })
        .with_children(|c| {
            c.spawn(label(font, "YOUR NAME", DIM_TEXT));
            c.spawn((
                Press(Action::EditName),
                NameEdge,
                Shade {
                    rest: SOLID,
                    hover: Color::srgba(0.1, 0.1, 0.14, 0.9),
                },
                Hovered::default(),
                Node {
                    width: px(200),
                    height: px(34),
                    padding: UiRect::horizontal(px(12)),
                    align_items: AlignItems::Center,
                    border: UiRect::bottom(px(2)),
                    ..default()
                },
                BackgroundColor(SOLID),
                BorderColor::all(ACCENT),
            ))
            .with_child((NameText, text(font, "", 15.0, 700, TEXT), Pickable::IGNORE));
        });
    });
}

fn games_panel(middle: &mut ChildSpawnerCommands, font: &HudFont) {
    middle
        .spawn((
            Node {
                flex_grow: 1.0,
                flex_direction: FlexDirection::Column,
                border: UiRect::bottom(px(2)),
                ..default()
            },
            BackgroundColor(SOLID),
            BorderColor::all(ACCENT),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::new(px(18), px(18), px(14), px(10)),
                    ..default()
                })
                .with_children(|top| {
                    top.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(2),
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn((Txt::PanelKick, label(font, "GAMES RUNNING", DIM_TEXT)));
                        c.spawn((Txt::PanelTitle, text(font, "JOIN A GAME", 21.0, 800, TEXT)));
                    });
                    top.spawn(Node {
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|buttons| {
                        let only = |view| OnlyIn(view);
                        buttons
                            .spawn(only(View::Online))
                            .insert(ghost(Action::Refresh))
                            .with_child(button_text(font, "REFRESH", TEXT));
                        buttons
                            .spawn(only(View::Lan))
                            .insert(ghost(Action::Find))
                            .with_child(button_text(font, "FIND", TEXT));
                        buttons
                            .spawn(only(View::Lan))
                            .insert(ghost(Action::Host))
                            .with_child(button_text(font, "HOST HERE", TEXT));
                        buttons
                            .spawn(only(View::Lan))
                            .insert(ghost(Action::Online))
                            .with_child(button_text(font, "ONLINE GAMES", TEXT));
                    });
                });
            // Column heads.
            panel
                .spawn((row_node(px(26)), OnlyIn(View::Online)))
                .insert(BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.08)))
                .with_children(|r| {
                    for (head, width) in [
                        ("NAME", 40.0),
                        ("MODE", 22.0),
                        ("PLAYERS", 14.0),
                        ("WAVE", 10.0),
                    ] {
                        r.spawn((cell(width), children![label(font, head, DIM_TEXT)]));
                    }
                });
            panel.spawn((
                Rows,
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    overflow: Overflow::clip_y(),
                    ..default()
                },
            ));
            panel
                .spawn((
                    Node {
                        padding: UiRect::axes(px(18), px(10)),
                        border: UiRect::top(px(1)),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.06)),
                ))
                .with_child((Txt::Status, text(font, "", 11.0, 500, DIM_TEXT)));
        });
}

fn side(middle: &mut ChildSpawnerCommands, font: &HudFont) {
    middle
        .spawn(Node {
            width: px(330),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            row_gap: px(10),
            ..default()
        })
        .with_children(|side| {
            side.spawn(label(font, "CREATE A GAME", DIM_TEXT));
            for (mode, line, tone) in [
                ("survival", "Hold the keep, wave after wave", DANGER),
                ("ffa", "Everyone against everyone", BLUE),
                ("duel", "One on one, draw at the signal", GOLD),
            ] {
                side.spawn((
                    Press(Action::Create(mode)),
                    Shade {
                        rest: SOLID,
                        hover: Color::srgba(0.12, 0.12, 0.16, 0.92),
                    },
                    Hovered::default(),
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(3),
                        padding: UiRect::axes(px(14), px(12)),
                        border: UiRect::bottom(px(3)),
                        ..default()
                    },
                    BackgroundColor(SOLID),
                    BorderColor::all(tone),
                ))
                .with_children(|tile| {
                    tile.spawn((
                        text(font, mode_name(mode), 15.0, 800, TEXT),
                        Pickable::IGNORE,
                    ));
                    tile.spawn((
                        text(font, line, 11.0, 500, TEXT.with_alpha(0.75)),
                        Pickable::IGNORE,
                    ));
                });
            }
            side.spawn(Node {
                margin: UiRect::top(Val::Auto),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                ..default()
            })
            .with_children(|bottom| {
                bottom.spawn(label(font, "NO INTERNET NEEDED", DIM_TEXT));
                bottom
                    .spawn(Node {
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|pair| {
                        pair.spawn(panel_button(Action::Offline))
                            .with_child(button_text(font, "PLAY OFFLINE", TEXT));
                        // A browser can't find or trust a game on the LAN.
                        if !cfg!(target_arch = "wasm32") {
                            pair.spawn(panel_button(Action::Lan))
                                .with_child(button_text(font, "LAN GAME", TEXT));
                        }
                    });
            });
        });
}

fn footer(page: &mut ChildSpawnerCommands, font: &HudFont) {
    page.spawn(Node {
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    })
    .with_children(|row| {
        row.spawn(label(
            font,
            "M · MENU     ESC · CLOSE     ~ · CONSOLE",
            DIM_TEXT,
        ));
        row.spawn((Txt::Counts, label(font, "", DIM_TEXT)));
    });
}

/// A row of the list, `height` tall.
fn row_node(height: Val) -> impl Bundle {
    Node {
        align_items: AlignItems::Center,
        padding: UiRect::horizontal(px(18)),
        height,
        flex_shrink: 0.0,
        border: UiRect::top(px(1)),
        ..default()
    }
}

/// A column of the list, `width` percent of it.
fn cell(width: f32) -> Node {
    Node {
        width: percent(width),
        ..default()
    }
}

fn button_text(font: &HudFont, words: &str, color: Color) -> impl Bundle {
    (
        text(font, words, 10.5, 700, color),
        bevy::text::LetterSpacing::Px(1.3),
        Pickable::IGNORE,
    )
}

/// A button drawn as an outline.
fn ghost(action: Action) -> impl Bundle {
    (
        Press(action),
        Shade {
            rest: Color::NONE,
            hover: Color::srgba(1.0, 1.0, 1.0, 0.1),
        },
        Hovered::default(),
        Node {
            height: px(30),
            padding: UiRect::horizontal(px(14)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(px(1)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(LINE),
    )
}

/// A dark button with a faint edge: playing offline or on the LAN.
fn panel_button(action: Action) -> impl Bundle {
    (
        Press(action),
        Shade {
            rest: SOLID,
            hover: Color::srgba(0.12, 0.12, 0.16, 0.92),
        },
        Hovered::default(),
        Node {
            flex_grow: 1.0,
            flex_basis: px(0),
            height: px(38),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(px(1)),
            ..default()
        },
        BackgroundColor(SOLID),
        BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.16)),
    )
}

/// The menu up or down, and the parts of it that belong to one view.
fn show(
    menu: Res<Menu>,
    mut root: Single<&mut Visibility, With<Root>>,
    mut parts: Query<(&OnlyIn, &mut Node), Without<Root>>,
) {
    if !menu.is_changed() {
        return;
    }
    root.set_if_neq(if menu.open {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    for (only, mut node) in &mut parts {
        let display = if only.0 == menu.view {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

/// A row in the list.
struct Row {
    name: String,
    mode: Option<String>,
    players: String,
    wave: String,
    join: Option<Action>,
    /// The game this player is in.
    here: bool,
}

fn online_row(game: &GameInfo, playing: Option<&str>) -> Row {
    let full = game.players >= game.max && game.max > 0;
    let here = playing == Some(game.name.as_str());
    Row {
        name: game.name.clone(),
        mode: Some(game.mode.clone()),
        players: format!("{} / {}", game.players, game.max),
        wave: if game.mode == "survival" && game.wave > 0 {
            game.wave.to_string()
        } else {
            "–".into()
        },
        join: (!full && !here).then_some(Action::Join(game.id)),
        here,
    }
}

/// The list, rebuilt when what's in it changes.
#[allow(clippy::type_complexity)]
fn rows(
    menu: Res<Menu>,
    listed: Res<Listed>,
    discovery: Res<Discovery>,
    state: Res<State<ClientState>>,
    font: Res<HudFont>,
    list: Single<Entity, With<Rows>>,
    mut shown: Local<Option<(View, u32, usize, bool)>>,
    mut commands: Commands,
) {
    let connected = *state.get() == ClientState::Connected;
    let now = (
        menu.view,
        listed.answers,
        discovery.found().len(),
        connected,
    );
    if !menu.open || *shown == Some(now) {
        return;
    }
    *shown = Some(now);
    let rows: Vec<Row> = match menu.view {
        View::Online => {
            let playing = listed.joined.as_deref().filter(|_| connected);
            listed
                .games
                .iter()
                .map(|g| online_row(g, playing))
                .collect()
        }
        View::Lan => discovery
            .found()
            .iter()
            .map(|(addr, said)| Row {
                name: said.clone(),
                mode: None,
                players: addr.to_string(),
                wave: String::new(),
                join: Some(Action::Connect(*addr)),
                here: false,
            })
            .collect(),
    };
    let font = &*font;
    commands
        .entity(*list)
        .despawn_children()
        .with_children(|list| {
            if rows.is_empty() {
                let empty = match menu.view {
                    View::Online if listed.error.is_some() => "Can't reach the lobby right now.",
                    View::Online => "No games yet. Start one on the right.",
                    View::Lan if discovery.searching() => "Looking on this network...",
                    View::Lan => "No games on this network. Host one here.",
                };
                list.spawn(Node {
                    padding: UiRect::axes(px(18), px(16)),
                    ..default()
                })
                .with_child(text(font, empty, 13.0, 500, DIM_TEXT));
            }
            for (i, row) in rows.into_iter().enumerate() {
                let first = i == 0;
                let tint = if first {
                    Color::srgba(1.0, 0.62, 0.28, 0.14)
                } else {
                    Color::NONE
                };
                list.spawn((
                    row_node(px(44)),
                    BackgroundColor(tint),
                    BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.06)),
                ))
                .with_children(|r| {
                    let (name_width, mode_width) = if row.mode.is_some() {
                        (40.0, 22.0)
                    } else {
                        (62.0, 0.0)
                    };
                    r.spawn((
                        cell(name_width),
                        children![text(font, &row.name, 14.0, 700, TEXT)],
                    ));
                    if let Some(mode) = &row.mode {
                        let tone = match mode.as_str() {
                            "survival" => DANGER,
                            "duel" => GOLD,
                            _ => BLUE,
                        };
                        r.spawn((
                            cell(mode_width),
                            children![text(font, mode_name(mode), 13.0, 700, tone)],
                        ));
                    }
                    r.spawn((
                        cell(if row.mode.is_some() { 14.0 } else { 24.0 }),
                        children![text(font, &row.players, 13.0, 600, TEXT)],
                    ));
                    if row.mode.is_some() {
                        r.spawn((
                            cell(10.0),
                            children![text(font, &row.wave, 13.0, 600, TEXT)],
                        ));
                    }
                    let mut join = r.spawn(Node {
                        width: px(96),
                        height: px(30),
                        margin: UiRect::left(Val::Auto),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        border: UiRect::all(px(1)),
                        ..default()
                    });
                    match row.join {
                        Some(action) if first => {
                            join.insert((
                                Press(action),
                                Shade {
                                    rest: ACCENT,
                                    hover: Color::srgb(1.0, 0.72, 0.45),
                                },
                                Hovered::default(),
                                BackgroundColor(ACCENT),
                                BorderColor::all(ACCENT),
                            ))
                            .with_child(button_text(font, "JOIN", DARK));
                        }
                        Some(action) => {
                            join.insert(ghost(action))
                                .with_child(button_text(font, "JOIN", TEXT));
                        }
                        None if row.here => {
                            join.insert(BorderColor::all(ACCENT.with_alpha(0.5)))
                                .with_child(button_text(font, "PLAYING", ACCENT));
                        }
                        None => {
                            join.insert(BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.1)))
                                .with_child(button_text(font, "FULL", TEXT.with_alpha(0.4)));
                        }
                    }
                });
            }
        });
}

/// Your name, or what you're typing.
fn name_field(
    menu: Res<Menu>,
    name: Res<LocalName>,
    time: Res<Time>,
    mut shown: Single<&mut Text, With<NameText>>,
) {
    if !menu.open {
        return;
    }
    let words = match &menu.typing {
        // A blinking caret.
        Some(typed) if ((time.elapsed_secs() * 2.0) as u32).is_multiple_of(2) => {
            format!("{typed}|")
        }
        Some(typed) => typed.clone(),
        None => name.0.clone(),
    };
    if shown.0 != words {
        shown.0 = words;
    }
}

/// The kicker, the panel's title, the status line and the counts.
fn words(
    menu: Res<Menu>,
    listed: Res<Listed>,
    discovery: Res<Discovery>,
    mut texts: Query<(&Txt, &mut Text, &mut TextColor)>,
) {
    if !menu.open {
        return;
    }
    let host = listed
        .lobby
        .split("://")
        .last()
        .unwrap_or_default()
        .trim_end_matches('/')
        .to_uppercase();
    let players: u32 = listed.games.iter().map(|g| g.players).sum();
    let (status, error) = if !menu.status.text.is_empty() {
        (menu.status.text.clone(), menu.status.error)
    } else if let (View::Online, Some(why)) = (menu.view, &listed.error) {
        (capital(why), true)
    } else {
        ("Pick a game to join, or start one.".to_string(), false)
    };
    for (txt, mut shown, mut color) in &mut texts {
        let (words, tone) = match (txt, menu.view) {
            (Txt::Kicker, View::Online) if host.is_empty() => ("ONLINE".into(), DANGER),
            (Txt::Kicker, View::Online) => (format!("ONLINE · {host}"), DANGER),
            (Txt::Kicker, View::Lan) => ("THIS NETWORK".into(), GOLD),
            (Txt::PanelKick, View::Online) => ("GAMES RUNNING".into(), DIM_TEXT),
            (Txt::PanelKick, View::Lan) => ("ON THIS NETWORK".into(), DIM_TEXT),
            (Txt::PanelTitle, View::Online) => ("JOIN A GAME".into(), TEXT),
            (Txt::PanelTitle, View::Lan) => ("LAN GAMES".into(), TEXT),
            (Txt::Status, _) => (status.clone(), if error { DANGER } else { DIM_TEXT }),
            (Txt::Counts, View::Online) => (
                format!(
                    "{} · {}",
                    count(listed.games.len(), "GAME"),
                    count(players as usize, "PLAYER")
                ) + " ONLINE",
                DIM_TEXT,
            ),
            (Txt::Counts, View::Lan) => {
                (count(discovery.found().len(), "GAME") + " FOUND", DIM_TEXT)
            }
        };
        if shown.0 != words {
            shown.0 = words;
        }
        color.set_if_neq(TextColor(tone));
    }
}

fn count(n: usize, thing: &str) -> String {
    format!("{n} {thing}{}", if n == 1 { "" } else { "S" })
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Buttons light up under the mouse; the name field's edge while typing.
#[allow(clippy::type_complexity)]
fn hover(
    menu: Res<Menu>,
    mut buttons: Query<
        (&Hovered, &Shade, &mut BackgroundColor),
        Or<(Changed<Hovered>, Added<Shade>)>,
    >,
    mut edge: Single<&mut BorderColor, With<NameEdge>>,
) {
    for (hovered, shade, mut color) in &mut buttons {
        color.set_if_neq(BackgroundColor(if hovered.get() {
            shade.hover
        } else {
            shade.rest
        }));
    }
    let tone = if menu.typing.is_some() { TEXT } else { ACCENT };
    edge.set_if_neq(BorderColor::all(tone));
}
