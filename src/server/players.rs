//! Player bookkeeping on the server: who is connected, where they spawn,
//! where they are, and what shape their hitbox is.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_replicon::{prelude::*, shared::backend::connected_client::NetworkId};
use rand::Rng;

use crate::{
    config::MAX_HEALTH,
    net::{
        Damaged, Feed, Health, Kit, Loadout, LocalName, MoveInput, Player, PlayerName, Pose,
        Respawn, Score, SelectWeapon, SetName, Suicide,
    },
    physics::Layer,
    server::{
        bots::Bot,
        rules::{Died, Rules, Unstuck},
    },
    world::SPAWNS,
};

/// Server-only: which connection a player entity belongs to. Bots have none.
#[derive(Component, Clone, Copy)]
pub struct PlayerClient(pub ClientId);

/// Server-only: the order players and bots arrived in, counting from 0.
/// The duel lines people up by it.
#[derive(Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Joined(pub u64);

/// Number each new player or bot as it arrives.
pub fn stamp_joined(
    mut commands: Commands,
    new: Query<Entity, (With<Player>, Without<Joined>)>,
    mut next: Local<u64>,
) {
    for entity in &new {
        commands.entity(entity).insert(Joined(*next));
        *next += 1;
    }
}

/// Server-only: whether the hitbox is currently the crouched shape.
#[derive(Component, Default, PartialEq, Clone, Copy)]
pub struct CrouchedHitbox(bool);

/// Server-only: a body with a hitbox of its own, shaped to how it's drawn
/// (survival's crouching leaper, its round bloater), kept as it is rather
/// than swapped for crouching, and how far above its collider center its
/// head starts (`combat::head_line`).
#[derive(Component)]
pub struct OwnHitbox {
    pub head_line: f32,
}

/// Standing: 1.8 m tall. Crouched: 1.34 m, keeping the feet where they are.
pub fn hitbox_shape(crouched: bool) -> Collider {
    if crouched {
        Collider::compound(vec![(
            Vec3::Y * -0.23,
            Quat::IDENTITY,
            Collider::capsule(0.38, 0.58),
        )])
    } else {
        Collider::capsule(0.38, 1.04)
    }
}

pub fn hitbox() -> impl Bundle {
    (
        RigidBody::Kinematic,
        hitbox_shape(false),
        CrouchedHitbox(false),
        CollisionLayers::new(Layer::Hitbox, LayerMask::NONE),
    )
}

fn spawn_player(
    commands: &mut Commands,
    respawns: &mut MessageWriter<ToClients<Respawn>>,
    client: ClientId,
    owner: u64,
    name: String,
) {
    let (pos, yaw) = pick_spawn();
    commands.spawn((
        Replicated,
        Player { owner },
        PlayerName(name),
        Health(MAX_HEALTH),
        Score::default(),
        Loadout::default(),
        Pose {
            pos,
            yaw,
            ..default()
        },
        Transform::from_translation(pos),
        PlayerClient(client),
        hitbox(),
    ));
    respawns.write(ToClients {
        targets: SendTargets::Single(client),
        message: Respawn { pos, yaw },
    });
}

pub fn pick_spawn() -> (Vec3, f32) {
    let mut rng = rand::rng();
    let pos = SPAWNS[rng.random_range(0..SPAWNS.len())];
    // Face roughly toward the middle of the arena.
    let to_center = -pos.with_y(0.0);
    let yaw = (-to_center.x).atan2(-to_center.z);
    (pos, yaw)
}

/// Offline and hosting both need a player for this machine.
pub fn ensure_local_player(
    mut commands: Commands,
    players: Query<&Player>,
    name: Res<LocalName>,
    mut respawns: MessageWriter<ToClients<Respawn>>,
) {
    if !players.iter().any(|p| p.owner == 0) {
        spawn_player(
            &mut commands,
            &mut respawns,
            ClientId::Server,
            0,
            name.0.clone(),
        );
    }
}

pub fn on_client_authorized(
    add: On<Add<AuthorizedClient>>,
    mut commands: Commands,
    ids: Query<&NetworkId>,
    mut feed: MessageWriter<ToClients<Feed>>,
    mut respawns: MessageWriter<ToClients<Respawn>>,
) {
    let Ok(id) = ids.get(add.entity) else {
        return;
    };
    spawn_player(
        &mut commands,
        &mut respawns,
        ClientId::Client(add.entity),
        id.get(),
        "newcomer".into(),
    );
    feed.write(ToClients {
        targets: SendTargets::All,
        message: Feed::Note("a player joined".into()),
    });
}

pub fn on_client_removed(
    remove: On<Remove<ConnectedClient>>,
    mut commands: Commands,
    players: Query<(Entity, &PlayerClient, &PlayerName)>,
    mut feed: MessageWriter<ToClients<Feed>>,
) {
    for (entity, client, name) in &players {
        if client.0 == ClientId::Client(remove.entity) {
            feed.write(ToClients {
                targets: SendTargets::All,
                message: Feed::Note(format!("{} left", name.0)),
            });
            commands.entity(entity).despawn();
        }
    }
}

pub fn find_player(client: ClientId, players: &Query<(Entity, &PlayerClient)>) -> Option<Entity> {
    players
        .iter()
        .find(|(_, c)| c.0 == client)
        .map(|(entity, _)| entity)
}

pub fn receive_names(
    mut names: MessageReader<FromClient<SetName>>,
    clients: Query<(Entity, &PlayerClient)>,
    mut players: Query<&mut PlayerName>,
    mut feed: MessageWriter<ToClients<Feed>>,
) {
    for FromClient { client_id, message } in names.read() {
        let Some(entity) = find_player(*client_id, &clients) else {
            continue;
        };
        let Ok(mut name) = players.get_mut(entity) else {
            continue;
        };
        let new: String = message.0.trim().chars().take(20).collect();
        if new.is_empty() || new == name.0 {
            continue;
        }
        let line = if name.0 == "newcomer" {
            format!("{new} joined the fight")
        } else {
            format!("{} is now {new}", name.0)
        };
        feed.write(ToClients {
            targets: SendTargets::All,
            message: Feed::Note(line),
        });
        name.0 = new;
    }
}

pub fn receive_moves(
    mut moves: MessageReader<FromClient<MoveInput>>,
    clients: Query<(Entity, &PlayerClient)>,
    mut poses: Query<&mut Pose, With<Player>>,
) {
    for FromClient { client_id, message } in moves.read() {
        let Some(entity) = find_player(*client_id, &clients) else {
            continue;
        };
        if let Ok(mut pose) = poses.get_mut(entity)
            && message.0.pos.is_finite()
            && message.0.vel.is_finite()
        {
            *pose = message.0;
        }
    }
}

pub fn hitboxes_follow_pose(
    mut commands: Commands,
    mut query: Query<
        (
            Entity,
            &Pose,
            &mut Transform,
            &mut CrouchedHitbox,
            Has<OwnHitbox>,
        ),
        Changed<Pose>,
    >,
) {
    for (entity, pose, mut transform, mut crouched, own) in &mut query {
        transform.translation = pose.pos;
        transform.rotation = Quat::from_rotation_y(pose.yaw);
        if own {
            continue;
        }
        let now = pose.has(Pose::CROUCH);
        if crouched.0 != now {
            crouched.0 = now;
            commands.entity(entity).insert(hitbox_shape(now));
        }
    }
}

pub fn receive_select(
    mut selects: MessageReader<FromClient<SelectWeapon>>,
    clients: Query<(Entity, &PlayerClient)>,
    mut loadouts: Query<(&mut Loadout, Option<&Kit>)>,
) {
    for FromClient { client_id, message } in selects.read() {
        if let Some(entity) = find_player(*client_id, &clients)
            && let Ok((mut loadout, kit)) = loadouts.get_mut(entity)
            && kit.is_none_or(|kit| kit.owns(message.0))
        {
            loadout.set_if_neq(Loadout(message.0));
        }
    }
}

/// Send a fresh spawn point to the client; its pose follows on the next move.
pub fn respawn(client: ClientId, respawns: &mut MessageWriter<ToClients<Respawn>>) {
    let (pos, yaw) = pick_spawn();
    respawn_at(client, pos, yaw, respawns);
}

/// Put a player somewhere: a real player is told where to respawn, a bot is
/// simply moved.
pub fn place(
    client: Option<&PlayerClient>,
    bot: Option<Mut<Bot>>,
    (pos, yaw): (Vec3, f32),
    respawns: &mut MessageWriter<ToClients<Respawn>>,
) {
    if let Some(client) = client {
        respawn_at(client.0, pos, yaw, respawns);
    }
    if let Some(mut bot) = bot {
        bot.place(pos, yaw);
    }
}

/// Send the client to a chosen spot.
pub fn respawn_at(
    client: ClientId,
    pos: Vec3,
    yaw: f32,
    respawns: &mut MessageWriter<ToClients<Respawn>>,
) {
    respawns.write(ToClients {
        targets: SendTargets::Single(client),
        message: Respawn { pos, yaw },
    });
}

#[allow(clippy::too_many_arguments)]
pub fn receive_suicide(
    mut requests: MessageReader<FromClient<Suicide>>,
    clients: Query<(Entity, &PlayerClient)>,
    mut players: Query<(&mut Health, &mut Score, &PlayerName, &Pose, &Loadout)>,
    rules: Res<Rules>,
    mut respawns: MessageWriter<ToClients<Respawn>>,
    mut feed: MessageWriter<ToClients<Feed>>,
    mut damaged: MessageWriter<ToClients<Damaged>>,
    mut died: MessageWriter<Died>,
    mut unstuck: MessageWriter<Unstuck>,
) {
    for FromClient { client_id, .. } in requests.read() {
        let Some(entity) = find_player(*client_id, &clients) else {
            continue;
        };
        // When the mode keeps the fallen down, `kill` (or falling off the
        // world) is a request to be put back somewhere sensible, not a death.
        if !rules.respawn {
            unstuck.write(Unstuck(entity));
            continue;
        }
        let Ok((mut health, mut score, name, pose, loadout)) = players.get_mut(entity) else {
            continue;
        };
        damaged.write(ToClients {
            targets: SendTargets::All,
            message: Damaged {
                target: entity,
                dir: Vec3::ZERO,
                point: pose.pos,
                weapon: loadout.0,
                killed: true,
                pos: pose.pos,
                yaw: pose.yaw,
            },
        });
        health.0 = MAX_HEALTH;
        score.deaths += 1;
        feed.write(ToClients {
            targets: SendTargets::All,
            message: Feed::Note(format!("{} gave up", name.0)),
        });
        died.write(Died {
            victim: entity,
            killer: entity,
        });
        respawn(*client_id, &mut respawns);
    }
}
