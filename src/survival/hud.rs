//! Survival's overlays, all in the HUD's own style ("Field"): flat dark
//! panels with a colored edge, spaced caps labels, heavy numbers and thin
//! square bars.
//!
//! - the tracker along the top: the wave and the zombies left, or the
//!   breather's countdown; under it, the ammo and combo loaded
//! - the banner as a wave begins
//! - teammates down the left
//! - being down: red closing in, the bleed-out count and its bar; or bled out
//! - the revive prompt, beside a downed teammate
//! - the end of a run: how far it got, and the countdown to the next
//!
//! The cards are in `draft_ui.rs`, in the same style.

use bevy::{prelude::*, text::LetterSpacing};

use super::{
    Me,
    protocol::{BLACKOUT, BRUTES, Phase, RUSH, special_name},
};
use crate::{
    config::{SURVIVAL_BLEED_SECS, SURVIVAL_FIRST_BREATHER_SECS, SURVIVAL_OVER_SECS},
    hud::{ACCENT, DANGER, GOLD, GOOD, HudFont, SOLID, TEXT, TRACK, label, text},
};

/// How long the banner stays up when a wave begins.
const CALL_SECS: f32 = 2.6;
/// Teammates listed down the left; more than this are left off.
const MATES: usize = 4;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn).add_systems(Update, update);
}

/// A line of text the overlays fill in.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Txt {
    TrackLabel,
    TrackBig,
    TrackSide,
    TrackCount,
    Chip(usize),
    BannerKick,
    BannerBig,
    BannerSub,
    DownNum,
    DownLabel,
    DownBig,
    DownSub,
    HelpTitle,
    HelpSub,
    OverStat(usize),
    OverSecs,
    MateName(usize),
    MateStatus(usize),
}

/// The filled part of a bar.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Fill {
    Track,
    Down,
    Help,
    Over,
    Mate(usize),
}

/// Something shown or hidden as a whole.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Shown {
    Tracker,
    Chip(usize),
    Banner,
    Veil,
    Down,
    DownMeter,
    Help,
    Mate(usize),
    Dim,
    Over,
}

/// A panel whose edge changes color: a teammate's row.
#[derive(Component)]
struct Edge(usize);

/// The groups that move out of the cards' way while they're up.
#[derive(Component)]
struct DownRoot;
#[derive(Component)]
struct HelpRoot;

fn layer(top: Val) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            top,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// A flat dark panel's colors, with its edge (the node gives the edge a
/// width on one side).
fn panel(edge: Color) -> impl Bundle {
    (BackgroundColor(SOLID), BorderColor::all(edge))
}

/// A thin bar `width` wide, filled by `fill`.
fn bar(parent: &mut ChildSpawnerCommands, width: Val, height: f32, fill: Fill, color: Color) {
    parent
        .spawn((
            Node {
                width,
                height: px(height),
                ..default()
            },
            BackgroundColor(TRACK),
        ))
        .with_child((
            fill,
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(color),
        ));
}

fn spawn(mut commands: Commands, font: Res<HudFont>) {
    let font = &*font;
    let dim = TEXT.with_alpha(0.62);

    // Red closing in from the edges while you're down.
    commands.spawn((
        Shown::Veil,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundGradient::from(RadialGradient::new(
            UiPosition::CENTER,
            RadialGradientShape::FarthestCorner,
            vec![
                ColorStop::percent(Color::srgba(0.0, 0.0, 0.0, 0.18), 0.0),
                ColorStop::percent(Color::srgba(0.2, 0.0, 0.0, 0.3), 45.0),
                ColorStop::percent(Color::srgba(0.45, 0.03, 0.01, 0.82), 100.0),
            ],
        )),
        Visibility::Hidden,
        Pickable::IGNORE,
    ));
    // The world darkens behind the end of a run.
    commands.spawn((
        Shown::Dim,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
        Visibility::Hidden,
        Pickable::IGNORE,
    ));

    // The tracker, top center.
    commands
        .spawn((layer(px(14)), Shown::Tracker, Visibility::Hidden))
        .with_children(|top| {
            top.spawn((
                panel(ACCENT),
                Node {
                    border: UiRect::bottom(px(2)),
                    padding: UiRect::axes(px(13), px(7)),
                    align_items: AlignItems::Center,
                    column_gap: px(12),
                    ..default()
                },
            ))
            .with_children(|p| {
                p.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    ..default()
                })
                .with_children(|c| {
                    c.spawn((Txt::TrackLabel, label(font, "", dim)));
                    c.spawn((Txt::TrackBig, text(font, "", 21.0, 800, TEXT)));
                });
                p.spawn((
                    Node {
                        width: px(1),
                        height: px(30),
                        ..default()
                    },
                    BackgroundColor(TRACK),
                ));
                p.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(5),
                    width: px(150),
                    ..default()
                })
                .with_children(|c| {
                    c.spawn(Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Baseline,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((Txt::TrackSide, label(font, "", dim)));
                        row.spawn((Txt::TrackCount, text(font, "", 12.0, 700, TEXT)));
                    });
                    bar(c, percent(100), 2.0, Fill::Track, ACCENT);
                });
            });
            // The ammo loaded, and the combo it makes.
            top.spawn(Node {
                margin: UiRect::top(px(5)),
                column_gap: px(4),
                ..default()
            })
            .with_children(|chips| {
                for i in 0..3 {
                    let tone = if i == 2 { GOLD } else { TEXT };
                    chips
                        .spawn((
                            Shown::Chip(i),
                            panel(tone),
                            Node {
                                border: UiRect::left(px(2)),
                                padding: UiRect::axes(px(7), px(3)),
                                ..default()
                            },
                            Visibility::Hidden,
                        ))
                        .with_child((Txt::Chip(i), text(font, "", 9.5, 600, tone)));
                }
            });
        });

    // The banner as a wave begins.
    commands
        .spawn((layer(percent(23)), Shown::Banner, Visibility::Hidden))
        .with_children(|b| {
            b.spawn((Txt::BannerKick, label(font, "", DANGER)));
            b.spawn((
                Txt::BannerBig,
                text(font, "", 54.0, 800, TEXT),
                LetterSpacing::Px(2.0),
            ));
            b.spawn((
                Node {
                    width: px(150),
                    height: px(2),
                    margin: UiRect::vertical(px(6)),
                    ..default()
                },
                BackgroundColor(ACCENT),
            ));
            b.spawn((
                Txt::BannerSub,
                text(font, "", 13.0, 500, TEXT.with_alpha(0.85)),
            ));
        });

    // Teammates, down the left.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(18),
                top: percent(33),
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|team| {
            for i in 0..MATES {
                team.spawn((
                    Shown::Mate(i),
                    Edge(i),
                    panel(ACCENT),
                    Node {
                        border: UiRect::left(px(2)),
                        padding: UiRect::axes(px(9), px(5)),
                        width: px(176),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(4),
                        ..default()
                    },
                    Visibility::Hidden,
                ))
                .with_children(|row| {
                    row.spawn(Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Baseline,
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|top| {
                        top.spawn((
                            Txt::MateName(i),
                            text(font, "", 11.0, 600, TEXT),
                            TextLayout::new(Justify::Left, bevy::text::LineBreak::NoWrap),
                        ));
                        top.spawn((
                            Txt::MateStatus(i),
                            text(font, "", 10.0, 700, TEXT),
                            TextLayout::new(Justify::Left, bevy::text::LineBreak::NoWrap),
                            Node {
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                    });
                    bar(row, percent(100), 2.0, Fill::Mate(i), TEXT);
                });
            }
        });

    // Being down, or bled out.
    commands
        .spawn((
            layer(percent(38)),
            DownRoot,
            Shown::Down,
            Visibility::Hidden,
        ))
        .with_children(|d| {
            d.spawn((
                Shown::DownMeter,
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4),
                    ..default()
                },
            ))
            .with_children(|m| {
                m.spawn((Txt::DownNum, text(font, "", 50.0, 800, TEXT)));
                m.spawn((Txt::DownLabel, label(font, "", dim)));
                bar(m, px(190), 3.0, Fill::Down, DANGER);
            });
            d.spawn((
                Txt::DownBig,
                text(font, "", 24.0, 800, DANGER),
                LetterSpacing::Px(1.5),
                Node {
                    margin: UiRect::top(px(14)),
                    ..default()
                },
            ));
            d.spawn((
                Txt::DownSub,
                text(font, "", 12.0, 500, TEXT.with_alpha(0.85)),
            ));
        });

    // The revive prompt.
    commands
        .spawn((layer(percent(62)), HelpRoot))
        .with_children(|h| {
            h.spawn((
                Shown::Help,
                panel(GOOD),
                Node {
                    border: UiRect::left(px(2)),
                    padding: UiRect::new(px(9), px(14), px(7), px(7)),
                    align_items: AlignItems::Center,
                    column_gap: px(11),
                    ..default()
                },
                Visibility::Hidden,
            ))
            .with_children(|p| {
                p.spawn((
                    Node {
                        width: px(28),
                        height: px(28),
                        border: UiRect::all(px(2)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor::all(TEXT),
                ))
                .with_child(text(font, "E", 13.0, 800, TEXT));
                p.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(3),
                    ..default()
                })
                .with_children(|c| {
                    c.spawn((Txt::HelpTitle, text(font, "", 13.0, 700, TEXT)));
                    c.spawn((Txt::HelpSub, label(font, "", dim)));
                    bar(c, px(150), 2.0, Fill::Help, GOOD);
                });
            });
        });

    // The end of a run.
    commands
        .spawn((layer(percent(19)), Shown::Over, Visibility::Hidden))
        .with_children(|o| {
            o.spawn((
                panel(DANGER),
                Node {
                    border: UiRect::bottom(px(2)),
                    padding: UiRect::new(px(30), px(30), px(20), px(16)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    min_width: px(430),
                    ..default()
                },
            ))
            .with_children(|p| {
                p.spawn(label(font, "EVERYONE IS DOWN", DANGER));
                p.spawn((
                    text(font, "THE KEEP HAS FALLEN", 30.0, 800, TEXT),
                    LetterSpacing::Px(1.0),
                    Node {
                        margin: UiRect::new(px(0), px(0), px(4), px(16)),
                        ..default()
                    },
                ));
                p.spawn(Node {
                    width: percent(100),
                    justify_content: JustifyContent::SpaceAround,
                    margin: UiRect::bottom(px(16)),
                    ..default()
                })
                .with_children(|stats| {
                    for (i, name) in ["WAVE", "ZOMBIES", "YOUR KILLS", "CARDS"]
                        .iter()
                        .enumerate()
                    {
                        stats
                            .spawn(Node {
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|s| {
                                s.spawn((Txt::OverStat(i), text(font, "", 26.0, 800, TEXT)));
                                s.spawn(label(font, name, dim));
                            });
                    }
                });
                p.spawn(Node {
                    width: percent(100),
                    align_items: AlignItems::Center,
                    column_gap: px(10),
                    ..default()
                })
                .with_children(|foot| {
                    foot.spawn(label(font, "NEW RUN", dim));
                    foot.spawn(Node {
                        flex_grow: 1.0,
                        ..default()
                    })
                    .with_children(|grow| bar(grow, percent(100), 2.0, Fill::Over, ACCENT));
                    foot.spawn((Txt::OverSecs, text(font, "", 12.0, 700, TEXT)));
                });
            });
        });
}

/// What the overlays show this frame.
#[derive(Default)]
struct View {
    texts: Vec<(Txt, String, Color)>,
    fills: Vec<(Fill, f32, Color)>,
    shown: Vec<Shown>,
    edges: Vec<(usize, Color)>,
}

impl View {
    fn text(&mut self, t: Txt, s: impl Into<String>, color: Color) {
        self.texts.push((t, s.into(), color));
    }
    fn fill(&mut self, f: Fill, amount: f32, color: Color) {
        self.fills.push((f, amount.clamp(0.0, 1.0), color));
    }
    fn show(&mut self, s: Shown) {
        self.shown.push(s);
    }
}

/// When the current phase began, and the most zombies seen this wave.
#[derive(Default)]
struct Seen {
    wave: u16,
    phase: Option<Phase>,
    since: f32,
    total: u16,
}

/// `name`, cut to `most` characters with an ellipsis if it's longer.
fn short(name: &str, most: usize) -> String {
    if name.chars().count() <= most {
        name.to_string()
    } else {
        let cut: String = name.chars().take(most - 1).collect();
        format!("{cut}…")
    }
}

fn plural(n: u16, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

fn view(me: &Me, now: f32, seen: &mut Seen) -> View {
    let mut v = View::default();
    let Some(run) = &me.run else {
        *seen = Seen::default();
        return v;
    };
    if seen.phase != Some(run.phase) || seen.wave != run.wave {
        *seen = Seen {
            wave: run.wave,
            phase: Some(run.phase),
            since: now,
            total: 0,
        };
    }
    seen.total = seen.total.max(run.left);
    let dim = TEXT.with_alpha(0.62);
    let secs = run.secs as f32;

    // The tracker.
    match run.phase {
        Phase::Wave => {
            v.show(Shown::Tracker);
            v.text(Txt::TrackLabel, "WAVE", dim);
            v.text(Txt::TrackBig, run.wave.to_string(), TEXT);
            v.text(Txt::TrackSide, "ZOMBIES", dim);
            v.text(
                Txt::TrackCount,
                format!("{} / {}", run.left, seen.total),
                TEXT,
            );
            v.fill(
                Fill::Track,
                run.left as f32 / seen.total.max(1) as f32,
                ACCENT,
            );
        }
        Phase::Breather => {
            v.show(Shown::Tracker);
            let (top, big, of) = if run.wave == 0 {
                ("SURVIVAL".into(), "GET READY", SURVIVAL_FIRST_BREATHER_SECS)
            } else {
                (
                    format!("WAVE {} CLEARED", run.wave),
                    "BREATHER",
                    super::breather_secs(run.wave),
                )
            };
            v.text(Txt::TrackLabel, top, dim);
            v.text(Txt::TrackBig, big, TEXT);
            v.text(Txt::TrackSide, "NEXT WAVE", dim);
            v.text(Txt::TrackCount, format!("{}s", run.secs), TEXT);
            v.fill(Fill::Track, secs / of, ACCENT);
        }
        Phase::Over => {}
    }
    if run.phase != Phase::Over {
        let b = &me.build;
        for (i, ammo) in b.ammo.iter().take(2).enumerate() {
            v.show(Shown::Chip(i));
            v.text(Txt::Chip(i), format!("{ammo:?}").to_uppercase(), TEXT);
        }
        if let Some(combo) = b.combo() {
            v.show(Shown::Chip(2));
            v.text(Txt::Chip(2), combo.name().to_uppercase(), GOLD);
        }
    }

    // The banner, fading in and out.
    let t = now - seen.since;
    if run.phase == Phase::Wave && t < CALL_SECS {
        let a = (t / 0.15).min(1.0) * ((CALL_SECS - t) / 0.5).min(1.0);
        v.show(Shown::Banner);
        let open = run.cracks.count_ones() as u16;
        let kick = match special_name(run.special) {
            Some(name) => format!("SPECIAL WAVE · {}", name.to_uppercase()),
            None => plural(open, "BREACH OPEN", "BREACHES OPEN"),
        };
        v.text(Txt::BannerKick, kick, DANGER.with_alpha(a));
        v.text(
            Txt::BannerBig,
            format!("WAVE {}", run.wave),
            TEXT.with_alpha(a),
        );
        let zombies = plural(seen.total, "zombie", "zombies");
        let sub = match run.special {
            RUSH => format!("{zombies}, every one a runner"),
            BRUTES => format!("{zombies}, brutes among them"),
            BLACKOUT => format!("{zombies} in the dark"),
            _ => zombies,
        };
        v.text(Txt::BannerSub, sub, TEXT.with_alpha(0.85 * a));
    }

    // Teammates.
    if run.phase != Phase::Over {
        for (i, mate) in me.team.iter().take(MATES).enumerate() {
            v.show(Shown::Mate(i));
            let (status, tone, fill, edge) = match (mate.bleed, mate.out) {
                (Some(b), _) => (
                    format!("DOWN · {b}s"),
                    DANGER,
                    (b as f32 / SURVIVAL_BLEED_SECS, DANGER),
                    DANGER,
                ),
                (None, true) => ("OUT".into(), dim, (0.0, TEXT), TRACK),
                _ => (
                    format!("{}", mate.health.round().max(0.0)),
                    TEXT,
                    (mate.health / 100.0, TEXT),
                    ACCENT,
                ),
            };
            let name_tone = if mate.bleed.is_some() { DANGER } else { TEXT };
            v.text(Txt::MateName(i), short(&mate.name, 14), name_tone);
            v.text(Txt::MateStatus(i), status, tone);
            v.fill(Fill::Mate(i), fill.0, fill.1);
            v.edges.push((i, edge));
        }
    }

    // Down, or bled out.
    if run.phase != Phase::Over {
        if let Some(f) = me.fallen {
            v.show(Shown::Veil);
            v.show(Shown::Down);
            v.show(Shown::DownMeter);
            v.text(Txt::DownBig, "YOU'RE DOWN", DANGER);
            if f.revive > 0 {
                v.text(Txt::DownNum, format!("{}%", f.revive), GOOD);
                v.text(Txt::DownLabel, "BEING REVIVED", dim);
                v.fill(Fill::Down, f.revive as f32 / 100.0, GOOD);
                v.text(Txt::DownSub, "Hold on", TEXT);
            } else {
                v.text(Txt::DownNum, f.bleed.to_string(), TEXT);
                v.text(Txt::DownLabel, "BLEEDING OUT", dim);
                v.fill(Fill::Down, f.bleed as f32 / SURVIVAL_BLEED_SECS, DANGER);
                v.text(
                    Txt::DownSub,
                    "A teammate can revive you · or wait for the next breather",
                    TEXT,
                );
            }
        } else if me.out {
            v.show(Shown::Down);
            v.text(Txt::DownBig, "YOU BLED OUT", DANGER);
            v.text(Txt::DownSub, "Back at the next breather", TEXT);
        }
    }

    // Reviving someone.
    if let Some((name, revive)) = &me.helping {
        v.show(Shown::Help);
        let title = if me.holding { "REVIVING" } else { "REVIVE" };
        v.text(
            Txt::HelpTitle,
            format!("{title} {}", short(name, 16).to_uppercase()),
            TEXT,
        );
        let sub = if me.holding { "KEEP HOLDING" } else { "HOLD E" };
        v.text(Txt::HelpSub, sub, dim);
        v.fill(Fill::Help, *revive as f32 / 100.0, GOOD);
    }

    // The end of a run.
    if run.phase == Phase::Over {
        v.show(Shown::Dim);
        v.show(Shown::Over);
        let stats = [
            run.wave as u32,
            me.team_kills,
            me.kills,
            me.cards.len() as u32,
        ];
        for (i, n) in stats.iter().enumerate() {
            v.text(Txt::OverStat(i), n.to_string(), TEXT);
        }
        v.text(Txt::OverSecs, format!("{}s", run.secs), TEXT);
        v.fill(Fill::Over, secs / SURVIVAL_OVER_SECS, ACCENT);
    }
    v
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update(
    time: Res<Time>,
    me: Res<Me>,
    mut seen: Local<Seen>,
    mut texts: Query<(&Txt, &mut Text, &mut TextColor)>,
    mut fills: Query<(&Fill, &mut Node, &mut BackgroundColor), Without<Txt>>,
    mut shown: Query<(&Shown, &mut Visibility)>,
    mut edges: Query<(&Edge, &mut BorderColor)>,
    mut down: Single<
        &mut Node,
        (
            With<DownRoot>,
            Without<Fill>,
            Without<Txt>,
            Without<HelpRoot>,
        ),
    >,
    mut help: Single<
        &mut Node,
        (
            With<HelpRoot>,
            Without<Fill>,
            Without<Txt>,
            Without<DownRoot>,
        ),
    >,
) {
    let v = view(&me, time.elapsed_secs(), &mut seen);
    for (t, mut text, mut color) in &mut texts {
        let (s, c) = v
            .texts
            .iter()
            .find(|(x, ..)| x == t)
            .map_or(("", TEXT), |(_, s, c)| (s.as_str(), *c));
        if text.0 != s {
            text.0 = s.to_string();
        }
        color.set_if_neq(TextColor(c));
    }
    for (f, mut node, mut bg) in &mut fills {
        let (amount, c) = v
            .fills
            .iter()
            .find(|(x, ..)| x == f)
            .map_or((0.0, TEXT), |(_, a, c)| (*a, *c));
        let width = percent(amount * 100.0);
        if node.width != width {
            node.width = width;
        }
        bg.set_if_neq(BackgroundColor(c));
    }
    for (s, mut vis) in &mut shown {
        vis.set_if_neq(if v.shown.contains(s) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (e, mut border) in &mut edges {
        if let Some((_, c)) = v.edges.iter().find(|(i, _)| *i == e.0) {
            let want = BorderColor::all(*c);
            if *border != want {
                *border = want;
            }
        }
    }
    // While the cards are up they hold the middle of the screen: being down
    // and the revive prompt move below them.
    let choosing = me
        .run
        .as_ref()
        .is_some_and(|r| r.phase == Phase::Breather && !me.offer.is_empty());
    let (d, h) = if choosing {
        (percent(76), percent(88))
    } else {
        (percent(38), percent(62))
    };
    if down.top != d {
        down.top = d;
    }
    if help.top != h {
        help.top = h;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_are_cut() {
        assert_eq!(short("bot1", 14), "bot1");
        assert_eq!(short("survival_coop_client", 14), "survival_coop…");
        assert_eq!(short("survival_coop_client", 14).chars().count(), 14);
    }
}
