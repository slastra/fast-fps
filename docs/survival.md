# Survival

Co-op against endless waves of zombies. `mode survival` starts a run (on the host, offline, or
by whoever runs an online game); `mode survival` again starts it over, and `mode ffa` ends it.

## How a run goes

- **Everyone starts in the keep** with a Glock, three spare magazines and the knife, and no
  cards.
- **Waves.** After a 5 second breather, wave 1 sends 9 walkers. Each wave after brings 6 more
  (`9 + 6·(n−1)`), each with 4% more health than the last and a little faster, and each player past the first adds 60% to
  that (three players face 20 in wave 1). At most 72 are up at once; the rest wait their turn
  at the cracks. They come through about three a second, each from another crack than the
  last, and the kinds are mixed through the wave, so two of a kind come one after the other
  only when there are too many of it to keep apart. A horde, not sponges: every kind has 60%
  of the health in the table below.
- **A crowd, not a file.** Each zombie walks up to 15% faster or slower than its kind, keeps
  to its own side of the way (up to a meter), and weaves a little as it goes, so a crowd
  spreads out and overtakes. Zombies of a kind keep further apart than mixed ones, so a clump
  of one kind breaks up.
- **Cracks.** The outer wall has twelve bricked-up breaches. A crack is one of them broken
  open: zombies come from outside and climb in through the hole, and shots and grenades go
  through it, but players can't walk out. Wave 1 opens one crack, wave 2 a second, then one
  more every other wave, up to all twelve. The four beside the north and south doors open
  first.
- **How zombies think** (`server/survival/zombies.rs`, `hearing.rs`). Through the wall, a
  zombie heads for the keep door nearest its crack. A noise sends it to look where it was
  made, and after a look round it carries on. One that sees you (within 18 m, no wall
  between) hunts you, and groans to call the zombies within 10 m to where it is; lose it for
  6 seconds and it goes to where it last saw you. One that has seen and heard nothing for 8
  seconds goes looking for the nearest player, slower than when it hunts. Noises carry half
  as far through a wall, and a zombie already hunting someone ignores them:

  | Noise | Heard within |
  |---|---|
  | Glock, MP5 | 24 m |
  | AK, shotgun | 30 m |
  | Sniper, flintlock | 40 m |
  | An explosion (a grenade, a bloater) | 45 m |
  | Running (not crouched) | 8 m |
  | Landing from a jump | 6 m |
  | A knife swing | 4 m |

  So a grenade thrown far off draws them away, and crouching with the knife out is quiet.
- **Finding the way** (`server/survival/nav.rs`). The arena is a grid of half-meter cells,
  each holding the places a body could stand there (the ground, a ramp, a platform, the
  keep's roof), made from the level's colliders when the first run starts. A zombie walks
  between neighboring cells no more than a step apart, takes the ramps up, jumps down off a
  ledge up to 3 m high when that's the short way, and goes through a crack only while it's
  open. Everyone going the same way shares one map of distances to it (to a player, a noise,
  a door), and each walks straight for the farthest of the next few cells it can. One that
  gets nowhere for 2 seconds steps aside. Zombies step up what a person could, keep off the
  sides of ramps and platforms, and fall off anything higher. Where zombies die, the way gets
  dearer to walk for a while (half as dear every 30 s), so a doorway you hold gets walked
  round when there's another way in. `show_nav` draws the grid.
- **Kinds.** Each has its own two glowing dot eyes, so you can tell them apart at night,
  and its own way of moving: walkers limp and list with an arm hanging, runners lunge in a
  long stride with their arms flung out, brutes stomp, bloaters roll along on short legs, and
  leapers go about in a low, splayed crouch. Every kind is people (`avatar/physique.rs`):
  each has eight bodies, men and women of its own build in its own clothes (office wear,
  tracksuits, a brute's prison jumpsuit, a bloater's straining shirt, a crawler's rags), and
  every zombie is one of them (`survival/looks.rs`). A bloater's glowing boils are boxes on
  its belly (`Look::extras`). A brute's right arm is a club: it hangs and swings low as it
  plods, and strikes alone, raised over the shoulder and brought down as the blow lands
  (`Gait::club`, `Gait::plod`). Every zombie is hit where it's drawn: a person's hitbox is as
  tall as they are (1.6 to 2 m), with the head where theirs is; the bloater's is as round as
  its belly and set forward under it, and the leaper (1.1 m crouched) has its own. A hit rocks a zombie back and slows it for a moment (a brute hardly
  notices), and a headshot snaps its head back. The dead fall, settle, and after a while sink
  into the ground. Effects tint a zombie's body: orange burning, blue chilled, pale ice
  frozen.
- **Limbs.** Walkers, runners and brutes can be shot apart (`server/survival/limbs.rs`). A hit
  below the hips wears down that leg, and one out at the shoulder wears down that arm. A leg
  goes after damage of 35% of the zombie's health (a Glock round on a walker), an arm
  after 25% (one). Without a leg it drops and crawls on at 45% of its speed, hit low as a
  crawler is; without an arm it hits for 60%, and with neither it only bites, for 30%.
  Headshots and killing blows take nothing off. The limb falls where it came off and fades
  like a ragdoll. The numbers are in `config.rs` (`SURVIVAL_LEG_HEALTH` and on).

  | Kind | From wave | Health (before the 60%) | Speed | | Eyes |
  |---|---|---|---|---|---|
  | Walker | 1 | 80 | 2.2 m/s | Swings for 15 | Red |
  | Crawler | 3 | 35 | 3.4 m/s | Legless, low to the ground. Swings for 8. Aim low. | Red |
  | Bloater | 4 | 140 | 1.4 m/s | Bursts when it reaches you or is killed: up to 50 to players and zombies within 3 m, then gas that hurts anyone in it for 4 s. Pop it at range, ideally in a crowd. | Green |
  | Runner | 5 | 50 | 4.5 m/s | Swings for 10 | Yellow |
  | Leaper | 8 | 70 | 2.6 m/s | From 3.5 to 9 m away it crouches for 0.6 s, then leaps and lands on you for 30, a little more often each wave, up to twice as often. Sidestep the crouch. Claws for 12 up close. | Red |
  | Brute | 10 | 400 | 1.6 m/s | Swings for 35 | Purple |
- **Breathers.** When a wave is cleared there are 15 seconds before the next, 8 from wave 10
  on. Everyone gets a
  spare magazine for every gun they own and is offered three cards (see below).
- **Ammo is scarce.** Guns have the rounds they came with and what you find: a killed zombie
  sometimes drops an ammo box (a magazine for every gun you own; one in seven, as there are
  so many, and a point fewer in a hundred each wave down to 70% of that; an elite always drops
  one), and now and then a medkit (one in thirty-three: 35 health back, and it cures
  bites). Walk over it to take it.
- **No friendly fire.** Bots can play too, but don't count toward keeping a run alive.

## Bites

Every zombie blow that lands on you is a bite (`server/survival/infection.rs`). So is
pressing up against a zombie, at most every 1.5 s: zombies are solid, and you can't walk
through one or jump over it (each mob's body is a collider on the `Mob` layer, which stops
only your own character, `avatar/mob.rs`). And so is standing in a bloater's goo, every 2 s,
the first step at once: a bloater leaves a puddle every 1.8 m it walks, and a wide one where
it bursts (`server/survival/goo.rs`). The goo stays until the wave ends, the oldest drying
up past 96 puddles. Each bite
drains a point of health every 3 seconds, and they stack up to five, so five drain a point
every 0.6 s. The drain never takes your last point: it wears you down for the next blow
rather than downing you itself, and it stops while you're down. Bites last until the wave
ends, you take a medkit (one is picked up when you're bitten, even at full health), or you
get up again after going down. While bitten, green throbs in at the screen's edges, five
pips over your health count the bites, and the health bar turns green. Once you've been
bitten in a run, the Antibodies card can be offered: bites drain half as fast, and every
kill heals you 2. The game log says how many bites someone had when they went down. The
numbers are `SURVIVAL_BITE_SECS`, `SURVIVAL_MAX_BITES`, `SURVIVAL_TOUCH_*` and
`SURVIVAL_GOO_*` in `config.rs`.

## Zombie perks

From wave 5 zombies come with perks (`server/survival/perks.rs`; what each does, and the
words on its card, in `survival/perks.rs`). Each run draws an order at the start: the three
easy perks shuffled, then the three middle, then the two hard. Every fifth wave the next one
joins the run's pool, a red card under the wave banner names it, says what it does, how to
spot it and how to beat it, and about half of that wave has it. Any zombie may also come with
perks from the pool: the chance of one is 3% for each wave past the third, at most 60%, and
each further perk is half as likely as the last, up to three. A zombie with two or more is an
**elite**: a tenth bigger, with burning orange eyes, and it always drops ammo.

| Perk | Tier | Does | Look for | Beat it |
|---|---|---|---|---|
| Keen Ears | Easy | Hears noises 1.5× as far | Glowing ears | Shoot less, knife more |
| Frenzy | Easy | Swings a third faster below half health | Red hands | Finish what you start |
| Regrowth | Easy | Heals 3% a second after 3 s unhit, not while burning | Green glow on the chest | Keep the pressure on, or burn it |
| Armored | Middle | Never staggers, isn't shoved, and isn't slowed by chill (freezing still stops it) | Plates on the shoulders | Freeze it, or keep your distance |
| Virulent | Middle | Each blow is two bites | Sickly green mouth | Don't let it touch you |
| Volatile | Middle | Bursts into a small gas cloud when it dies | Yellow blisters | Kill it at range |
| Thick Skull | Hard | Body shots do half damage (grenades don't care) | A plate on the head | Aim for the head anyway |
| Rise Again | Hard | Gets up once, 3 s after dying, without the perk | Purple eyes | A killing headshot, or fire, keeps it down |

The marks are simple glowing shapes on the body's bones for now (`survival/marks.rs`). A
zombie waiting to rise again counts among the wave's zombies left, so the wave can't end
under it. The numbers are `SURVIVAL_PERK_*` and `PERK_*` in `config.rs`.

## Special waves

Wave 8, and every fifth wave after it, is special, in turn:

- **Rush** (8, 23, ...): runners only, at half health.
- **Brutes** (13, 28, ...): a third brutes, the rest walkers.
- **Blackout** (18, 33, ...): night falls and the lamps go out until the breather.

The wave banner says which, and the log names it.

## Going down

A hit that would kill you puts you on your knees instead. You can't move or shoot (unless you
took Last Stand), and zombies leave you alone. A teammate who holds **E** beside you for 3
seconds brings you back with 40 health. Nobody comes within 30 seconds and you bleed out: you
watch until the next breather, then come back with your cards and full health.

**The run ends when everyone is down at once.** Solo, that's the first time you go down. Ten
seconds later a new run starts from nothing.

## The cards

At each breather you're offered three cards; press **1**, **2** or **3** (or `pick 1`). Each
has its rarity's color in its bottom edge (gray, blue, gold) and shows what it gives: the
gun's own portrait, or an icon (from game-icons.net, in the ammo's color for ammo). Its foot
shows how far a gun's levels go, or which combo an ammo would make with what you have. If
you haven't chosen when the wave starts, you get the rarest card on offer.

Cards are only offered when they make sense: a level for a gun you own, the next level up,
ammo while you have a free slot. Medic, Rally and Last Stand wait until there's a teammate.
The three cards are of three different kinds (a gun, an upgrade, an ammo, a perk, a refill)
while there's a choice, and once you've added two guns more guns come up half as often.

| | Rarity | |
|---|---|---|
| **Guns** | Common | MP5, shotgun, AK, sniper, flintlock, grenades (two a wave) |
| **Level I** | Common | That gun's damage +30% |
| **Level II** | Rare | Magazine half again as big, reload a quarter faster |
| **Level III** | Legendary | Glock: fully automatic. MP5: no spread from moving. Shotgun: knocks zombies back. AK: spray tightens after 5 shots. Sniper: through 3 zombies. Flintlock: 8 balls a shot |
| **Ammo** | Rare | One slot (two with Twin Belt): Incendiary (they burn), Frost (they slow, and freeze solid after four hits), Shock (a hit arcs to 2 more), Piercing (through one zombie), Explosive Tip (a burst where it hits), Leech (hits heal you, headshots more) |
| **Twin Belt** | Legendary | A second ammo slot |
| **Perks** | Common to legendary | Juggernaut (+50 health), Quick Hands (reload and swap 40% faster), Deadeye (headshots +50%), Second Wind (get up by yourself, once a run), Scavenger (more ammo drops, and medkits), Medic (teammates near you heal), Rally (revive twice as fast, with more health), Barricade (fewer zombies through the crack nearest you), Butcher (knife +50%, knife kills heal), Cluster (grenades burst into bomblets), Last Stand (shoot while down), Bandolier (ammo boxes give half again), Fleet Foot (run 15% faster), Antibodies (bites drain half as fast, kills heal 2; offered once you've been bitten) |
| **Refills** | | Supplies (two spare magazines for every gun), offered when you're down to your last magazine of some gun, and Patch Up (full health), offered below half health. Both also fill in when little else is left |

Legendaries appear from wave 6 and get likelier each wave after.

### Combos

Two ammo types loaded together make a combo:

| Ammo | Combo | |
|---|---|---|
| Incendiary + Explosive Tip | Napalm | Bursts leave burning ground |
| Frost + Shock | Shatter | A frozen zombie killed bursts and hurts those around it |
| Incendiary + Frost | Thermal Shock | Hitting a zombie that's burning and chilled spends both for a big extra hit |
| Piercing + Shock | Rail | Arcs leap farther, to more zombies |
| Explosive Tip + Leech | Blood Bomb | Bursts heal teammates caught in them |
| Piercing + Incendiary | Tracer Fire | Fire burns longer and hotter |

The line under the wave count shows your loaded ammo and combo.

## Sounds

All made with `scripts/sounds.py` like the rest of the game's sounds. Zombies groan now and
then (a crawler drags itself instead), and a leaper screeches as it crouches to leap: that's
the warning to listen for. A zombie that spots someone groans loudly. You hear the nearest
zombies' feet, a stumbling shuffle or a body dragged, from where they are, so a horde coming
round the side can be heard before it's seen (at most six steps a second, the nearest first). A bloater bursting,
fire catching, ice forming and shock arcing are heard where they happen, from that side,
fading with distance. Everyone hears stone giving way where a crack opens, war drums when a
wave starts and a gong when it's cleared. You hear a blow land on you from the side it came
from, your heartbeat when you go down, chimes when someone is healed, a card being taken,
and an ammo box picked up.

## Console

| Command | |
|---|---|
| `mode survival` | Start a run, or start it over. |
| `pick <1\|2\|3>` | Take one of the cards on offer. |
| `revive <on\|off>` | Hold (or let go of) the revive key, E. |

These are for trying things out and for test scripts, and work when hosting or offline (not
yet for whoever runs an online game):

| Command | |
|---|---|
| `give_card <name>` | Take a card now, if it could be offered (`give_card Twin Belt`). |
| `zombie [walker\|runner\|brute\|crawler\|bloater\|leaper] [x z [y]] [body n] [calm] [still] [perk <name>]...` | A zombie now, 6 m in front of you or at x z (y up), going for the nearest player wherever they are. `body 0` to `body 7` picks which of its kind's bodies, so a script that aims at one hits the same body every run. `calm` makes it behave like one come through a crack: it heads for the keep and goes by what it sees and hears. It walks straight at its kind's pace, unlike the weaving horde, so a script can aim down its way. `perk thick_skull` gives it a perk, as many times as you like. `still` makes it stand where it's put and never swing, to walk into. |
| `wave <n>` | Clear the zombies and start wave n now, with its perks and its special, if it has one. |
| `wave_size <n\|off> [steady]` | Every wave from the next brings n zombies, however many are playing. `steady` makes them walk straight, at their kind's pace, and come through 1.1 s apart, for a script that shoots them down their way in turn. `off` for the usual size. |
| `noise <x> <z> [radius]` | A loud noise there, heard within `radius` meters (30 if not given). |
| `show_nav` | Draw the grid zombies walk on near you (dots colored by height, jumps down in magenta) and a line to where each zombie is heading. Again to hide it. |
| `next_wave` | End the breather now. |
| `end_wave` | Clear the wave's zombies now. |
| `bite [n]` | n zombie bites on you now (1 if not given; five at most). |
| `medkit [x z]` | A medkit at your feet, or at x z. |
| `offer <card>, <card>[, <card>]` | Offer these cards now (`offer Shotgun, Frost, Hair Trigger`). |

Probe values for scripts: `survival` (`none`, `breather`, `wave`, `over`), `wave`, `zombies`
(left this wave), `cracks` (open), `fallen` (0 up, 1 down, 2 bled out), `bleed`, `offer`,
`cards`, `card_names`, `owned`, `spare` (spare rounds for the gun in hand, -1 unlimited),
`helping` (a downed teammate is in reach), `team_down`, `team_out`, `bites` (yours),
`infected` (players with bites), `zombie_near` (meters), `goo` (puddles),
`burning`, `chilled`, `frozen`, `crawling`, `leaping`, `tells` (zombies crouched to leap),
`lost_limbs` (limbs the living zombies have lost), `severed` (limbs lying about),
`zombie_top` (the highest zombie's collider center; 0.9 on the ground), `zombie_hover`
(the longest any zombie has gone with its feet off the ground, not leaping, in seconds),
and `arcs`, `bursts`, `fires`, `heals`, `gases` (effects seen so far). When hosting or
offline also: `mind_advance`, `mind_drift`, `mind_investigate`, `mind_hunt`, `mind_frenzy`
(zombies thinking each; `frenzy` is the `zombie` command's), `spot_dist` (how far the
nearest zombie looking into a noise is from it), `noises` and `heard` (noises made, and
zombies that heard one), `nav_nodes` (places to stand on the grid), `nav_fields` (maps of
the way somewhere made so far), `zombies_up` (zombies on their feet now) and `clumped` (pairs
of a kind within a meter of each other); for perks, `perk_pool` (how many the run has),
`perk_names` (`keen_ears,frenzy`, or `none`), `perk_keen_ears` and so on (zombies up with
each), `elites`, `risers` (waiting to get up), `special` (0 none, 1 rush, 2 brutes, 3
blackout), `zombie_hurt` and `zombie_stagger` (the most hurt zombie's lost health, and 1 if
it's staggering). And `zombie_steps`: zombie footsteps heard so far; `perk_card`: the perk
on the card showing, or `none`.

## Where it lives

The mode is contained: the rest of the game knows nothing of zombies or cards.

| | |
|---|---|
| `src/server/survival/` | The rules: `mod.rs` (the run, the mode switch), `loadout.rs` (what a player's cards give them: weapons, rounds, mods, and the `Build` the other systems read), `commands.rs` (the test commands), `waves.rs` (phases and sizes, unit tested), `zombies.rs` (the kinds, spawning, minds, walking, attacking), `nav.rs` (the grid and the ways across it, unit tested), `hearing.rs` (who hears what), `perks.rs` (which perks join a run, rolling them, and Regrowth, Rise Again and Volatile, unit tested), `infection.rs` (bites, touch bites and their drain), `goo.rs` (the bloater's goo), `limbs.rs` (shooting limbs off), `kinds.rs` (the leaper's leap, the bloater's burst and gas), `status.rs` (burning, chill, frozen), `effects.rs` (ammo, combos, perks on a hit), `downed.rs`, `drops.rs`, `draft.rs` |
| `src/survival/` | Shared and client: `cards.rs` (the card table and what a hand adds up to, unit tested), `cracks.rs` (which breaches the cracks are, the doors, opening breaches), `protocol.rs` (wire types), `looks.rs` (each kind's bodies, eyes and gait, the bloater's boils), `draft_ui.rs` (the cards), `art.rs` (the cards' icons), `bites.rs` (being bitten, on the HUD), `perks.rs` (each zombie perk: name, tier, card text), `marks.rs` (perks drawn on the body, elites' size), `perk_card.rs` (the new-perk card), `sounds.rs` (what plays when), `hud.rs`, `scene.rs` (broken breaches, pickups, goo, effect tints, flashes, gas), `mod.rs` (keys, limits, probe) |
| `src/config.rs` | `SURVIVAL_*`: wave size, breather lengths, drop rates, bleed-out, revive, how long zombies stay quiet, hunt unseen and look round; wave size and growth, the extra per player, the horde's health, each zombie's pace and lane; `NOISE_*`: how far each noise carries |
| `src/server/noise.rs` | The `Noise` message any mode can hear: shots, knife swings, explosions, running and landing |

It uses the core's general hooks, which any mode can: `Rules` (respawns, friendly fire,
dummies, player ragdolls), `ModeChange` and `Died`, `Kit` (owned weapons and finite ammo),
`WeaponMods` (damage, magazine, reload, pierce, pellets, full auto...), `Mob` and `mob_look`
(enemies drawn with the player skeleton), `HitLanded` and `Boom` (react to hits and blasts),
`blast()`, `MoveLimits` (speed, jumping, kneeling, pose flags), `MenuKeys` and
`Arsenal::locked`.

## Add a card

1. Add a line to `CARDS` in `src/survival/cards.rs` with a name, a line of text, a rarity and
   an `Effect`. A new perk is a new `Perk` variant; new ammo, a new `Ammo` variant (and a
   `Combo` if it pairs with one).
2. Say when it may be offered in `Build::eligible`.
3. Make it do something: what it changes about weapons goes in `mods_of`
   (`src/server/survival/loadout.rs`); what happens on a hit goes in `effects.rs`; anything else
   reads the player's `Build` where it applies (`downed.rs` for Rally, `drops.rs` for Scavenger).
4. Try it with `give_card`, and add a part to `tests/harness/survival_cards.cfg`.

## What the tests can't tell you

The scenarios (`survival.cfg`, `survival_down.cfg`, `survival_cards.cfg`,
`survival_kinds.cfg`, `survival_infection.cfg`, `survival_contact.cfg`, `survival_perks.cfg` and the `survival_coop_*` pair) check that waves, cracks, going down, reviving, bleeding out, bites, solid zombies, goo, the
draft, the ammo effects, each zombie perk and the special waves work. They can't tell you whether the difficulty curve is fun,
whether the cards are balanced, whether the bites' drain is paced right, how being blocked and
shoved by a crowd feels (and how it feels over a real network, where you bump into a zombie a
little behind where the server has it), whether perk marks
can be read at night or in a crowd, how dark a blackout feels, or how a horde feels and sounds with a real mouse.
