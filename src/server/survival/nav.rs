//! Server-only: where zombies can walk, and the way from anywhere to a goal.
//!
//! The arena is cut into columns [`CELL`] meters square. Each column holds
//! the surfaces a body could stand on there (the ground, a ramp, a platform's
//! top, the keep's roof), each with room overhead and clear of walls: those
//! are the grid's nodes. A body can walk from a node to one in a neighboring
//! column that's at most a step higher or lower, and jump down from a ledge
//! up to [`MAX_DROP`] high (never up one: it takes the ramp). Nodes in an
//! opening in the outer wall belong to that crack, and are only walked
//! through while it's open.
//!
//! A [`Field`] is the distance from every node to one goal (a player, a
//! noise, a keep door), found once and shared by every zombie going there.
//! A zombie looks a few nodes ahead down the field and walks straight for
//! the farthest it can (see [`NavGrid::toward`]).
//!
//! Where zombies die, the way costs more for a while (`Fields::danger`), so
//! a doorway players have turned into a killing ground gets walked round
//! when there's another way in.
//!
//! The grid is made from the world's colliders (`build`) the first time a
//! run starts, and kept: the map doesn't change.

use std::{cmp::Reverse, collections::BinaryHeap};

use avian3d::prelude::*;
use bevy::{platform::collections::HashMap, prelude::*};

use super::zombies::Zombie;
use crate::{
    config::SURVIVAL_ZOMBIE_STEP,
    net::Pose,
    physics::Layer,
    server::rules::Died,
    survival::protocol::Survival,
    world::{ARENA, BREACH_SIZE, BREACHES, Breach, breach},
};

/// A column's width, in meters.
pub const CELL: f32 = 0.5;
/// How far the grid reaches from the middle: the arena, its wall, and a
/// strip outside where zombies arrive.
const REACH: f32 = ARENA + 6.0;
/// Room a body needs above the ground it stands on, and around it.
const HEADROOM: f32 = 1.7;
const BODY: f32 = 0.35;
/// The steepest ground walked on: the up-component of its normal.
const WALKABLE: f32 = 0.6;
/// The highest ledge jumped down from.
pub const MAX_DROP: f32 = 3.0;
/// The most one node may be above the next for a zombie to walk between
/// them: well under the step it can take (`SURVIVAL_ZOMBIE_STEP`), since it
/// doesn't walk through column centers exactly. Both ramps rise less than
/// this from one column to the next.
const STEP: f32 = 0.3;
/// The wall's thickness, and how far each side of it an opening reaches.
const WALL: f32 = 1.4;
/// No crack: the node isn't in an opening.
pub const NO_GATE: u8 = u8::MAX;
/// Path costs: a straight step, a diagonal one, and the extra for a jump down.
const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;
const DROP: u32 = 30;
/// The extra for stepping onto a node at an edge or beside a wall (one that
/// can't step every way at its own level), so ways keep to the middle of a
/// ramp or a doorway.
const EDGE: u32 = 6;
/// Not reachable.
pub const FAR: u32 = u32::MAX;
/// What a zombie dying adds to the cost of walking through where it fell
/// (and half that a step around), the most a node's danger gets to, and
/// the seconds it takes to fade by half.
const DANGER: f32 = 24.0;
const DANGER_MOST: f32 = 160.0;
const DANGER_HALF_LIFE: f32 = 30.0;

/// Somewhere to stand: the surface's height, its column, and the crack it's
/// in (or [`NO_GATE`]).
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub y: f32,
    pub col: u32,
    pub gate: u8,
}

/// A way from one node to another, and what it costs.
#[derive(Clone, Copy, Debug)]
struct Link {
    node: u32,
    cost: u32,
    drop: bool,
}

#[derive(Resource)]
pub struct NavGrid {
    /// Columns per side, and where the first one's corner is.
    side: usize,
    min: Vec2,
    /// Per column: its first node and how many.
    columns: Vec<(u32, u8)>,
    pub nodes: Vec<Node>,
    /// Per node: its links out (into `out`) and in (into `into`).
    outs: Vec<(u32, u8)>,
    out: Vec<Link>,
    ins: Vec<(u32, u8)>,
    into: Vec<Link>,
}

/// The distance from every node to one goal, and where the goal is.
pub struct Field {
    pub dist: Vec<u32>,
    pub goal: u32,
}

impl NavGrid {
    /// A grid reaching `reach` meters from the middle, whose standing
    /// heights at each column center are `standing(x, z)` (top first), and
    /// whose openings are `gate(x, z)`.
    pub fn new(
        reach: f32,
        mut standing: impl FnMut(Vec2) -> Vec<f32>,
        gate: impl Fn(Vec2) -> u8,
    ) -> Self {
        let side = (reach * 2.0 / CELL).ceil() as usize;
        let min = Vec2::splat(-reach);
        let mut columns = Vec::with_capacity(side * side);
        let mut nodes = Vec::new();
        for j in 0..side {
            for i in 0..side {
                let at = min + (Vec2::new(i as f32, j as f32) + 0.5) * CELL;
                let col = columns.len() as u32;
                let start = nodes.len() as u32;
                let g = gate(at);
                let mut count = 0u8;
                for y in standing(at).into_iter().take(8) {
                    nodes.push(Node { y, col, gate: g });
                    count += 1;
                }
                columns.push((start, count));
            }
        }
        let mut grid = Self {
            side,
            min,
            columns,
            nodes,
            outs: Vec::new(),
            out: Vec::new(),
            ins: Vec::new(),
            into: Vec::new(),
        };
        grid.link();
        grid
    }

    fn column(&self, i: i32, j: i32) -> Option<usize> {
        (i >= 0 && j >= 0 && (i as usize) < self.side && (j as usize) < self.side)
            .then(|| j as usize * self.side + i as usize)
    }

    fn column_nodes(&self, col: usize) -> std::ops::Range<u32> {
        let (start, count) = self.columns[col];
        start..start + count as u32
    }

    fn ij(&self, col: u32) -> (i32, i32) {
        (
            (col as usize % self.side) as i32,
            (col as usize / self.side) as i32,
        )
    }

    /// Where a node's column center is, at its height.
    pub fn point(&self, node: u32) -> Vec3 {
        let n = self.nodes[node as usize];
        let (i, j) = self.ij(n.col);
        let at = self.min + (Vec2::new(i as f32, j as f32) + 0.5) * CELL;
        Vec3::new(at.x, n.y, at.y)
    }

    /// A node in column `col` within a step of height `y`.
    fn level(&self, col: Option<usize>, y: f32) -> Option<u32> {
        let col = col?;
        self.column_nodes(col)
            .find(|&n| (self.nodes[n as usize].y - y).abs() <= STEP)
    }

    fn link(&mut self) {
        let mut out: Vec<Vec<Link>> = vec![Vec::new(); self.nodes.len()];
        for a in 0..self.nodes.len() as u32 {
            let node = self.nodes[a as usize];
            let (i, j) = self.ij(node.col);
            for (di, dj) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (1, -1),
                (-1, 1),
                (-1, -1),
            ] {
                let diagonal = di != 0 && dj != 0;
                let col = self.column(i + di, j + dj);
                // No cutting a corner: both sides of a diagonal step are open.
                if diagonal
                    && (self.level(self.column(i + di, j), node.y).is_none()
                        || self.level(self.column(i, j + dj), node.y).is_none())
                {
                    continue;
                }
                if let Some(b) = self.level(col, node.y) {
                    out[a as usize].push(Link {
                        node: b,
                        cost: if diagonal { DIAGONAL } else { STRAIGHT },
                        drop: false,
                    });
                    continue;
                }
                if diagonal {
                    continue;
                }
                // Off a ledge: onto what's below it, there or a step further
                // (the ground right at a wall's foot is too close to it to
                // stand on).
                let below = |c: Option<usize>| {
                    c.and_then(|c| {
                        self.column_nodes(c).find(|&n| {
                            let fall = node.y - self.nodes[n as usize].y;
                            fall > STEP && fall <= MAX_DROP
                        })
                    })
                };
                let landing = below(col).map(|b| (b, STRAIGHT)).or_else(|| {
                    // Nothing in the way at the ledge's height.
                    let wall = col.is_some_and(|c| {
                        self.column_nodes(c)
                            .any(|n| self.nodes[n as usize].y > node.y - STEP)
                    });
                    (!wall)
                        .then(|| below(self.column(i + 2 * di, j + 2 * dj)))
                        .flatten()
                        .map(|b| (b, 2 * STRAIGHT))
                });
                if let Some((b, cost)) = landing {
                    out[a as usize].push(Link {
                        node: b,
                        cost: cost + DROP,
                        drop: true,
                    });
                }
            }
        }
        // Onto a node at an edge costs a little more.
        let edge: Vec<bool> = out
            .iter()
            .map(|links| links.iter().filter(|l| !l.drop).count() < 8)
            .collect();
        for links in &mut out {
            for l in links.iter_mut() {
                if edge[l.node as usize] {
                    l.cost += EDGE;
                }
            }
        }
        let mut into: Vec<Vec<Link>> = vec![Vec::new(); self.nodes.len()];
        for (a, links) in out.iter().enumerate() {
            for l in links {
                into[l.node as usize].push(Link {
                    node: a as u32,
                    ..*l
                });
            }
        }
        let flatten = |lists: Vec<Vec<Link>>| {
            let mut ranges = Vec::with_capacity(lists.len());
            let mut all = Vec::new();
            for list in lists {
                ranges.push((all.len() as u32, list.len() as u8));
                all.extend(list);
            }
            (ranges, all)
        };
        (self.outs, self.out) = flatten(out);
        (self.ins, self.into) = flatten(into);
    }

    fn links<'a>(ranges: &[(u32, u8)], all: &'a [Link], node: u32) -> &'a [Link] {
        let (start, count) = ranges[node as usize];
        &all[start as usize..start as usize + count as usize]
    }

    /// The nodes one step from `node`, at any height.
    pub fn neighbors(&self, node: u32) -> impl Iterator<Item = u32> + '_ {
        Self::links(&self.outs, &self.out, node)
            .iter()
            .map(|l| l.node)
    }

    /// The node someone with their feet at `feet` stands on: in their
    /// column, the highest surface not above their feet by more than a
    /// step; else the nearest node close by (they're pressed against a
    /// wall, or just stepped off a ledge).
    pub fn node_at(&self, feet: Vec3) -> Option<u32> {
        let rel = (Vec2::new(feet.x, feet.z) - self.min) / CELL;
        let (i, j) = (rel.x.floor() as i32, rel.y.floor() as i32);
        let under = |col: usize| {
            self.column_nodes(col)
                .filter(|&n| {
                    let y = self.nodes[n as usize].y;
                    y <= feet.y + SURVIVAL_ZOMBIE_STEP && feet.y - y < MAX_DROP + 1.0
                })
                .max_by(|&a, &b| {
                    self.nodes[a as usize]
                        .y
                        .total_cmp(&self.nodes[b as usize].y)
                })
        };
        if let Some(n) = self.column(i, j).and_then(under) {
            return Some(n);
        }
        let mut best: Option<(f32, u32)> = None;
        for dj in -2..=2 {
            for di in -2..=2 {
                if let Some(n) = self.column(i + di, j + dj).and_then(under) {
                    let d = self.point(n).distance(feet);
                    if best.is_none_or(|(b, _)| d < b) {
                        best = Some((d, n));
                    }
                }
            }
        }
        best.filter(|(d, _)| *d < 1.6).map(|(_, n)| n)
    }

    /// `point` moved `side` meters to the right of the way from `feet` to
    /// it, as far as there's ground to stand on at its level all the way
    /// across (a crowd walks abreast, but not off a ramp or into a wall).
    pub fn beside(&self, feet: Vec3, point: Vec3, side: f32) -> Vec3 {
        let way = Vec2::new(point.x - feet.x, point.z - feet.z).normalize_or_zero();
        let right = Vec2::new(-way.y, way.x);
        let steps = (side.abs() / (CELL * 0.5)).ceil() as i32;
        let mut best = point;
        for k in 1..=steps {
            let off = right * side * k as f32 / steps as f32;
            let at = Vec3::new(point.x + off.x, point.y, point.z + off.y);
            if !self.stands(at) {
                break;
            }
            best = at;
        }
        best
    }

    /// Somewhere to stand right at `feet`: in its own column, within a
    /// small step of its height.
    pub fn stands(&self, feet: Vec3) -> bool {
        let rel = (Vec2::new(feet.x, feet.z) - self.min) / CELL;
        self.column(rel.x.floor() as i32, rel.y.floor() as i32)
            .is_some_and(|col| {
                self.column_nodes(col)
                    .any(|n| (self.nodes[n as usize].y - feet.y).abs() <= STEP)
            })
    }

    /// Every node's distance to `goal`, walking only through the openings
    /// in `open` (a bit per crack).
    #[cfg(test)]
    pub fn field(&self, goal: u32, open: u16) -> Field {
        self.field_with(goal, open, &[])
    }

    /// [`field`](Self::field), with walking onto each node costing its
    /// `danger` more (none for nodes past its end).
    pub fn field_with(&self, goal: u32, open: u16, danger: &[f32]) -> Field {
        let mut dist = vec![FAR; self.nodes.len()];
        let passable = |n: u32| {
            let g = self.nodes[n as usize].gate;
            g == NO_GATE || open & (1 << g) != 0
        };
        let mut heap = BinaryHeap::new();
        dist[goal as usize] = 0;
        heap.push(Reverse((0u32, goal)));
        while let Some(Reverse((d, n))) = heap.pop() {
            if d > dist[n as usize] {
                continue;
            }
            for l in Self::links(&self.ins, &self.into, n) {
                if !passable(l.node) {
                    continue;
                }
                let risk = danger.get(l.node as usize).map_or(0, |d| *d as u32);
                let nd = d + l.cost + risk;
                if nd < dist[l.node as usize] {
                    dist[l.node as usize] = nd;
                    heap.push(Reverse((nd, l.node)));
                }
            }
        }
        Field { dist, goal }
    }

    /// The next step from `node` toward the field's goal, if it's reachable.
    fn next(&self, field: &Field, node: u32) -> Option<Link> {
        Self::links(&self.outs, &self.out, node)
            .iter()
            .filter(|l| field.dist[l.node as usize] != FAR)
            .min_by_key(|l| field.dist[l.node as usize].saturating_add(l.cost))
            .copied()
    }

    /// Where to walk to get from `feet` (standing on `node`) toward the
    /// field's goal, and whether that means jumping down: the farthest of
    /// the next few nodes on the way that's nearly in a straight line from
    /// here, so a zombie walks straight rather than in steps. None if the
    /// goal can't be reached from here.
    pub fn toward(&self, field: &Field, node: u32, feet: Vec3) -> Option<(Vec3, bool)> {
        if field.dist[node as usize] == FAR {
            return None;
        }
        if node == field.goal {
            return Some((self.point(node), false));
        }
        let mut chain: Vec<(Vec3, bool)> = Vec::with_capacity(6);
        let mut at = node;
        while chain.len() < 6 && at != field.goal {
            let Some(step) = self.next(field, at) else {
                break;
            };
            chain.push((self.point(step.node), step.drop));
            at = step.node;
            // A jump down is a place to aim for by itself.
            if step.drop {
                break;
            }
        }
        let flat = |v: Vec3| Vec2::new(v.x, v.z);
        // Straight from where it is, and from the middle of the node it's
        // on (so beside a ramp it steps onto the ramp, rather than lining up
        // with it and walking into its side).
        let straight = |from: Vec2, k: usize| {
            let line = flat(chain[k].0) - from;
            let len = line.length();
            chain[..k].iter().all(|(p, _)| {
                let rel = flat(*p) - from;
                len < 1e-3 || (rel.perp_dot(line) / len).abs() < 0.3
            })
        };
        let middle = flat(self.point(node));
        let mut best = *chain.first()?;
        for (k, &point) in chain.iter().enumerate().skip(1) {
            if !straight(flat(feet), k) || !straight(middle, k) {
                break;
            }
            best = point;
        }
        Some(best)
    }
}

/// Make the grid from the world's colliders, leaving out the cracks' plugs
/// (zombies only come through open ones, which the fields know).
pub fn build(spatial: &SpatialQuery, plugs: &[Entity]) -> NavGrid {
    let filter = SpatialQueryFilter::from_mask(Layer::World).with_excluded_entities(plugs.to_vec());
    let body = Collider::capsule(BODY, 1.0);
    NavGrid::new(
        REACH,
        |at| {
            let mut found = Vec::new();
            let mut top = 14.0;
            // The height of whatever was hit above, for headroom.
            let mut ceiling = f32::INFINITY;
            for _ in 0..10 {
                let from = Vec3::new(at.x, top, at.y);
                let Some(hit) = spatial.cast_ray(from, Dir3::NEG_Y, top + 4.0, false, &filter)
                else {
                    break;
                };
                let y = top - hit.distance;
                if hit.normal.y >= WALKABLE
                    && ceiling - y >= HEADROOM
                    && spatial
                        .shape_intersections(
                            &body,
                            Vec3::new(at.x, y + 1.0, at.y),
                            Quat::IDENTITY,
                            &filter,
                        )
                        .is_empty()
                {
                    found.push(y);
                }
                ceiling = y;
                top = y - 0.02;
            }
            found
        },
        gate_at,
    )
}

/// Which crack's opening (if any) a point is in.
fn gate_at(at: Vec2) -> u8 {
    for i in 0..BREACHES.len() {
        let (face, inward) = breach(i);
        let rel = at - face;
        let out = -rel.dot(inward);
        let along = rel.perp_dot(inward).abs();
        if along < BREACH_SIZE.x / 2.0 + 0.3 && out > -0.6 && out < WALL + 0.6 {
            return i as u8;
        }
    }
    NO_GATE
}

/// The crack plugs to leave out of the grid.
pub fn plugs(breaches: &Query<Entity, With<Breach>>) -> Vec<Entity> {
    breaches.iter().collect()
}

// ---- The fields zombies follow --------------------------------------------

/// Where a field leads.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Goal {
    /// A player, wherever they are now.
    Player(Entity),
    /// A place a zombie heard something: the node it was nearest.
    Spot(u32),
    /// Inside a keep door (`cracks::DOORS`).
    Door(u8),
}

struct Kept {
    field: Field,
    /// When it was made, and last wanted.
    made: f32,
    wanted: f32,
}

/// The fields in use. A player's is made again when they move (at most every
/// [`REFRESH`] seconds); every field is made again when a crack opens.
#[derive(Resource, Default)]
pub struct Fields {
    kept: HashMap<Goal, Kept>,
    open: u16,
    /// How many have been made, for the probe.
    pub made: u32,
    /// Per node, what walking there costs more for zombies having died
    /// there lately; and when one last died.
    pub danger: Vec<f32>,
    pub died_at: f32,
}

impl Fields {
    pub fn get(&self, goal: Goal) -> Option<&Field> {
        self.kept.get(&goal).map(|k| &k.field)
    }
}

/// Seconds between remaking a moving player's field, and any field for
/// danger changing.
const REFRESH: f32 = 0.25;
const STALE: f32 = 2.0;
/// Fields made in one frame, at most, so a burst of noise can't stall one.
const PER_FRAME: usize = 2;
/// A field nobody has wanted this long is dropped.
const FORGET: f32 = 5.0;

/// The goals zombies want this frame (`zombies.rs` says which).
#[derive(Resource, Default)]
pub struct Wanted(pub Vec<(Goal, Vec3)>);

/// A zombie died with its feet on `node`: walking there costs more, and a
/// step round it half that.
pub fn add_danger(grid: &NavGrid, danger: &mut Vec<f32>, node: u32) {
    if danger.len() != grid.nodes.len() {
        danger.resize(grid.nodes.len(), 0.0);
    }
    let mut bump = |n: u32, amount: f32| {
        let d = &mut danger[n as usize];
        *d = (*d + amount).min(DANGER_MOST);
    };
    bump(node, DANGER);
    for n in grid.neighbors(node) {
        bump(n, DANGER * 0.5);
    }
}

/// Where zombies die gets riskier, and the risk fades.
pub fn danger(
    time: Res<Time>,
    mut died: MessageReader<Died>,
    zombies: Query<&Pose, With<Zombie>>,
    grid: Option<Res<NavGrid>>,
    mut fields: ResMut<Fields>,
) {
    let Some(grid) = grid else {
        died.clear();
        return;
    };
    let fade = 0.5f32.powf(time.delta_secs() / DANGER_HALF_LIFE);
    for d in &mut fields.danger {
        *d *= fade;
    }
    for d in died.read() {
        let Ok(pose) = zombies.get(d.victim) else {
            continue;
        };
        if let Some(node) = grid.node_at(pose.pos - Vec3::Y * 0.9) {
            add_danger(&grid, &mut fields.danger, node);
            fields.died_at = time.elapsed_secs();
        }
    }
}

/// Make the grid once the world's colliders are in, then keep the fields
/// zombies want up to date, a couple a frame.
#[allow(clippy::too_many_arguments)]
pub fn keep_fields(
    time: Res<Time>,
    spatial: SpatialQuery,
    breaches: Query<Entity, With<Breach>>,
    runs: Query<&Survival>,
    grid: Option<Res<NavGrid>>,
    wanted: Res<Wanted>,
    mut fields: ResMut<Fields>,
    mut commands: Commands,
) {
    let Some(grid) = grid else {
        // The ground under the middle is there once the world is.
        let ground = SpatialQueryFilter::from_mask(Layer::World);
        if spatial
            .cast_ray(Vec3::new(0.0, 20.0, 15.0), Dir3::NEG_Y, 40.0, true, &ground)
            .is_some()
        {
            let started = bevy::platform::time::Instant::now();
            let grid = build(&spatial, &plugs(&breaches));
            info!(
                "zombie grid: {} places to stand, made in {:.0} ms",
                grid.nodes.len(),
                started.elapsed().as_secs_f32() * 1000.0
            );
            commands.insert_resource(grid);
        }
        return;
    };
    let now = time.elapsed_secs();
    let open = runs.single().map_or(0, |r| r.cracks);
    if open != fields.open {
        fields.open = open;
        fields.kept.clear();
    }
    // What to make: missing fields first, then moved players' oldest first.
    let mut todo: Vec<(f32, Goal, u32)> = Vec::new();
    let died_at = fields.died_at;
    for &(goal, feet) in &wanted.0 {
        let Some(node) = grid.node_at(feet) else {
            continue;
        };
        match fields.kept.get_mut(&goal) {
            Some(kept) => {
                kept.wanted = now;
                // Moved, or zombies have died since (not more than every
                // couple of seconds for that).
                let moved = kept.field.goal != node && now - kept.made > REFRESH;
                let riskier = kept.made < died_at && now - kept.made > STALE;
                if moved || riskier {
                    todo.push((kept.made, goal, node));
                }
            }
            None => todo.push((f32::NEG_INFINITY, goal, node)),
        }
    }
    todo.sort_by(|a, b| a.0.total_cmp(&b.0));
    todo.dedup_by_key(|t| t.1);
    for (_, goal, node) in todo.into_iter().take(PER_FRAME) {
        let field = grid.field_with(node, open, &fields.danger);
        fields.made += 1;
        fields.kept.insert(
            goal,
            Kept {
                field,
                made: now,
                wanted: now,
            },
        );
    }
    fields.kept.retain(|_, k| now - k.wanted < FORGET);
}

/// `show_nav`: draw where zombies can stand near the host (dots colored
/// by height; a jump down in magenta) and where each zombie is heading.
#[derive(Resource, Default)]
pub struct ShowNav(pub bool);

pub fn draw(
    show: Res<ShowNav>,
    grid: Option<Res<NavGrid>>,
    hosts: Query<(&crate::net::Player, &crate::net::Pose)>,
    zombies: Query<(&super::zombies::Zombie, &crate::net::Pose), Without<crate::net::Dead>>,
    mut gizmos: Gizmos,
) {
    let (true, Some(grid)) = (show.0, grid) else {
        return;
    };
    let Some((_, host)) = hosts.iter().find(|h| h.0.owner == 0) else {
        return;
    };
    for (n, node) in grid.nodes.iter().enumerate() {
        let p = grid.point(n as u32);
        if p.distance(host.pos) > 22.0 {
            continue;
        }
        let color = Color::hsl(120.0 - (node.y / 5.0).clamp(0.0, 1.0) * 120.0, 0.9, 0.5);
        let p = p + Vec3::Y * 0.05;
        gizmos.line(p - Vec3::X * 0.12, p + Vec3::X * 0.12, color);
        gizmos.line(p - Vec3::Z * 0.12, p + Vec3::Z * 0.12, color);
        for l in NavGrid::links(&grid.outs, &grid.out, n as u32) {
            if l.drop {
                gizmos.line(p, grid.point(l.node), Color::srgb(1.0, 0.2, 1.0));
            }
        }
    }
    for (zombie, pose) in &zombies {
        gizmos.line(
            pose.pos,
            zombie.heading + Vec3::Y * 0.1,
            Color::srgb(1.0, 1.0, 1.0),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up 20 m square: flat ground, a 2.5 m high platform on the
    /// east side reached by a ramp from the south, a wall across the
    /// middle with one gap, and an opening (crack 0) in the wall's gap.
    fn grid() -> NavGrid {
        NavGrid::new(
            10.0,
            |at| {
                let platform = at.x > 4.0 && at.y.abs() < 3.0;
                let ramp_x = at.x > 4.0 && at.y >= 3.0 && at.y < 8.0;
                let wall = at.y.abs() < 0.5 && at.x < 0.0 && !(at.x > -4.0 && at.x < -2.0);
                if wall {
                    return vec![];
                }
                if platform {
                    // Its top, and nothing under it (it's solid).
                    return vec![2.5];
                }
                if ramp_x {
                    // Rising from 0 at z = 8 to 2.5 at z = 3.
                    return vec![2.5 * (8.0 - at.y) / 5.0];
                }
                vec![0.0]
            },
            |at| {
                if at.y.abs() < 0.5 && at.x > -4.0 && at.x < -2.0 {
                    0
                } else {
                    NO_GATE
                }
            },
        )
    }

    fn walk(grid: &NavGrid, field: &Field, from: Vec3) -> Vec<Vec3> {
        let mut at = grid.node_at(from).unwrap();
        let mut path = vec![grid.point(at)];
        for _ in 0..400 {
            if at == field.goal {
                return path;
            }
            at = grid.next(field, at).unwrap().node;
            path.push(grid.point(at));
        }
        panic!("never got there");
    }

    #[test]
    fn up_onto_the_platform_by_its_ramp() {
        let grid = grid();
        let top = grid.node_at(Vec3::new(6.0, 2.5, 0.0)).unwrap();
        let field = grid.field(top, 1);
        let path = walk(&grid, &field, Vec3::new(-6.0, 0.0, 6.0));
        // It climbed: every step up is at most a step high, and it went by
        // the ramp (z between 3 and 8 on the way up).
        for w in path.windows(2) {
            assert!(w[1].y - w[0].y <= SURVIVAL_ZOMBIE_STEP + 1e-3, "{w:?}");
        }
        assert!(path.iter().any(|p| p.x > 4.0 && p.z > 3.0 && p.y > 1.0));
    }

    #[test]
    fn down_off_the_platform_the_short_way() {
        let grid = grid();
        let ground = grid.node_at(Vec3::new(6.0, 0.0, -6.0)).unwrap();
        let field = grid.field(ground, 1);
        let path = walk(&grid, &field, Vec3::new(6.0, 2.5, 0.0));
        // Straight off the south edge, not round by the ramp to the north.
        assert!(path.iter().all(|p| p.z < 3.0), "{path:?}");
    }

    #[test]
    fn through_the_wall_only_by_an_open_gap() {
        let grid = grid();
        let north = grid.node_at(Vec3::new(-6.0, 0.0, -6.0)).unwrap();
        let south = Vec3::new(-6.0, 0.0, 6.0);
        let open = grid.field(north, 1);
        let path = walk(&grid, &open, south);
        assert!(path.iter().any(|p| p.z.abs() < 0.5), "crossed the wall");
        assert!(path.iter().all(|p| !(p.z.abs() < 0.5 && p.x < -4.0)));
        // Shut: the long way round, east of the wall.
        let shut = grid.field(north, 0);
        let path = walk(&grid, &shut, south);
        assert!(
            path.iter().filter(|p| p.z.abs() < 0.5).all(|p| p.x > 0.0),
            "{path:?}"
        );
    }

    #[test]
    fn a_deadly_gap_is_walked_round() {
        let grid = grid();
        let north = grid.node_at(Vec3::new(-6.0, 0.0, -6.0)).unwrap();
        let south = Vec3::new(-6.0, 0.0, 6.0);
        let mut danger = Vec::new();
        // Zombies keep dying in the gap.
        for x in [-3.75, -3.25, -2.75, -2.25] {
            for _ in 0..8 {
                let node = grid.node_at(Vec3::new(x, 0.0, 0.0)).unwrap();
                add_danger(&grid, &mut danger, node);
            }
        }
        let field = grid.field_with(north, 1, &danger);
        let path = walk(&grid, &field, south);
        assert!(
            path.iter().filter(|p| p.z.abs() < 0.5).all(|p| p.x > 0.0),
            "{path:?}"
        );
        // A death or two isn't worth the long way.
        let mut few = Vec::new();
        let node = grid.node_at(Vec3::new(-3.0, 0.0, 0.0)).unwrap();
        add_danger(&grid, &mut few, node);
        let field = grid.field_with(north, 1, &few);
        let path = walk(&grid, &field, south);
        assert!(
            path.iter().any(|p| p.z.abs() < 0.5 && p.x < 0.0),
            "{path:?}"
        );
    }

    #[test]
    fn a_ledge_is_one_way() {
        let grid = grid();
        let top = grid.node_at(Vec3::new(6.0, 2.5, 0.0)).unwrap();
        // From the ground right below, the way up is round by the ramp.
        let field = grid.field(top, 1);
        let below = grid.node_at(Vec3::new(6.0, 0.0, -4.0)).unwrap();
        let path = walk(&grid, &field, grid.point(below));
        assert!(path.iter().any(|p| p.z > 3.0 && p.y < 2.0), "{path:?}");
    }

    #[test]
    fn walking_straight_where_it_can() {
        let grid = grid();
        let goal = grid.node_at(Vec3::new(8.0, 0.0, 9.0)).unwrap();
        let field = grid.field(goal, 1);
        let feet = Vec3::new(-8.0, 0.0, 9.0);
        let node = grid.node_at(feet).unwrap();
        let (to, drop) = grid.toward(&field, node, feet).unwrap();
        assert!(!drop);
        // Several cells ahead along the open row, not the very next one.
        assert!(to.x - feet.x > 1.5, "{to}");
    }
}
