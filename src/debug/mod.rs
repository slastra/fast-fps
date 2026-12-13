//! Console commands for testing and the scripted harness.
//!
//! - this file: `screenshot`, and putting the player and camera somewhere
//!   exact (`tp`, `look`, `spin`, `fire`).
//! - [`switches`]: `r_*` switches for each render feature.
//! - [`probe`]: `state`, `assert` and `wait_until`, which let a script check
//!   what the game is actually doing.
//! - [`perf`]: `perf_reset`, `perf` and `vid_fullscreen`, for measuring speed.
//!
//! See `docs/harness.md`, `scripts/harness.sh` and `tests/harness/*.cfg`.

mod fit;
mod hud_toggle;
mod perf;
pub mod probe;
mod showgun;
mod switches;

use std::{path::PathBuf, time::Duration};

use avian3d::prelude::*;
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};

use bevy_ahoy::prelude::{Jump, Movement};
use bevy_enhanced_input::prelude::{Action, ActionMock, ContextActivity, MockSpan, TriggerState};

use crate::{
    console::{ConsoleAppExt, ConsoleCommand, Print, ScriptHold},
    net::{Dead, Mob},
    player::{LocalPlayer, PlayerInput, ViewRig},
    weapon::ScriptedFire,
};

pub(super) fn plugin(app: &mut App) {
    // Camera writes happen in PreUpdate: ahoy copies the camera rotation into
    // the character at the start of the fixed loop and back out in Update, so
    // anything written later in the frame is lost.
    app.init_resource::<Spin>()
        .init_resource::<PendingLook>()
        .init_resource::<AimMob>()
        .add_systems(Update, scene_commands)
        .add_systems(PreUpdate, (spin, aim_mob).chain())
        .add_plugins((
            switches::plugin,
            probe::plugin,
            perf::plugin,
            hud_toggle::plugin,
            showgun::plugin,
            fit::plugin,
        ));

    app.console_command(
        "screenshot",
        "<name>",
        "save a PNG (into $SCREENSHOT_DIR if set)",
    )
    .console_command("tp", "<x> <y> <z>", "teleport your character")
    .console_command("look", "<yaw> <pitch>", "set view angles in degrees")
    .console_command(
        "aim_mob",
        "<0|1>",
        "keep aiming at the nearest living mob's head (for tests)",
    )
    .console_command("spin", "<deg/s>", "turn steadily; 0 stops")
    .console_command(
        "walk",
        "<secs> [right forward]",
        "hold the movement keys from a script: forward, or that way (1 0 is right)",
    )
    .console_command("jump", "", "jump, from a script")
    .console_command("fire", "[shots]", "pull the trigger from a script")
    .console_command(
        "fire_alt",
        "[times]",
        "right click from a script: knife stab, grenade lob",
    )
    .console_command(
        "fire_hold",
        "<seconds> [alt]",
        "hold the left (or right) button from a script: charge a grenade",
    );
}

#[derive(Resource, Default)]
struct Spin(f32);

#[derive(Resource, Default)]
struct PendingLook(Option<Quat>);

/// `aim_mob 1`: keep the view on the nearest living mob's head, as it's drawn
/// here, so a test's shots go where a player would aim.
#[derive(Resource, Default)]
struct AimMob(bool);

pub(super) fn shot_path(name: &str) -> PathBuf {
    let name = if name.ends_with(".png") {
        name.to_string()
    } else {
        format!("{name}.png")
    };
    match std::env::var_os("SCREENSHOT_DIR") {
        Some(dir) => PathBuf::from(dir).join(name),
        None => PathBuf::from(name),
    }
}

/// Lets the script continue once a screenshot is on disk.
fn screenshot_saved(_: On<ScreenshotCaptured>, mut hold: ResMut<ScriptHold>) {
    hold.0 = hold.0.saturating_sub(1);
}

fn scene_commands(
    mut cmds: MessageReader<ConsoleCommand>,
    mut commands: Commands,
    mut print: MessageWriter<Print>,
    mut hold: ResMut<ScriptHold>,
    mut spin: ResMut<Spin>,
    mut scripted_fire: ResMut<ScriptedFire>,
    mut pending_look: ResMut<PendingLook>,
    mut player: Single<
        (Entity, &mut Transform, &mut Position, &mut LinearVelocity),
        With<LocalPlayer>,
    >,
    movement: Query<Entity, With<Action<Movement>>>,
    jump: Query<Entity, With<Action<Jump>>>,
    mut aim: ResMut<AimMob>,
) {
    for cmd in cmds.read() {
        let numbers: Vec<f32> = cmd.args.iter().filter_map(|a| a.parse().ok()).collect();
        match cmd.name.as_str() {
            "screenshot" => {
                let path = shot_path(cmd.arg(0).unwrap_or("shot"));
                print.write(Print(format!("screenshot -> {}", path.display())));
                // The capture lands a frame or two later; hold the script so
                // nothing changes (or quits) before it is saved.
                hold.0 += 1;
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path))
                    .observe(screenshot_saved);
            }
            "tp" => {
                let [x, y, z] = numbers[..] else {
                    print.write(Print::error("usage: tp <x> <y> <z>"));
                    continue;
                };
                let at = Vec3::new(x, y, z);
                let (_, transform, position, velocity) = &mut *player;
                transform.translation = at;
                position.0 = at;
                velocity.0 = Vec3::ZERO;
            }
            "look" => {
                let [yaw, pitch] = numbers[..] else {
                    print.write(Print::error("usage: look <yaw> <pitch>"));
                    continue;
                };
                pending_look.0 = Some(Quat::from_euler(
                    EulerRot::YXZ,
                    yaw.to_radians(),
                    pitch.to_radians(),
                    0.0,
                ));
            }
            "aim_mob" => aim.0 = cmd.arg(0) != Some("0"),
            "fire" => scripted_fire.primary += numbers.first().map_or(1, |n| *n as u32),
            "fire_alt" => scripted_fire.alt += numbers.first().map_or(1, |n| *n as u32),
            "fire_hold" => {
                let secs = numbers.first().copied().unwrap_or(0.5);
                if cmd.arg(1) == Some("alt") {
                    scripted_fire.hold_alt = secs;
                } else {
                    scripted_fire.hold = secs;
                }
            }
            "spin" => spin.0 = numbers.first().copied().unwrap_or(0.0),
            "jump" => {
                commands
                    .entity(player.0)
                    .insert(ContextActivity::<PlayerInput>::new(true));
                for action in &jump {
                    commands.entity(action).insert(ActionMock::new(
                        TriggerState::Fired,
                        true,
                        MockSpan::Updates(2),
                    ));
                }
            }
            "walk" => {
                let secs = numbers.first().copied().unwrap_or(1.0);
                let way = match numbers[..] {
                    [_, x, y] => Vec2::new(x, y),
                    _ => Vec2::Y,
                };
                // Under the harness the mouse is never captured, so the
                // keys are off (`player/input.rs`); turn them on to walk.
                commands
                    .entity(player.0)
                    .insert(ContextActivity::<PlayerInput>::new(true));
                for action in &movement {
                    commands.entity(action).insert(ActionMock::new(
                        TriggerState::Fired,
                        way,
                        Duration::from_secs_f32(secs.max(0.0)),
                    ));
                }
            }
            _ => {}
        }
    }
}

/// Turn the view to the nearest living mob's head ([`AimMob`]).
fn aim_mob(
    aim: Res<AimMob>,
    mobs: Query<&Transform, (With<Mob>, Without<Dead>, Without<ViewRig>)>,
    mut camera: Single<(&mut Transform, &GlobalTransform), (With<ViewRig>, Without<LocalPlayer>)>,
) {
    if !aim.0 {
        return;
    }
    let (rotation, eye) = &mut *camera;
    let eye = eye.translation();
    let Some(head) = mobs
        .iter()
        .map(|m| m.translation + Vec3::Y * 0.68)
        .min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)))
    else {
        return;
    };
    let d = (head - eye).normalize_or_zero();
    rotation.rotation = Quat::from_euler(EulerRot::YXZ, (-d.x).atan2(-d.z), d.y.asin(), 0.0);
}

fn spin(
    time: Res<Time>,
    spin: Res<Spin>,
    mut pending_look: ResMut<PendingLook>,
    mut camera: Single<&mut Transform, (With<ViewRig>, Without<LocalPlayer>)>,
) {
    if let Some(rotation) = pending_look.0.take() {
        camera.rotation = rotation;
    }
    if spin.0 != 0.0 {
        camera.rotate_y(spin.0.to_radians() * time.delta_secs());
    }
}
