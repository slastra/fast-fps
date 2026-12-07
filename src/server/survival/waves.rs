//! The run's clock: breathers and waves, how big each wave is, which
//! cracks are open, and when the run is over. [`step`] is a plain function
//! of the state, so it's unit tested without the game.

use crate::{
    config::{
        SURVIVAL_EXTRA_PLAYER, SURVIVAL_FIRST_BREATHER_SECS, SURVIVAL_OVER_SECS,
        SURVIVAL_SPECIAL_EVERY, SURVIVAL_SPECIAL_FROM, SURVIVAL_WAVE_GROWTH, SURVIVAL_WAVE_START,
    },
    survival::{
        breather_secs,
        protocol::{BLACKOUT, BRUTES, NORMAL, Phase, RUSH, Survival},
    },
};

/// What's special about wave `n`: from `SURVIVAL_SPECIAL_FROM`, every
/// `SURVIVAL_SPECIAL_EVERY` waves, a rush, then brutes, then a blackout,
/// round again.
pub fn special(n: u16) -> u8 {
    if n < SURVIVAL_SPECIAL_FROM
        || !(n - SURVIVAL_SPECIAL_FROM).is_multiple_of(SURVIVAL_SPECIAL_EVERY)
    {
        return NORMAL;
    }
    [RUSH, BRUTES, BLACKOUT][((n - SURVIVAL_SPECIAL_FROM) / SURVIVAL_SPECIAL_EVERY) as usize % 3]
}

/// How many zombies wave `n` (from 1) brings against one player.
pub fn wave_size(n: u16) -> u16 {
    SURVIVAL_WAVE_START + SURVIVAL_WAVE_GROWTH * n.saturating_sub(1)
}

/// How many zombies wave `n` brings against `players` (at least one).
pub fn horde(n: u16, players: usize) -> u16 {
    let extra = players.saturating_sub(1) as f32 * SURVIVAL_EXTRA_PLAYER;
    (f32::from(wave_size(n)) * (1.0 + extra)).round() as u16
}

/// How many cracks are open during wave `n`: 1, then 2, then one more
/// every second wave, up to `total`.
pub fn cracks_open(n: u16, total: usize) -> usize {
    let open = match n {
        0 | 1 => 1,
        2 => 2,
        n => 2 + (n as usize - 2) / 2,
    };
    open.min(total)
}

/// What [`step`] asks the rest of survival to do.
#[derive(Debug, PartialEq)]
pub enum Cue {
    /// A breather began: offer cards, top up ammo, bring back the fallen.
    Breather,
    /// Wave `n` began: queue its zombies.
    Wave(u16),
    /// Everyone is down: the run is over.
    Over,
    /// The run starts again from the beginning.
    Restart,
}

/// What [`step`] needs to know about the game this frame.
pub struct Seen {
    /// Zombies alive or still queued at the cracks.
    pub zombies: u16,
    /// Every player is down or out (and there is at least one player).
    pub all_down: bool,
}

/// A fresh run: a short first breather, then wave 1.
pub fn new_run() -> Survival {
    Survival {
        phase: Phase::Breather,
        wave: 0,
        secs: SURVIVAL_FIRST_BREATHER_SECS as u8,
        left: 0,
        cracks: 0,
        perks: 0,
        special: NORMAL,
    }
}

/// Advance the run by `dt` seconds. `clock` holds the seconds left in a
/// breather or the end screen (the replicated `secs` is its whole seconds).
pub fn step(run: &mut Survival, clock: &mut f32, dt: f32, seen: &Seen) -> Option<Cue> {
    match run.phase {
        Phase::Breather => {
            *clock -= dt;
            run.secs = clock.max(0.0).ceil() as u8;
            if *clock <= 0.0 {
                run.wave += 1;
                run.phase = Phase::Wave;
                run.special = special(run.wave);
                run.left = wave_size(run.wave);
                return Some(Cue::Wave(run.wave));
            }
        }
        Phase::Wave => {
            run.left = seen.zombies;
            if seen.all_down {
                run.phase = Phase::Over;
                *clock = SURVIVAL_OVER_SECS;
                run.secs = SURVIVAL_OVER_SECS as u8;
                return Some(Cue::Over);
            }
            if seen.zombies == 0 {
                run.phase = Phase::Breather;
                run.special = NORMAL;
                *clock = breather_secs(run.wave);
                run.secs = *clock as u8;
                return Some(Cue::Breather);
            }
        }
        Phase::Over => {
            *clock -= dt;
            run.secs = clock.max(0.0).ceil() as u8;
            if *clock <= 0.0 {
                *run = new_run();
                *clock = SURVIVAL_FIRST_BREATHER_SECS;
                return Some(Cue::Restart);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(zombies: u16, all_down: bool) -> Seen {
        Seen { zombies, all_down }
    }

    #[test]
    fn waves_grow() {
        assert_eq!(wave_size(1), 9);
        assert_eq!(wave_size(2), 15);
        assert_eq!(wave_size(10), 63);
        // Sized for one player; each more adds 60%.
        assert_eq!(horde(1, 0), 9);
        assert_eq!(horde(1, 1), 9);
        assert_eq!(horde(1, 3), 20);
        assert_eq!(horde(10, 2), 101);
    }

    #[test]
    fn special_waves_come_round_in_turn() {
        let specials: Vec<(u16, u8)> = (1..=25)
            .map(|n| (n, special(n)))
            .filter(|s| s.1 != NORMAL)
            .collect();
        assert_eq!(
            specials,
            [(8, RUSH), (13, BRUTES), (18, BLACKOUT), (23, RUSH)]
        );
    }

    #[test]
    fn late_breathers_are_shorter() {
        let mut run = new_run();
        let mut clock = 0.0;
        run.wave = 11;
        run.phase = Phase::Wave;
        assert_eq!(
            step(&mut run, &mut clock, 0.1, &seen(0, false)),
            Some(Cue::Breather)
        );
        assert_eq!(clock, crate::config::SURVIVAL_LATE_BREATHER_SECS);
        // A breather never lands on a special wave, so its name goes.
        assert_eq!(run.special, NORMAL);
    }

    #[test]
    fn cracks_open_up_over_the_waves() {
        let opened: Vec<usize> = (1..=30).map(|n| cracks_open(n, 12)).collect();
        assert_eq!(&opened[..6], &[1, 2, 2, 3, 3, 4]);
        assert!(opened.windows(2).all(|w| w[1] >= w[0]));
        assert_eq!(*opened.last().unwrap(), 12);
    }

    #[test]
    fn a_run_goes_breather_wave_breather() {
        let mut run = new_run();
        let mut clock = SURVIVAL_FIRST_BREATHER_SECS;
        assert_eq!(step(&mut run, &mut clock, 1.0, &seen(0, false)), None);
        assert_eq!(run.secs, (SURVIVAL_FIRST_BREATHER_SECS - 1.0).ceil() as u8);
        let cue = step(&mut run, &mut clock, 100.0, &seen(0, false));
        assert_eq!(cue, Some(Cue::Wave(1)));
        assert_eq!(run.left, wave_size(1));
        assert_eq!(step(&mut run, &mut clock, 1.0, &seen(2, false)), None);
        assert_eq!(run.left, 2);
        assert_eq!(
            step(&mut run, &mut clock, 1.0, &seen(0, false)),
            Some(Cue::Breather)
        );
        assert_eq!(run.phase, Phase::Breather);
        assert_eq!(
            step(&mut run, &mut clock, 100.0, &seen(0, false)),
            Some(Cue::Wave(2))
        );
        assert_eq!(run.left, wave_size(2));
    }

    #[test]
    fn everyone_down_ends_the_run_and_it_starts_again() {
        let mut run = new_run();
        let mut clock = 0.0;
        step(&mut run, &mut clock, 1.0, &seen(0, false));
        assert_eq!(
            step(&mut run, &mut clock, 0.1, &seen(3, true)),
            Some(Cue::Over)
        );
        assert_eq!(run.wave, 1);
        assert_eq!(
            step(&mut run, &mut clock, 100.0, &seen(3, true)),
            Some(Cue::Restart)
        );
        assert_eq!(run.wave, 0);
        assert_eq!(run.phase, Phase::Breather);
    }
}
