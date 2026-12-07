//! Console commands for trying survival out and for test scripts: take a
//! card, set a zombie loose, skip a breather, clear a wave. They work on the
//! host or offline, on the host's own player.

use bevy::prelude::*;

use super::{
    RunClock, draft,
    loadout::Vigor,
    zombies::{Born, FixedWave, Mind, Spawner, Still, Zombie, spawn_zombie},
};
use crate::server::noise::{Noise, NoiseKind};
use crate::{
    console::{ConsoleAppExt, ConsoleCommand, Print},
    net::{Health, Kit, Player, Pose, WeaponMods},
    survival::{
        cards::{Build, CARDS, Effect, find},
        perks,
        protocol::{
            BLOATER, BRUTE, CRAWLER, LEAPER, Offer, Phase, RUNNER, Survival, Upgrades, WALKER,
        },
    },
};

pub(super) fn plugin(app: &mut App) {
    app.console_command(
        "give_card",
        "<card>",
        "survival: take a card at once (host)",
    )
    .console_command(
        "zombie",
        "<walker|runner|brute|crawler|bloater|leaper> [x z [y]] [body <n>] [perk <name>]... [calm] [still]",
        "survival: a zombie now, going for the nearest player (host); y drops it from a height, body picks which of its kind's bodies (0-7, else one at random), perk gives it a perk (keen_ears, frenzy, regrowth, armored, virulent, volatile, thick_skull, rise_again; repeat for more), calm makes it head for the keep and go by what it sees and hears instead, still makes it stand where it is and never swing (for tests). It walks straight, at its kind's pace, unlike the weaving horde",
    )
    .console_command(
        "wave",
        "<n>",
        "survival: clear the field and go straight to wave n, its perks and all (host)",
    )
    .console_command(
        "wave_size",
        "<n|off> [steady]",
        "survival: every wave from the next brings n zombies, whoever is playing (host); off for the usual. steady: they walk straight, at their kind's pace, and come through 1.1 s apart, for scripts that shoot them down their way",
    )
    .console_command(
        "show_nav",
        "",
        "survival: draw where zombies can walk near you and where each is heading (host)",
    )
    .console_command(
        "noise",
        "<x> <z> [radius]",
        "survival: a loud noise there now, for zombies to hear (host); radius in meters, 30 if not given",
    )
    .console_command("next_wave", "", "survival: end the breather now (host)")
    .console_command(
        "offer",
        "<card>, <card>[, <card>]",
        "survival: offer these cards now (host)",
    )
    .console_command(
        "end_wave",
        "",
        "survival: clear the wave's zombies now (host)",
    );
}

/// `give_card <name>`: the host takes a card now (for trying things out, and
/// for test scripts).
pub fn give_card(
    mut cmds: MessageReader<ConsoleCommand>,
    mut players: Query<(
        &Player,
        &Build,
        &mut Upgrades,
        &mut Kit,
        &mut Health,
        &WeaponMods,
        &Vigor,
    )>,
    mut print: MessageWriter<Print>,
) {
    for cmd in cmds.read() {
        if cmd.name != "give_card" {
            continue;
        }
        let name = cmd.args.join(" ");
        let Some(id) = find(&name) else {
            print.write(Print::error(format!("no card called '{name}'")));
            continue;
        };
        // The host's own player.
        let Some((_, build, mut upgrades, mut kit, mut health, mods, vigor)) =
            players.iter_mut().find(|p| p.0.owner == 0)
        else {
            print.write(Print::error("give_card works in survival, on the host"));
            continue;
        };
        let card = &CARDS[id as usize];
        let refill = matches!(card.effect, Effect::Supplies | Effect::Patch);
        if !refill && !build.eligible(card) {
            print.write(Print::error(format!("{} can't be taken yet", card.name)));
            continue;
        }
        draft::take(id, &mut upgrades, &mut kit, &mut health, mods, vigor);
        print.write(Print(format!("took {}", card.name)));
    }
}

/// `zombie` and `next_wave`, for trying things out and for test scripts.
pub fn test_commands(
    mut cmds: MessageReader<ConsoleCommand>,
    mut runs: Query<(&mut Survival, &mut RunClock)>,
    hosts: Query<(&Player, &Pose)>,
    zombies: Query<Entity, With<Zombie>>,
    mut offers: Query<(&Player, &mut Offer)>,
    mut spawner: ResMut<Spawner>,
    mut print: MessageWriter<Print>,
    mut noise: MessageWriter<Noise>,
    mut show_nav: ResMut<super::nav::ShowNav>,
    mut fixed: ResMut<FixedWave>,
    mut risers: ResMut<super::perks::Risers>,
    mut commands: Commands,
) {
    for cmd in cmds.read() {
        match cmd.name.as_str() {
            "offer" => {
                let names = cmd.args.join(" ");
                let ids: Option<Vec<u8>> = names.split(',').map(|n| find(n.trim())).collect();
                match (ids, offers.iter_mut().find(|o| o.0.owner == 0)) {
                    (Some(ids), Some((_, mut offer))) if !ids.is_empty() && ids.len() <= 3 => {
                        offer.0 = ids;
                    }
                    (None, _) => {
                        print.write(Print::error(format!("no such card in '{names}'")));
                    }
                    _ => {
                        print.write(Print::error("offer one to three cards, on the host"));
                    }
                }
            }
            "show_nav" => show_nav.0 = !show_nav.0,
            "wave_size" => match cmd.args.first().map(String::as_str) {
                Some("off") => *fixed = FixedWave::default(),
                Some(n) => match n.parse::<u16>() {
                    Ok(n) if n > 0 => {
                        fixed.size = Some(n);
                        fixed.steady = cmd.args.iter().any(|a| a == "steady");
                    }
                    _ => {
                        print.write(Print::error("wave_size needs a number above 0, or off"));
                    }
                },
                None => {
                    print.write(Print::error("wave_size needs a number, or off"));
                }
            },
            "noise" => {
                let num = |i: usize| cmd.args.get(i).and_then(|a| a.parse::<f32>().ok());
                match (num(0), num(1)) {
                    (Some(x), Some(z)) => {
                        noise.write(Noise {
                            at: Vec3::new(x, 0.1, z),
                            radius: num(2).unwrap_or(30.0),
                            from: None,
                            kind: NoiseKind::Blast,
                        });
                    }
                    _ => {
                        print.write(Print::error("noise needs x z"));
                    }
                }
            }
            "wave" => {
                let Some(n) = cmd
                    .arg(0)
                    .and_then(|n| n.parse::<u16>().ok())
                    .filter(|n| *n > 0)
                else {
                    print.write(Print::error("wave needs a number from 1"));
                    continue;
                };
                let Ok((mut run, mut clock)) = runs.single_mut() else {
                    print.write(Print::error("wave works in survival"));
                    continue;
                };
                spawner.queue.clear();
                risers.0.clear();
                for entity in &zombies {
                    commands.entity(entity).despawn();
                }
                // A breather that's over: the next frame begins wave n.
                run.wave = n - 1;
                run.phase = Phase::Breather;
                clock.0 = 0.0;
            }
            "end_wave" => {
                spawner.queue.clear();
                risers.0.clear();
                for entity in &zombies {
                    commands.entity(entity).despawn();
                }
            }
            "next_wave" => match runs.single_mut() {
                Ok((run, mut clock)) if run.phase == Phase::Breather => {
                    clock.0 = 0.0;
                }
                _ => {
                    print.write(Print::error("next_wave works during a breather"));
                }
            },
            "zombie" => {
                let id = match cmd.args.first().map(String::as_str) {
                    Some("walker") | None => WALKER,
                    Some("runner") => RUNNER,
                    Some("brute") => BRUTE,
                    Some("crawler") => CRAWLER,
                    Some("bloater") => BLOATER,
                    Some("leaper") => LEAPER,
                    Some(other) => {
                        print.write(Print::error(format!("no zombie called '{other}'")));
                        continue;
                    }
                };
                let at = match (
                    cmd.args.get(1).and_then(|a| a.parse::<f32>().ok()),
                    cmd.args.get(2).and_then(|a| a.parse::<f32>().ok()),
                ) {
                    (Some(x), Some(z)) => Vec3::new(
                        x,
                        cmd.args
                            .get(3)
                            .and_then(|a| a.parse::<f32>().ok())
                            .unwrap_or(0.9),
                        z,
                    ),
                    _ => {
                        // 6 m in front of the host.
                        let Some((_, pose)) = hosts.iter().find(|h| h.0.owner == 0) else {
                            print.write(Print::error("zombie needs x z here"));
                            continue;
                        };
                        let ahead = Quat::from_rotation_y(pose.yaw) * Vec3::NEG_Z;
                        (pose.pos + ahead * 6.0).with_y(0.9)
                    }
                };
                let wave = runs.single().map_or(1, |r| r.0.wave.max(1));
                let yaw = at.x.atan2(at.z);
                let body = cmd
                    .args
                    .iter()
                    .position(|a| a == "body")
                    .and_then(|i| cmd.args.get(i + 1))
                    .and_then(|n| n.parse::<u8>().ok())
                    .unwrap_or_else(|| rand::Rng::random(&mut rand::rng()));
                // Calm: like one through a crack. Else straight for the
                // nearest player.
                let mind = if cmd.args.iter().any(|a| a == "calm") {
                    Mind::Advance
                } else {
                    Mind::Frenzy
                };
                let mut set = 0u8;
                let mut bad = None;
                for (i, a) in cmd.args.iter().enumerate() {
                    if a != "perk" {
                        continue;
                    }
                    match cmd.args.get(i + 1).and_then(|n| perks::find(n)) {
                        Some(p) => set |= perks::bit(p),
                        None => bad = Some(cmd.args.get(i + 1).cloned().unwrap_or_default()),
                    }
                }
                if let Some(bad) = bad {
                    print.write(Print::error(format!("no zombie perk called '{bad}'")));
                    continue;
                }
                let zombie = spawn_zombie(
                    &mut commands,
                    Born {
                        mind,
                        yaw,
                        variant: body,
                        steady: true,
                        perks: set,
                        ..Born::new(id, wave, 0, at)
                    },
                );
                if cmd.args.iter().any(|a| a == "still") {
                    commands.entity(zombie).insert(Still);
                }
            }
            _ => {}
        }
    }
}
