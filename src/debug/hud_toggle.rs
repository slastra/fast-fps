//! `hud <on|off>`: hide every on-screen overlay, for clean screenshots of
//! the world (or to mock up a new HUD over them).

use bevy::{camera::visibility::VisibilitySystems, prelude::*};

use crate::console::{ConsoleAppExt, ConsoleCommand, Print};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Hidden>()
        .add_systems(Update, command)
        .add_systems(
            PostUpdate,
            keep_hidden.before(VisibilitySystems::VisibilityPropagate),
        )
        .console_command("hud", "<on|off>", "show or hide the HUD and every overlay");
}

/// While the HUD is off: each top-level UI node, and how it was shown
/// before, to put back.
#[derive(Resource, Default)]
struct Hidden(Option<Vec<(Entity, Visibility)>>);

fn command(
    mut cmds: MessageReader<ConsoleCommand>,
    mut hidden: ResMut<Hidden>,
    mut roots: Query<(Entity, &mut Visibility), (With<Node>, Without<ChildOf>)>,
    mut print: MessageWriter<Print>,
) {
    for cmd in cmds.read().filter(|c| c.name == "hud") {
        match cmd.arg(0) {
            Some("off" | "0") if hidden.0.is_none() => {
                hidden.0 = Some(roots.iter().map(|(e, v)| (e, *v)).collect());
            }
            Some("on" | "1") => {
                for (entity, was) in hidden.0.take().unwrap_or_default() {
                    if let Ok((_, mut v)) = roots.get_mut(entity) {
                        *v = was;
                    }
                }
            }
            Some("off" | "0") => {}
            _ => {
                print.write(Print::error("hud on, or hud off"));
            }
        }
    }
}

/// Overlays show and hide themselves as the game goes on; while the HUD is
/// off, every one of them stays hidden, new ones too.
fn keep_hidden(
    hidden: Res<Hidden>,
    mut roots: Query<&mut Visibility, (With<Node>, Without<ChildOf>)>,
) {
    if hidden.0.is_some() {
        for mut v in &mut roots {
            v.set_if_neq(Visibility::Hidden);
        }
    }
}
