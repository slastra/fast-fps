//! Bites on the HUD (`server/survival/infection.rs`): while a player
//! carries zombie bites, a sick green pulses in from the screen's edges,
//! stronger and quicker with each bite; a row of pips over the health
//! number counts them; and the health bar turns green as it drains.

use bevy::prelude::*;

use super::Me;
use crate::{
    config::SURVIVAL_MAX_BITES,
    hud::{HealthTone, HudFont, TRACK, label},
};

/// The color of infection.
pub const SICK: Color = Color::srgb(0.6, 0.88, 0.2);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn).add_systems(Update, update);
}

#[derive(Component)]
struct Veil;
#[derive(Component)]
struct Pips;
#[derive(Component)]
struct Pip(u8);

/// The veil's gradient at strength `a` (0 to 1).
fn veil(a: f32) -> BackgroundGradient {
    BackgroundGradient::from(RadialGradient::new(
        UiPosition::CENTER,
        RadialGradientShape::FarthestCorner,
        vec![
            ColorStop::percent(Color::srgba(0.1, 0.3, 0.0, 0.0), 0.0),
            ColorStop::percent(Color::srgba(0.1, 0.3, 0.0, 0.0), 62.0),
            ColorStop::percent(Color::srgba(0.18, 0.42, 0.03, 0.18 * a), 82.0),
            ColorStop::percent(Color::srgba(0.25, 0.5, 0.05, 0.4 * a), 100.0),
        ],
    ))
}

fn spawn(mut commands: Commands, font: Res<HudFont>) {
    commands.spawn((
        Veil,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        veil(0.0),
        Visibility::Hidden,
        Pickable::IGNORE,
    ));
    // Over the health number, bottom left (`hud/mod.rs`).
    commands
        .spawn((
            Pips,
            Node {
                position_type: PositionType::Absolute,
                left: px(34),
                bottom: px(118),
                align_items: AlignItems::Center,
                column_gap: px(4),
                ..default()
            },
            Visibility::Hidden,
            Pickable::IGNORE,
        ))
        .with_children(|row| {
            row.spawn((
                label(&font, "INFECTED", SICK),
                Node {
                    margin: UiRect::right(px(6)),
                    ..default()
                },
            ));
            for i in 0..SURVIVAL_MAX_BITES {
                row.spawn((
                    Pip(i),
                    Node {
                        width: px(14),
                        height: px(5),
                        ..default()
                    },
                    BackgroundColor(TRACK),
                ));
            }
        });
}

#[allow(clippy::type_complexity)]
fn update(
    time: Res<Time>,
    me: Res<Me>,
    mut tone: ResMut<HealthTone>,
    mut veils: Single<(&mut BackgroundGradient, &mut Visibility), With<Veil>>,
    mut row: Single<&mut Visibility, (With<Pips>, Without<Veil>)>,
    mut pips: Query<(&Pip, &mut BackgroundColor)>,
    mut phase: Local<f32>,
) {
    let up = me.run.is_some() && me.fallen.is_none() && !me.out;
    let bites = if up { me.bites } else { 0 };
    let shown = if bites > 0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    veils.1.set_if_neq(shown);
    row.set_if_neq(shown);
    let want = (bites > 0).then_some(SICK);
    if tone.0 != want {
        tone.0 = want;
    }
    if bites == 0 {
        *phase = 0.0;
        return;
    }
    // A slow throb, quicker and stronger with more bites.
    let b = f32::from(bites);
    *phase += time.delta_secs() * (0.5 + 0.15 * b);
    let throb = 0.5 + 0.5 * (*phase * std::f32::consts::TAU).sin();
    let strength = (0.4 + 0.12 * b) * (0.6 + 0.4 * throb);
    *veils.0 = veil(strength.min(1.0));
    for (pip, mut color) in &mut pips {
        let c = if pip.0 < bites { SICK } else { TRACK };
        color.set_if_neq(BackgroundColor(c));
    }
}
