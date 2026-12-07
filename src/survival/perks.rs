//! Zombie perks: what each one does, how it shows on a zombie, and how to
//! beat it. The server decides who has which (`server/survival/perks.rs`)
//! and puts a [`Perks`](super::protocol::Perks) bitset on each zombie; the
//! client marks the zombie for each (`marks.rs`) and announces a perk when
//! it joins the run's pool (`hud.rs`).
//!
//! A perk's bit is its place in [`PERKS`]: append, never insert, or every
//! machine on an older build reads them wrong.

/// How hard a perk makes a zombie, which decides when it can join a run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tier {
    Easy,
    Middle,
    Hard,
}

/// One perk, as the HUD tells it.
pub struct PerkInfo {
    pub name: &'static str,
    pub tier: Tier,
    /// What it does.
    pub does: &'static str,
    /// How to spot it on a zombie.
    pub mark: &'static str,
    /// How to beat it.
    pub counter: &'static str,
}

pub const KEEN_EARS: u8 = 0;
pub const FRENZY: u8 = 1;
pub const REGROWTH: u8 = 2;
pub const ARMORED: u8 = 3;
pub const VIRULENT: u8 = 4;
pub const VOLATILE: u8 = 5;
pub const THICK_SKULL: u8 = 6;
pub const RISE_AGAIN: u8 = 7;

pub const PERKS: [PerkInfo; 8] = [
    PerkInfo {
        name: "Keen Ears",
        tier: Tier::Easy,
        does: "Hears you from half as far again",
        mark: "Glowing ears",
        counter: "Shoot less, knife more",
    },
    PerkInfo {
        name: "Frenzy",
        tier: Tier::Easy,
        does: "Swings a third faster when hurt",
        mark: "Red hands",
        counter: "Finish what you start",
    },
    PerkInfo {
        name: "Regrowth",
        tier: Tier::Easy,
        does: "Heals when left alone",
        mark: "Green glow on the chest",
        counter: "Keep the pressure on, or burn it",
    },
    PerkInfo {
        name: "Armored",
        tier: Tier::Middle,
        does: "Never staggers, shoves or slows",
        mark: "Plates on the shoulders",
        counter: "Freeze it solid, or keep your distance",
    },
    PerkInfo {
        name: "Virulent",
        tier: Tier::Middle,
        does: "Each bite counts twice",
        mark: "Sickly green mouth",
        counter: "Don't let it touch you",
    },
    PerkInfo {
        name: "Volatile",
        tier: Tier::Middle,
        does: "Bursts into gas when it dies",
        mark: "Yellow blisters",
        counter: "Kill it at range",
    },
    PerkInfo {
        name: "Thick Skull",
        tier: Tier::Hard,
        does: "Body shots do half damage",
        mark: "A plate on the head",
        counter: "Aim for the head anyway",
    },
    PerkInfo {
        name: "Rise Again",
        tier: Tier::Hard,
        does: "Gets up once after dying",
        mark: "Purple eyes",
        counter: "Headshots or fire keep it down",
    },
];

/// A perk's bit in a [`Perks`](super::protocol::Perks) set.
pub const fn bit(perk: u8) -> u8 {
    1 << perk
}

/// Whether `set` has `perk`.
pub fn has(set: u8, perk: u8) -> bool {
    set & bit(perk) != 0
}

/// The perk with this name, in any case, with spaces or underscores
/// (`thick_skull`, `Thick Skull`).
pub fn find(name: &str) -> Option<u8> {
    let want = name.to_lowercase().replace('_', " ");
    PERKS
        .iter()
        .position(|p| p.name.to_lowercase() == want)
        .map(|i| i as u8)
}

/// A perk's name as one word for probe values and commands: `thick_skull`.
pub fn key(perk: u8) -> String {
    PERKS[perk as usize].name.to_lowercase().replace(' ', "_")
}

/// Two perks or more: an elite, bigger and brighter-eyed, and it always
/// drops ammo.
pub fn elite(set: u8) -> bool {
    set.count_ones() >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perks_are_found_by_name() {
        assert_eq!(find("thick_skull"), Some(THICK_SKULL));
        assert_eq!(find("Rise Again"), Some(RISE_AGAIN));
        assert_eq!(find("nope"), None);
        assert_eq!(key(KEEN_EARS), "keen_ears");
        for i in 0..PERKS.len() as u8 {
            assert_eq!(find(&key(i)), Some(i));
        }
        assert!(elite(bit(FRENZY) | bit(ARMORED)));
        assert!(!elite(bit(FRENZY)));
    }
}
