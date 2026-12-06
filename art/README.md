# Art references

Concept sheets for the zombies, and the outlines cut from them. Only the bloater is
still modeled to match its sheet; the other kinds are people built from a few numbers
(`src/avatar/physique.rs`, `src/survival/looks.rs`), and their sheets are kept as
references for their look.

- `concepts/<kind>.jpg`: one row of four views, as the sheets are drawn: front, left side
  (facing the picture's left), back, three-quarter. The runner's side view faces the
  picture's right, so its outline is `runner_right` (`--views front,right,back,three`). Generated as concept art, then the
  bloater is built in code to match (`src/survival/forms.rs`).
- `ref/<kind>_<view>.png`: each view's outline, cut out by `scripts/ref-masks.py`.
  `fit <kind>` in the game scores the model against them (`src/debug/fit.rs`), and
  `tests/harness/fit.cfg` holds a floor under each score.

To add a kind: save its sheet row as `concepts/<kind>.jpg`, run
`scripts/ref-masks.py art/concepts/<kind>.jpg --check`, look at `ref/<kind>_check.png`
(a light shirt on the light backdrop can lose a bite), and delete the check image. A dark
figure whose black parts come out missing wants `--dark 35` (the crawler and leaper were cut
with it).

Then tune it in the game: `gait <kind> lean 0.5 squat 0.2` and `fit <kind> front left back
walk 0` after each, a row of them in one script, and look at the best with `inspect` before
keeping it. A high score from a broken pose is easy to find (legs folded into the body
cover a crouched outline well), and a body must stay inside its hitbox (`fit_height`).

## Card icons

The cards' icons are from [game-icons.net](https://game-icons.net), under
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). `icons.txt` says which icon each
card uses and who made it: Lorc, Delapouite, Skoll, Sbed, Zeromancer and others there.
`scripts/card-icons.sh` renders them white into `assets/icons/`, where the game picks them
up at build time (`src/survival/art.rs`). To change one, edit `icons.txt`, run the script,
and look at `tests/harness/card_icons.cfg`'s screenshots.
