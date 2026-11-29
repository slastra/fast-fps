//! The draft as players see it: three cards in the HUD's own style, like
//! the rest of survival's overlays (`hud.rs`): flat dark panels with square
//! corners, their rarity in the bottom edge (gray, blue, or gold that
//! pulses). Each has its key, what kind of card it is, a picture (the gun's
//! portrait in color, an ammo round, an emblem), its name, what it does,
//! and at the foot how far a gun's levels go or which combo an ammo would
//! make. Keys 1-3 take one; the taken card lifts for a moment before they go.

use bevy::prelude::*;

use super::{
    Me,
    art::CardArt,
    cards::{Ammo, Build, CARDS, Card, Combo, Effect, Rarity},
    protocol::Phase,
};
use crate::{
    hud::{HudFont, SOLID, TEXT, TRACK, label},
    net::WeaponMods,
    weapon::{RENDER_ASPECT, WeaponKind, WeaponRenders},
};

/// How long the taken card stays up, lifted, after it's taken.
const TAKEN_SECS: f32 = 0.45;
const WIDTH: f32 = 178.0;
const HEIGHT: f32 = 226.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Taken>()
        .add_systems(Startup, spawn)
        .add_systems(Update, (show, pulse).chain());
}

/// The card this player just took (its place in the offer) and when, so it
/// can stay up a moment.
#[derive(Resource, Default)]
pub struct Taken(pub Option<(usize, f32)>);

// ---- Look -----------------------------------------------------------------------

/// A rarity's color: its edge, key, label and pips.
fn tone(r: Rarity) -> Color {
    match r {
        Rarity::Common => Color::srgb(0.73, 0.70, 0.66),
        Rarity::Rare => Color::srgb(0.42, 0.72, 1.0),
        Rarity::Legendary => Color::srgb(1.0, 0.77, 0.34),
    }
}

const RARE_TEXT: Color = Color::srgb(0.42, 0.72, 1.0);
/// The edge along a card's foot.
const EDGE: f32 = 3.0;

// ---- What a card shows ----------------------------------------------------------

enum Art {
    Gun(WeaponKind),
    Image(Handle<Image>),
    /// A round emblem with these letters.
    Emblem(String),
}

enum Foot {
    None,
    Note(String),
    Combo(String),
    Pips(u8),
}

struct Face {
    tag: String,
    art: Art,
    foot: Foot,
}

fn ammo_name(a: Ammo) -> &'static str {
    match a {
        Ammo::Incendiary => "Incendiary",
        Ammo::Frost => "Frost",
        Ammo::Shock => "Shock",
        Ammo::Piercing => "Piercing",
        Ammo::Explosive => "Explosive Tip",
        Ammo::Leech => "Leech",
    }
}

fn roman(n: u8) -> &'static str {
    ["", "I", "II", "III"][n.min(3) as usize]
}

fn face(card: &Card, build: &Build, art: &CardArt) -> Face {
    match card.effect {
        Effect::Unlock(w) => Face {
            tag: "WEAPON".into(),
            art: Art::Gun(w),
            foot: Foot::Note(if w == WeaponKind::Grenade {
                "Two now, two each wave".into()
            } else {
                format!("Comes with {} rounds", WeaponMods::mag_of(None, w) * 4)
            }),
        },
        Effect::Level(w, n) => Face {
            tag: format!("{} {}", w.def().name.to_uppercase(), roman(n)),
            art: Art::Gun(w),
            foot: Foot::Pips(n),
        },
        Effect::Load(a) => Face {
            tag: "AMMO".into(),
            art: Art::Image(art.ammo(a)),
            foot: match build.ammo.as_slice() {
                // A second slot with one ammo in it: what this would make.
                [have] if build.slots == 2 => match Combo::of(*have, a) {
                    Some(combo) => {
                        Foot::Combo(format!("With your {}: {}", ammo_name(*have), combo.name()))
                    }
                    None => Foot::Note(format!("No combo with {}", ammo_name(*have))),
                },
                _ => Foot::None,
            },
        },
        Effect::TwinBelt => Face {
            tag: "AMMO SLOT".into(),
            art: Art::Image(art.twin.clone()),
            foot: match build.ammo.as_slice() {
                [have] => Foot::Combo(format!("Pair your {} for a combo", ammo_name(*have))),
                _ => Foot::None,
            },
        },
        Effect::Perk(_) => Face {
            tag: "PERK".into(),
            art: Art::Emblem(
                card.name
                    .split([' ', '-'])
                    .filter_map(|w| w.chars().next())
                    .take(2)
                    .collect(),
            ),
            foot: Foot::None,
        },
        Effect::Supplies => Face {
            tag: "REFILL".into(),
            art: Art::Image(art.supplies.clone()),
            foot: Foot::None,
        },
        Effect::Patch => Face {
            tag: "REFILL".into(),
            art: Art::Image(art.patch.clone()),
            foot: Foot::None,
        },
    }
}

// ---- The nodes --------------------------------------------------------------------

#[derive(Component)]
struct Row;

/// Card `i`, and its parts.
#[derive(Component)]
struct Frame(usize);
#[derive(Component)]
struct Key(usize);
#[derive(Component)]
struct Tag(usize);
#[derive(Component)]
struct Gun(usize);
#[derive(Component)]
struct Picture(usize);
#[derive(Component)]
struct Emblem(usize);
#[derive(Component)]
struct Letters(usize);
#[derive(Component)]
struct CardName(usize);
#[derive(Component)]
struct Grade(usize);
#[derive(Component)]
struct Words(usize);
#[derive(Component)]
struct ComboBox(usize);
#[derive(Component)]
struct ComboText(usize);
#[derive(Component)]
struct Note(usize);
#[derive(Component)]
struct Pip(usize, u8);

fn left(font: TextFont, color: Color) -> impl Bundle {
    (
        Text::new(""),
        font,
        TextColor(color),
        TextLayout::justify(Justify::Left),
        TextShadow {
            offset: Vec2::new(0.0, 1.0),
            color: Color::srgba(0.0, 0.0, 0.0, 0.6),
        },
    )
}

fn spawn(mut commands: Commands, hud: Res<HudFont>) {
    commands
        .spawn((
            Row,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                top: px(238),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(9),
                ..default()
            },
            Visibility::Hidden,
            Pickable::IGNORE,
        ))
        .with_children(|col| {
            col.spawn(label(
                &hud,
                "CHOOSE A CARD  ·  1  2  3",
                TEXT.with_alpha(0.85),
            ));
            col.spawn(Node {
                column_gap: px(14),
                ..default()
            })
            .with_children(|row| {
                for i in 0..3 {
                    card(row, &hud, i);
                }
            });
        });
}

fn card(row: &mut ChildSpawnerCommands, hud: &HudFont, i: usize) {
    row.spawn((
        Frame(i),
        Node {
            width: px(WIDTH),
            height: px(HEIGHT),
            flex_direction: FlexDirection::Column,
            border: UiRect::bottom(px(EDGE)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(SOLID.with_alpha(0.9)),
        BorderColor::all(tone(Rarity::Common)),
        BoxShadow(vec![ShadowStyle {
            color: Color::srgba(0.0, 0.0, 0.0, 0.5),
            x_offset: px(0),
            y_offset: px(10),
            spread_radius: px(-6),
            blur_radius: px(20),
        }]),
    ))
    .with_children(|card| {
        // The picture, with the key and what kind of card it is above it.
        card.spawn((
            Node {
                width: percent(100),
                height: px(112),
                flex_shrink: 0.0,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::bottom(px(1)),
                ..default()
            },
            BorderColor::all(TRACK),
            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.035)),
        ))
        .with_children(|art| {
            art.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: px(8),
                    left: px(8),
                    align_items: AlignItems::Center,
                    column_gap: px(7),
                    ..default()
                },
                ZIndex(1),
            ))
            .with_children(|top| {
                top.spawn((
                    Key(i),
                    Node {
                        width: px(20),
                        height: px(20),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(TEXT),
                ))
                .with_child((
                    Text::new(format!("{}", i + 1)),
                    hud.at(11.0, 800),
                    TextColor(Color::srgb(0.05, 0.05, 0.07)),
                ));
                top.spawn((Tag(i), label(hud, "", TEXT)));
            });
            art.spawn((
                Gun(i),
                Node {
                    width: px(152),
                    height: px(152.0 / RENDER_ASPECT),
                    margin: UiRect::top(px(14)),
                    display: Display::None,
                    ..default()
                },
                ImageNode::default().with_color(TEXT),
            ));
            art.spawn((
                Picture(i),
                Node {
                    width: px(72),
                    height: px(72),
                    margin: UiRect::top(px(12)),
                    display: Display::None,
                    ..default()
                },
                ImageNode::default(),
            ));
            art.spawn((
                Emblem(i),
                Node {
                    width: px(56),
                    height: px(56),
                    margin: UiRect::top(px(12)),
                    border: UiRect::all(px(2)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    display: Display::None,
                    ..default()
                },
                BorderColor::all(TEXT),
            ))
            .with_child((
                Letters(i),
                Text::new(""),
                hud.at(22.0, 800),
                TextColor(TEXT),
            ));
        });
        // Its name, rarity and what it does.
        card.spawn(Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::new(px(12), px(12), px(11), px(0)),
            row_gap: px(3),
            ..default()
        })
        .with_children(|words| {
            words.spawn((
                CardName(i),
                left(hud.at(15.0, 800), TEXT),
                bevy::text::LetterSpacing::Px(0.6),
            ));
            words.spawn((Grade(i), label(hud, "", TEXT)));
            words.spawn((
                Words(i),
                left(hud.at(11.5, 500), TEXT.with_alpha(0.85)),
                Node {
                    margin: UiRect::top(px(6)),
                    ..default()
                },
            ));
        });
        // The foot: a combo, level pips, or a note.
        card.spawn(Node {
            width: percent(100),
            padding: UiRect::axes(px(12), px(0)),
            margin: UiRect::new(px(0), px(0), Val::Auto, px(12)),
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .with_children(|foot| {
            foot.spawn((
                ComboBox(i),
                Node {
                    width: percent(100),
                    padding: UiRect::axes(px(7), px(5)),
                    border: UiRect::left(px(2)),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(RARE_TEXT.with_alpha(0.1)),
                BorderColor::all(RARE_TEXT),
            ))
            .with_child((ComboText(i), left(hud.at(10.0, 600), RARE_TEXT)));
            foot.spawn((Note(i), left(hud.at(10.0, 600), TEXT.with_alpha(0.6))));
            foot.spawn(Node {
                column_gap: px(4),
                ..default()
            })
            .with_children(|pips| {
                for n in 1..=3 {
                    pips.spawn((
                        Pip(i, n),
                        Node {
                            width: px(24),
                            height: px(3),
                            display: Display::None,
                            ..default()
                        },
                        BackgroundColor(TEXT),
                    ));
                }
            });
        });
    });
}

fn set(text: &mut Text, to: &str) {
    if text.0 != to {
        text.0 = to.to_string();
    }
}

fn shown(node: &mut Node, on: bool) {
    let want = if on { Display::Flex } else { Display::None };
    if node.display != want {
        node.display = want;
    }
}

/// Fill the cards from the offer, and keep a taken card up for a moment.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show(
    time: Res<Time>,
    me: Res<Me>,
    taken: Res<Taken>,
    icons: Option<Res<WeaponRenders>>,
    art: Option<Res<CardArt>>,
    mut last: Local<Vec<u8>>,
    mut row: Single<&mut Visibility, With<Row>>,
    mut frames: Query<(&Frame, &mut Node, &mut BorderColor, &mut Visibility), Without<Row>>,
    mut parts: ParamSet<(
        Query<(&Key, &mut BackgroundColor)>,
        Query<(
            AnyOf<(&Tag, &CardName, &Grade, &Words, &ComboText, &Note, &Letters)>,
            &mut Text,
            &mut TextColor,
        )>,
        Query<
            (
                AnyOf<(&Gun, &Picture, &Emblem, &ComboBox)>,
                &mut Node,
                Option<&mut ImageNode>,
                Option<&mut BorderColor>,
            ),
            Without<Frame>,
        >,
        Query<(&Pip, &mut Node, &mut BackgroundColor), Without<Frame>>,
    )>,
) {
    let (Some(icons), Some(art)) = (icons, art) else {
        return;
    };
    let now = time.elapsed_secs();
    let choosing =
        me.run.as_ref().is_some_and(|r| r.phase == Phase::Breather) && !me.offer.is_empty();
    let lifted = taken
        .0
        .filter(|(_, at)| now - at < TAKEN_SECS && !last.is_empty());
    if choosing {
        if *last != me.offer {
            *last = me.offer.clone();
        }
    } else if lifted.is_none() {
        last.clear();
    }
    row.set_if_neq(if last.is_empty() {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    });
    if last.is_empty() {
        return;
    }
    let cards: Vec<&Card> = last.iter().map(|&id| &CARDS[id as usize]).collect();
    let faces: Vec<Face> = cards.iter().map(|c| face(c, &me.build, &art)).collect();

    for (f, mut node, mut edge, mut visibility) in &mut frames {
        let i = f.0;
        let Some(card) = cards.get(i) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        // While the taken card is up, the others are gone and it lifts.
        let up = lifted.is_some_and(|(n, _)| n == i);
        let gone = lifted.is_some() && !up;
        visibility.set_if_neq(if gone {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        let top = if up { px(-16) } else { px(0) };
        if node.top != top {
            node.top = top;
        }
        // A legendary card's edge pulses (`pulse`).
        if card.rarity != Rarity::Legendary {
            let want = BorderColor::all(tone(card.rarity));
            if *edge != want {
                *edge = want;
            }
        }
    }
    for (key, mut bg) in &mut parts.p0() {
        if let Some(card) = cards.get(key.0) {
            bg.set_if_neq(BackgroundColor(tone(card.rarity)));
        }
    }
    for (which, mut text, mut color) in &mut parts.p1() {
        let (tag, name, grade, words, combo, note, letters) = which;
        let i = [
            tag.map(|t| t.0),
            name.map(|t| t.0),
            grade.map(|t| t.0),
            words.map(|t| t.0),
            combo.map(|t| t.0),
            note.map(|t| t.0),
            letters.map(|t| t.0),
        ]
        .into_iter()
        .flatten()
        .next()
        .unwrap_or(0);
        let (Some(card), Some(f)) = (cards.get(i), faces.get(i)) else {
            continue;
        };
        let tone = tone(card.rarity);
        if tag.is_some() {
            set(&mut text, &f.tag);
            color.set_if_neq(TextColor(tone));
        } else if name.is_some() {
            set(&mut text, &card.name.to_uppercase());
        } else if grade.is_some() {
            let grade = match card.rarity {
                Rarity::Common => "COMMON",
                Rarity::Rare => "RARE",
                Rarity::Legendary => "LEGENDARY",
            };
            set(&mut text, grade);
            color.set_if_neq(TextColor(tone));
        } else if words.is_some() {
            set(&mut text, card.text);
        } else if combo.is_some() {
            set(&mut text, if let Foot::Combo(s) = &f.foot { s } else { "" });
        } else if note.is_some() {
            set(&mut text, if let Foot::Note(s) = &f.foot { s } else { "" });
        } else if letters.is_some() {
            set(&mut text, if let Art::Emblem(s) = &f.art { s } else { "" });
            color.set_if_neq(TextColor(tone));
        }
    }
    for (which, mut node, image, border) in &mut parts.p2() {
        let (gun, picture, emblem, combo) = which;
        let i = gun
            .map(|g| g.0)
            .or(picture.map(|p| p.0))
            .or(emblem.map(|e| e.0))
            .or(combo.map(|c| c.0))
            .unwrap_or(0);
        let (Some(card), Some(f)) = (cards.get(i), faces.get(i)) else {
            continue;
        };
        if gun.is_some() {
            let on = matches!(f.art, Art::Gun(_));
            shown(&mut node, on);
            if let (Art::Gun(w), Some(mut image)) = (&f.art, image) {
                let handle = icons.get(*w);
                if image.image != handle {
                    image.image = handle;
                }
            }
        } else if picture.is_some() {
            shown(&mut node, matches!(f.art, Art::Image(_)));
            if let (Art::Image(handle), Some(mut image)) = (&f.art, image)
                && image.image != *handle
            {
                image.image = handle.clone();
            }
        } else if emblem.is_some() {
            shown(&mut node, matches!(f.art, Art::Emblem(_)));
            if let Some(mut border) = border {
                let want = BorderColor::all(tone(card.rarity));
                if *border != want {
                    *border = want;
                }
            }
        } else if combo.is_some() {
            shown(&mut node, matches!(f.foot, Foot::Combo(_)));
        }
    }
    for (pip, mut node, mut bg) in &mut parts.p3() {
        let (Some(card), Some(f)) = (cards.get(pip.0), faces.get(pip.0)) else {
            continue;
        };
        let level = if let Foot::Pips(n) = f.foot { n } else { 0 };
        shown(&mut node, level > 0);
        let tone = tone(card.rarity);
        let color = if pip.1 <= level {
            tone
        } else {
            Color::srgba(1.0, 1.0, 1.0, 0.18)
        };
        bg.set_if_neq(BackgroundColor(color));
    }
}

/// A legendary card's gold edge pulses.
fn pulse(time: Res<Time>, me: Res<Me>, mut frames: Query<(&Frame, &mut BorderColor)>) {
    let glow = 0.65 + 0.35 * (time.elapsed_secs() * 3.0).sin();
    for (f, mut edge) in &mut frames {
        let legendary = me
            .offer
            .get(f.0)
            .is_some_and(|&id| CARDS[id as usize].rarity == Rarity::Legendary);
        if legendary {
            *edge = BorderColor::all(tone(Rarity::Legendary).with_alpha(glow));
        }
    }
}
