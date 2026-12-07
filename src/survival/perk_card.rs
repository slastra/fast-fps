//! The red card that says a new zombie perk has joined the run: its icon
//! and name, what it does, how to spot it and how to beat it. It shows for
//! [`CARD_SECS`] as the wave that brings it begins, under the wave banner.
//! Perks already in the run when this player joined aren't announced.

use bevy::{prelude::*, text::LetterSpacing};

use super::{
    Me,
    art::PerkArt,
    perks::{PERKS, key},
};
use crate::{
    debug::probe::Probe,
    hud::{DANGER, HudFont, SOLID, TEXT, label, text},
};

/// How long the card stays up.
const CARD_SECS: f32 = 6.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Announced>()
        .add_systems(Startup, spawn)
        .add_systems(Update, (watch, show).chain());
}

/// The perks this player knows are in the run, and the one being
/// announced, since when.
#[derive(Resource, Default)]
struct Announced {
    known: Option<u8>,
    showing: Option<(u8, f32)>,
}

#[derive(Component)]
struct Card;
#[derive(Component)]
struct Icon;

/// Text on the card.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Line {
    Name,
    Does,
    Mark,
    Counter,
}

fn spawn(mut commands: Commands, font: Res<HudFont>) {
    let font = &*font;
    let dim = TEXT.with_alpha(0.62);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                top: percent(41),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|layer| {
            layer
                .spawn((
                    Card,
                    Visibility::Hidden,
                    Node {
                        width: px(430),
                        column_gap: px(16),
                        padding: UiRect::new(px(16), px(18), px(14), px(14)),
                        border: UiRect::left(px(3)),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(SOLID),
                    BorderColor::all(DANGER),
                ))
                .with_children(|card| {
                    card.spawn((
                        Icon,
                        ImageNode {
                            color: DANGER,
                            ..default()
                        },
                        Node {
                            width: px(72),
                            height: px(72),
                            flex_shrink: 0.0,
                            ..default()
                        },
                    ));
                    card.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(3),
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn(label(font, "NEW ZOMBIE PERK", DANGER));
                        c.spawn((
                            Line::Name,
                            text(font, "", 24.0, 800, TEXT),
                            LetterSpacing::Px(1.0),
                        ));
                        c.spawn((Line::Does, text(font, "", 12.5, 600, TEXT)));
                        c.spawn(Node {
                            column_gap: px(8),
                            margin: UiRect::top(px(5)),
                            align_items: AlignItems::Baseline,
                            ..default()
                        })
                        .with_children(|r| {
                            r.spawn(label(font, "LOOK FOR", dim));
                            r.spawn((Line::Mark, text(font, "", 11.5, 500, TEXT)));
                        });
                        c.spawn(Node {
                            column_gap: px(8),
                            align_items: AlignItems::Baseline,
                            ..default()
                        })
                        .with_children(|r| {
                            r.spawn(label(font, "BEAT IT", dim));
                            r.spawn((Line::Counter, text(font, "", 11.5, 500, TEXT)));
                        });
                    });
                });
        });
}

/// Notice a perk joining the run.
fn watch(time: Res<Time>, me: Res<Me>, mut announced: ResMut<Announced>) {
    let Some(run) = &me.run else {
        *announced = Announced::default();
        return;
    };
    let Some(known) = announced.known else {
        announced.known = Some(run.perks);
        return;
    };
    let new = run.perks & !known;
    if new != 0 {
        announced.showing = Some((new.trailing_zeros() as u8, time.elapsed_secs()));
    }
    // A new run takes the pool back to nothing.
    announced.known = Some(run.perks);
}

#[allow(clippy::type_complexity)]
fn show(
    time: Res<Time>,
    mut announced: ResMut<Announced>,
    art: Res<PerkArt>,
    mut card: Single<(&mut Visibility, &mut BackgroundColor, &mut BorderColor), With<Card>>,
    mut icon: Single<&mut ImageNode, With<Icon>>,
    mut lines: Query<(&Line, &mut Text, &mut TextColor)>,
    mut probe: ResMut<Probe>,
) {
    let now = time.elapsed_secs();
    let shown = announced
        .showing
        .filter(|(_, since)| now - since < CARD_SECS);
    if shown.is_none() {
        announced.showing = None;
    }
    probe.set(
        "perk_card",
        shown.map_or_else(|| "none".into(), |s| key(s.0)),
    );
    let (vis, bg, edge) = &mut *card;
    let Some((perk, since)) = shown else {
        vis.set_if_neq(Visibility::Hidden);
        return;
    };
    vis.set_if_neq(Visibility::Inherited);
    let t = now - since;
    let a = (t / 0.2).min(1.0) * ((CARD_SECS - t) / 0.6).min(1.0);
    bg.set_if_neq(BackgroundColor(SOLID.with_alpha(SOLID.alpha() * a)));
    let want = BorderColor::all(DANGER.with_alpha(a));
    if **edge != want {
        **edge = want;
    }
    let info = &PERKS[perk as usize];
    if let Some(image) = art.0.get(perk as usize).cloned().flatten()
        && icon.image != image
    {
        icon.image = image;
    }
    icon.color = DANGER.with_alpha(a);
    for (line, mut words, mut color) in &mut lines {
        let (s, c) = match line {
            Line::Name => (info.name.to_uppercase(), TEXT),
            Line::Does => (info.does.to_string(), TEXT.with_alpha(0.9)),
            Line::Mark => (info.mark.to_string(), TEXT.with_alpha(0.85)),
            Line::Counter => (info.counter.to_string(), TEXT.with_alpha(0.85)),
        };
        if words.0 != s {
            words.0 = s;
        }
        color.set_if_neq(TextColor(c.with_alpha(c.alpha() * a)));
    }
}
