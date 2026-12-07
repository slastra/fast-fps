//! Icons for the cards that aren't guns (guns use the HUD's own portraits):
//! each perk, ammo, the Twin Belt and the refills; and for the zombie perks
//! (`perks.rs`), on the card that announces one. They come from
//! game-icons.net (CC BY 3.0, by the authors named in `art/icons.txt`),
//! rendered white by `scripts/card-icons.sh` into `assets/icons/`, and built
//! into the program like the font, so the card can tint them.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::{
    cards::{Ammo, CARDS, Card},
    perks::PERKS,
};

/// An icon's file, by its card's name made lower case with dashes
/// (`Quick Hands` is `quick-hands.png`).
macro_rules! icon {
    ($slug:literal) => {
        (
            $slug,
            include_bytes!(concat!("../../assets/icons/", $slug, ".png")).as_slice(),
        )
    };
}

const ICONS: [(&str, &[u8]); 31] = [
    icon!("juggernaut"),
    icon!("quick-hands"),
    icon!("deadeye"),
    icon!("second-wind"),
    icon!("scavenger"),
    icon!("medic"),
    icon!("rally"),
    icon!("barricade"),
    icon!("butcher"),
    icon!("cluster"),
    icon!("last-stand"),
    icon!("bandolier"),
    icon!("fleet-foot"),
    icon!("incendiary"),
    icon!("frost"),
    icon!("shock"),
    icon!("piercing"),
    icon!("explosive-tip"),
    icon!("leech"),
    icon!("twin-belt"),
    icon!("supplies"),
    icon!("patch-up"),
    icon!("antibodies"),
    icon!("keen-ears"),
    icon!("frenzy"),
    icon!("regrowth"),
    icon!("armored"),
    icon!("virulent"),
    icon!("volatile"),
    icon!("thick-skull"),
    icon!("rise-again"),
];

/// Each card's icon, by card id; `None` for guns and their levels.
#[derive(Resource)]
pub struct CardArt(Vec<Option<Handle<Image>>>);

impl CardArt {
    pub fn icon(&self, card: &Card) -> Option<Handle<Image>> {
        let id = CARDS.iter().position(|c| c.name == card.name)?;
        self.0.get(id).cloned().flatten()
    }
}

/// Each zombie perk's icon, by perk id.
#[derive(Resource)]
pub struct PerkArt(pub Vec<Option<Handle<Image>>>);

/// A card's name as its icon's file is named.
fn slug(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(PreStartup, load_icons);
}

fn load_icons(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut loaded: Vec<(&str, Handle<Image>)> = Vec::new();
    for (name, bytes) in ICONS {
        match decode(bytes) {
            Ok(image) => loaded.push((name, images.add(image))),
            Err(e) => error!("card icon {name}: {e}"),
        }
    }
    let find = |name: &str| {
        let slug = slug(name);
        loaded
            .iter()
            .find(|(name, _)| *name == slug)
            .map(|(_, handle)| handle.clone())
    };
    let icons = CARDS.iter().map(|card| find(card.name)).collect();
    commands.insert_resource(CardArt(icons));
    let perks = PERKS.iter().map(|perk| find(perk.name)).collect();
    commands.insert_resource(PerkArt(perks));
}

fn decode(bytes: &[u8]) -> Result<Image, image::ImageError> {
    let rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba.into_raw(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    ))
}

/// The color of an ammo type, for its icon.
pub fn tint(ammo: Ammo) -> Color {
    match ammo {
        Ammo::Incendiary => Color::srgb(1.0, 0.55, 0.22),
        Ammo::Frost => Color::srgb(0.56, 0.83, 1.0),
        Ammo::Shock => Color::srgb(1.0, 0.88, 0.29),
        Ammo::Piercing => Color::srgb(0.85, 0.86, 0.9),
        Ammo::Explosive => Color::srgb(1.0, 0.42, 0.3),
        Ammo::Leech => Color::srgb(0.95, 0.3, 0.36),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::cards::Effect;

    #[test]
    fn every_card_but_guns_has_an_icon() {
        for card in CARDS {
            let gun = matches!(card.effect, Effect::Unlock(_) | Effect::Level(..));
            let has = ICONS.iter().any(|(name, _)| *name == slug(card.name));
            assert_eq!(has, !gun, "{}", card.name);
        }
        for perk in PERKS {
            let has = ICONS.iter().any(|(name, _)| *name == slug(perk.name));
            assert!(has, "{}", perk.name);
        }
        for (name, bytes) in ICONS {
            assert!(decode(bytes).is_ok(), "{name}");
        }
    }
}
