//! Pulling the trigger: the accuracy cone, spray patterns, the shot itself,
//! reloading, and recoil recovery.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_ahoy::prelude::*;
use rand::{Rng, rngs::StdRng};

use super::{
    blast::Smoke,
    fx::{self, Decals, FxAssets, FxRng},
};
use crate::{
    avatar::interp::ServerClock,
    config::SHOT_RANGE,
    console::ConsoleCommand,
    net::{Fire, HitConfirm, WeaponMods},
    physics::Layer,
    player::{GameInput, LocalPlayer, ViewRig},
    render::WorldCamera,
    sound::{Sounds, play},
    weapon::{
        Class, PUNCH_SCALE, WeaponKind,
        arsenal::{Arsenal, HitMarker, ScriptedFire},
        handling::PAN,
        models,
        view_model::Muzzles,
    },
};

/// Yaw/pitch offset in degrees as a rotation (x right, y up).
fn offset(x_deg: f32, y_deg: f32) -> Quat {
    Quat::from_euler(EulerRot::YXZ, -x_deg.to_radians(), y_deg.to_radians(), 0.0)
}

/// Uniform random point in the unit disc.
fn disc(rng: &mut StdRng) -> Vec2 {
    let r = rng.random::<f32>().sqrt();
    let a = rng.random_range(0.0..std::f32::consts::TAU);
    Vec2::new(a.cos(), a.sin()) * r
}

pub fn update_accuracy(
    time: Res<Time>,
    mut arsenal: ResMut<Arsenal>,
    player: Single<(&LinearVelocity, &CharacterControllerState), With<LocalPlayer>>,
) {
    let dt = time.delta_secs();
    let (velocity, state) = *player;
    let def = arsenal.def();
    let speed = velocity.0.with_y(0.0).length();

    let mut cone = if arsenal.scoped() {
        def.scoped
    } else {
        def.stand
    };
    // An upgrade can take away the spread from moving.
    if !WeaponMods::has(arsenal.mods.steady, arsenal.current) {
        cone += def.moving * ((speed - 1.5) / 7.5).clamp(0.0, 1.0);
    }
    if state.grounded.is_none() {
        cone += def.airborne;
    }
    if state.crouching {
        cone *= def.crouch_mult;
    }
    cone += (arsenal.spray * def.per_shot).min(def.per_shot_max);

    // Accuracy is lost quickly and regained a little slower.
    let rate = if cone > arsenal.inaccuracy { 30.0 } else { 9.0 };
    arsenal.inaccuracy.smooth_nudge(&cone, rate, dt);

    arsenal.bob += dt * (4.0 + speed * 0.8);
}

pub fn fire(
    time: Res<Time>,
    input: Res<GameInput>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut arsenal: ResMut<Arsenal>,
    mut scripted: ResMut<ScriptedFire>,
    rig: Single<&GlobalTransform, With<ViewRig>>,
    camera: Single<&GlobalTransform, With<WorldCamera>>,
    (muzzles, clock): (Res<Muzzles>, Res<ServerClock>),
    spatial: SpatialQuery,
    mut shots: MessageWriter<Fire>,
    mut commands: Commands,
    fx: Res<FxAssets>,
    mut fx_rng: ResMut<FxRng>,
    mut decals: ResMut<Decals>,
    mut smoke: MessageWriter<Smoke>,
    sounds: Res<Sounds>,
) {
    let dt = time.delta_secs();
    arsenal.cooldown -= dt;
    arsenal.draw = (arsenal.draw - dt).max(0.0);
    arsenal.buffered_click -= dt;
    arsenal.since_pump += dt;

    let def = arsenal.def();
    // The knife and the grenade have their own systems (`knife`, `grenade`).
    if def.class != Class::Gun {
        return;
    }
    let clicked = input.enabled && mouse.just_pressed(MouseButton::Left);
    if clicked {
        arsenal.buffered_click = 0.15;
    }
    let scripted_shot = scripted.primary > 0;
    let held = input.enabled && mouse.pressed(MouseButton::Left);
    let kind = arsenal.current;
    let want = scripted_shot
        || if arsenal.automatic(kind) {
            held
        } else {
            arsenal.buffered_click > 0.0
        };
    // A flintlock's spark is burning down: it fires when it reaches the
    // powder, wherever you are aiming by then.
    let primed = match arsenal.priming {
        Some(left) if left > dt => {
            arsenal.priming = Some(left - dt);
            return;
        }
        Some(_) => {
            arsenal.priming = None;
            true
        }
        None => false,
    };
    if !primed {
        if !want
            || arsenal.locked
            || arsenal.reloading > 0.0
            || arsenal.draw > 0.0
            || arsenal.cooldown > 0.0
        {
            // A locked trigger forgets the click instead of firing it later.
            if arsenal.locked {
                arsenal.buffered_click = 0.0;
                scripted.primary = 0;
            }
            return;
        }
        scripted.primary = scripted.primary.saturating_sub(1);
        arsenal.buffered_click = 0.0;
        if arsenal.ammo[kind.index()] == 0 {
            if clicked || scripted_shot {
                play(&mut commands, &sounds.click, 0.5);
            }
            return;
        }
        if def.delay > 0.0 {
            arsenal.priming = Some(def.delay);
            play(&mut commands, &sounds.flint_pan, 0.5);
            // From the pan of the gun in your hands, not from your eye.
            let pan = camera.transform_point((models::model(kind).rest + PAN) * super::VM_SCALE);
            fx::pan_flash(&mut commands, &fx, pan, rig.up().as_vec3(), &mut fx_rng.0);
            return;
        }
    }
    arsenal.ammo[kind.index()] -= 1;
    arsenal.count_shot(kind);
    arsenal.cooldown = def.interval;
    arsenal.flash = 0.05;
    arsenal.since_pump = 0.0;

    // Pattern offset for this shot, then random spread per pellet.
    // A duelist who fires before the pistol is all the way up shoots low.
    // An upgrade can make a spray settle after a few shots.
    let settle = if WeaponMods::has(arsenal.mods.settle, kind) && arsenal.spray > 5.0 {
        0.35
    } else {
        1.0
    };
    let (px, py) = def.pattern_at(arsenal.spray);
    let aim = rig.rotation() * offset(px * settle, py * settle - arsenal.low_deg());
    let cone = arsenal.inaccuracy;
    let pellets = arsenal.pellets(kind);
    let mut dirs = Vec::with_capacity(pellets as usize);
    for _ in 0..pellets {
        let mut off = disc(&mut arsenal.rng) * cone;
        if pellets > 1 {
            off += disc(&mut arsenal.rng) * def.pellet_spread;
        }
        dirs.push(aim * offset(off.x, off.y) * Vec3::NEG_Z);
    }
    let origin = rig.translation();

    // Local prediction with the exact directions the server will use.
    let muzzle = camera.transform_point(muzzles.0[kind.index()]);
    let filter = SpatialQueryFilter::from_mask(Layer::World);
    for dir in &dirs {
        let end = match Dir3::new(*dir)
            .ok()
            .and_then(|d| spatial.cast_ray(origin, d, SHOT_RANGE, true, &filter))
        {
            Some(hit) => {
                let end = origin + *dir * hit.distance;
                fx::impact(
                    &mut commands,
                    &fx,
                    &mut decals,
                    end,
                    hit.normal,
                    false,
                    &mut fx_rng.0,
                );
                end
            }
            None => origin + *dir * SHOT_RANGE,
        };
        fx::tracer(&mut commands, &fx, muzzle, end, kind);
    }
    if kind == WeaponKind::Flintlock {
        // From a little way out: the view model's muzzle is right at your eye.
        let dir = aim * Vec3::NEG_Z;
        smoke.write(Smoke {
            at: origin + dir * 0.8 - Vec3::Y * 0.1,
            dir,
        });
    }
    shots.write(Fire {
        weapon: kind,
        origin,
        dirs,
        view: clock.shown.unwrap_or(-1.0),
    });

    arsenal.spray = (arsenal.spray + 1.0).min(arsenal.mag(kind) as f32);
    arsenal.since_shot = 0.0;
    if def.kick > 0.0 {
        let side = arsenal.rng.random_range(-0.3..0.3);
        arsenal.kick_punch += Vec2::new(side, 1.0) * def.kick;
    }
    play(&mut commands, &sounds.shots[kind.index()], 0.55);
}

pub fn reload(
    time: Res<Time>,
    input: Res<GameInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut arsenal: ResMut<Arsenal>,
    mut cmds: MessageReader<ConsoleCommand>,
    mut commands: Commands,
    sounds: Res<Sounds>,
) {
    let asked = cmds.read().filter(|c| c.name == "reload").count() > 0;
    let kind = arsenal.current;
    let def = kind.def();
    if def.class != Class::Gun {
        return;
    }
    let mag = arsenal.mag(kind);
    // In a mode that counts ammo, a magazine holds only what's left.
    let fill = arsenal.rounds_left(kind).map_or(mag, |left| left.min(mag));
    if arsenal.reloading > 0.0 {
        arsenal.reloading -= time.delta_secs();
        if arsenal.reloading <= 0.0 {
            arsenal.reloading = 0.0;
            arsenal.ammo[kind.index()] = fill;
            play(&mut commands, &sounds.click, 0.6);
        }
        return;
    }
    let empty = arsenal.ammo[kind.index()] == 0;
    let pressed = input.enabled
        && (keys.just_pressed(KeyCode::KeyR) || (empty && mouse.just_pressed(MouseButton::Left)));
    if (pressed || asked) && arsenal.ammo[kind.index()] < fill && arsenal.draw <= 0.0 {
        arsenal.reloading = arsenal.reload_secs(kind);
        arsenal.zoom = 0;
        arsenal.spray = 0.0;
        let sound = if kind == WeaponKind::Flintlock {
            &sounds.flint_reload
        } else {
            &sounds.reload
        };
        play(&mut commands, sound, 0.6);
    }
}

/// Spray recovery and view punch.
pub fn recover(
    time: Res<Time>,
    mut arsenal: ResMut<Arsenal>,
    mut camera: Single<&mut Transform, With<WorldCamera>>,
) {
    let dt = time.delta_secs();
    let def = arsenal.def();
    arsenal.since_shot += dt;
    if arsenal.since_shot > def.interval * 1.6 {
        let rate = (def.mag.max(10) as f32) / def.recover_secs;
        arsenal.spray = (arsenal.spray - rate * dt).max(0.0);
    }
    let mut kick = arsenal.kick_punch;
    kick.smooth_nudge(&Vec2::ZERO, 9.0, dt);
    arsenal.kick_punch = kick;

    let (px, py) = def.pattern_at(arsenal.spray);
    let punch = Vec2::new(px, py) * PUNCH_SCALE + arsenal.kick_punch;
    camera.rotation = offset(punch.x, punch.y);
}

pub fn hit_confirms(
    mut confirms: MessageReader<HitConfirm>,
    mut marker: ResMut<HitMarker>,
    arsenal: Res<Arsenal>,
    mut commands: Commands,
    sounds: Res<Sounds>,
) {
    for confirm in confirms.read() {
        if arsenal.current == WeaponKind::Knife {
            play(&mut commands, &sounds.knife_flesh, 0.7);
        }
        marker.hits += 1;
        marker.heads += confirm.head as u32;
        marker.time = if confirm.kill { 0.45 } else { 0.18 };
        marker.kill = confirm.kill;
        let sound = if confirm.kill {
            &sounds.kill
        } else {
            &sounds.hit
        };
        play(&mut commands, sound, if confirm.head { 0.7 } else { 0.5 });
    }
}
