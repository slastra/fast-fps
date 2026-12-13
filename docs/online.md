# Playing online

On a LAN, one player hosts and the others join (`host`, `connect`). Online, nobody has to host:
a server runs the games, and a lobby on it lists them and starts new ones.

```
your game                       the server (one Docker container)
  games / create / join  ──HTTPS──>  lobby          lists games, starts them,
                                       │             hands out tickets
                                       ├─ fast-fps --dedicated --port 27100   one game
  connect with the ticket ──UDP────>   ├─ fast-fps --dedicated --port 27101   another
                                       └─ ...
```

- **The lobby** (`lobby/`) is a small web service with no Bevy in it. `create` asks it to start
  a game; it starts a headless game server for it on a free UDP port. `join` asks it for a
  ticket into a game.
- **A game** is the game's own server code running headless (`fast-fps --dedicated`,
  `src/dedicated.rs`), one process per game. It shuts itself down after two minutes with
  nobody in it, and the lobby forgets it.
- **A ticket** is a netcode connect token, signed with a key the lobby and its games share
  (`FASTFPS_KEY`). A game started by the lobby turns away anyone without one, so the only way
  in is through the lobby. A ticket is good for 30 seconds.
- **Whoever creates a game runs it.** `mode`, `bot`, `bot_do` and `bot_duel_aim` work for them
  as if they were hosting: their game sends the command to the server, which runs it and
  sends back what it printed (`src/net/admin.rs`, `src/server/admin.rs`). If they leave, the
  player who has been there longest takes over.
- **The lobby also serves the browser version** of the game at `/` (`WEB_ROOT`, see
  [web.md](web.md)), so `https://fps.lastra.us/` is a page you can play in.
- **Browser players join over WebTransport.** A browser has no UDP, so each game also listens
  on a second port (its own plus 100: 27200-27207) for WebTransport, which is QUIC, so still
  UDP underneath. Native players stay on plain UDP, and both kinds of player share one game:
  one netcode server with two sockets (`src/net/transport.rs`).
  - WebTransport needs TLS. Each game makes its own self-signed certificate when it starts
    (good for two weeks; games never live that long) and reports its SHA-256 hash to the
    lobby. A browser's ticket carries that hash, and the browser trusts the certificate by
    it (`serverCertificateHashes`), so no certificate authority or proxy is involved.
  - The ticket also names socket 1 (WebTransport) instead of socket 0 (UDP), and the address
    to connect to. `create` and `join` ask for `"transport": "webtransport"`; the game does
    that by itself in a browser.
- **Versions must match.** The lobby asks the game program which protocol it speaks, and a
  player whose game was built from different code is told to update it, instead of failing to
  connect.

## Playing

The menu is up when the game starts and after leaving a game; M brings it back. It lists the
lobby's games (refreshed every 8 seconds while it's up), with their mode, players and the wave
a survival game is on, and a Join on each. The tiles on the right start a game, named after
you. Play offline starts survival on your own machine, LAN game lists games on this network
(not in a browser), and the name field top right is the `name` command. Every button runs the
console command below, and what that command says shows under the list for a few seconds.

Or in the console:

```
games                   list the games
create duel Fast hands  start a game (ffa, duel or survival, then an optional name) and join it
join fast               join by name, or the start of it, or by number
lobby                   show which lobby the game uses
lobby <url>             use another one (saved)
```

## Running a lobby

### On your own machine

```sh
cargo build --workspace
FASTFPS_KEY=$(openssl rand -hex 32) LOBBY_ADDR=127.0.0.1:8099 \
  FASTFPS_BIN=target/debug/fast-fps \
  LD_LIBRARY_PATH=target/debug/deps:target/debug:$(rustc --print target-libdir) \
  target/debug/lobby
```

Then in the game: `lobby http://127.0.0.1:8099`, `create`. (`LD_LIBRARY_PATH` is only for a
dev build, which links Bevy as a shared library. A release build doesn't need it.)
`scripts/harness.sh -L` does all this for the test scenarios.

### In Docker

The `Dockerfile` builds the game (headless use only; it never opens a window) and the lobby
into one image:

```sh
docker build -t fast-fps-server .
docker run -e FASTFPS_KEY=$(openssl rand -hex 32) -e PUBLIC_HOST=<address players use> \
  -p 8080:8080 -p 27100-27107:27100-27107/udp -p 27200-27207:27200-27207/udp fast-fps-server
```

| Variable | |
|---|---|
| `FASTFPS_KEY` | 64 hex characters. Keep it secret: anyone with it can make tickets. Required. |
| `PUBLIC_HOST` | The address players reach the games at: the server's public IP or a name for it. Tickets name it, and games check they do. Default `127.0.0.1`. |
| `GAME_PORTS` | The UDP ports for games, one game each. Default `27100-27107`, so at most 8 games. |
| `LOBBY_ADDR` | Where the lobby listens for HTTP. Default `0.0.0.0:8080`. |
| `FASTFPS_BIN` | The game program. Default: `fast-fps` next to the lobby. |
| `GAME_IDLE` | Seconds an empty game lasts. Default: the game's own `IDLE_SECS` (120). |
| `WT_PORT_OFFSET` | Browser players reach a game on its port plus this, over WebTransport. Default `100` (so `27200-27207`); `off` turns browser play off. |
| `WEB_ROOT` | The browser version to serve at `/`. Default: `web` next to the lobby. |

Put the lobby behind HTTPS (a reverse proxy such as Dokploy's Traefik). The game ports (both ranges)
are UDP and must be published directly, not through the proxy, and open in the server's
firewall.

### How fps.lastra.us is hosted

- `.github/workflows/server-image.yml` builds the image on every push to `master` and
  publishes it as `ghcr.io/slastra/fast-fps-server` (`latest` and the commit's hash). The
  Dockerfile builds the dependencies in a layer of their own, which later builds reuse, so
  only the first build compiles all of Bevy.
- Dokploy on the Hostinger box (179.236.94.150, project `lastra`, app `fast-fps-server`) runs
  that image: the lobby on port 8080 behind its proxy at `https://fps.lastra.us`, and UDP
  27100-27107 (native players) and 27200-27207 (browser players, WebTransport) published
  straight to the host in host mode. Host-mode ports mean each deploy stops the old server
  before starting the new one. `FASTFPS_KEY` is set there as a secret, and `PUBLIC_HOST` is `fps.lastra.us`.
- With the `DOKPLOY_DEPLOY_URL` repository secret set (the app's deploy webhook), the workflow
  tells Dokploy to redeploy after each build, so the server always matches `master`. A player
  whose game is older is told to update it.
- Both UDP ranges are open in the server's ufw (`ufw route allow`, since Docker publishes them). The DNS record is not proxied by Cloudflare,
  since the game ports must reach the host directly.

### The game log

Each game the lobby starts prints a log, which the lobby passes on with the game's number
(`[game 1] ...`), so it ends up in the container's log. Besides joins, leaves and the kill
feed, the rules write a line for what's worth knowing after a session (`server/log.rs`), and
every 30 seconds a status line says how each player is connected (ping, packet loss, and what
the server sends them a second) and how long the server takes over a frame:

```text
[game 1] log 00:05 wave 1: 3 zombies (walker 3), 1 crack, 1 player up
[game 1] log 00:11 wave 1 cleared after 0:05: kills shaun#0 3 (3 head); limbs 0; downs 0, revives 0, bled out 0
[game 1] log 00:17 shaun#0 takes Bandolier
[game 1] log 00:30 status shaun#0 25ms 0.0% 21KB/s 100hp; tick 3.9ms avg 15.4 max
[game 1] log 00:40 shaun#0 down to a walker in wave 2
[game 1] log 00:40 run over at wave 2 after 0:39
```

Times count from the game's start. Players are named with the order they joined in
(`shaun#0`), since several may still be called "player". For fps.lastra.us:

```sh
ssh root@179.236.94.150 'docker service logs --since 2h -t --raw fast-fps-server-oo1d7e' | grep 'game'
```

### Keeping a big horde in sync

A survival wave can put 90 zombies on the field, and every one moves every tick. Three things
keep that from swamping anyone's connection or spoiling their aim:

- **Mobs are sent small, and by priority** (`server/netmob.rs`). A mob's position goes out as
  a `MobState` of about 11 bytes, not its 33-byte `Pose`. Each tick at most
  `NET_MOB_BUDGET` mobs are brought up to date, the ones owed it most first: a zombie near a
  player earns more each tick than a far one, and one that starts a swing goes at once. With
  90 zombies a client gets about 20 to 30 KB/s, where sending everything every tick cost
  190 KB/s; on 2026-12-07 that much made two players' pings climb past 2 seconds from wave 6.
- **Clients draw mobs a moment in the past** (`avatar/interp.rs`): `NET_INTERP_SECS` behind
  the newest server tick heard, between the two states around that moment, so a late or lost
  packet doesn't show. Other players are still eased toward their latest pose.
- **Shots are judged where the shooter saw the mobs** (`server/lagcomp.rs`). Each shot says
  which server tick the client was drawing; the server keeps where each mob was over the last
  `NET_UNLAG_SECS` and tests the shot against them then. Without it a running zombie is half
  a meter from where you aimed by the time your shot arrives. `sv_unlag 0` turns it off (for
  tests). Players and dummies are judged where they are.

A zombie's blow is still judged where the zombie really is, so one can land while it looks a
little short of you: by the drawing delay plus half your ping.

`tests/harness/net_horde_*.cfg` measures a client's traffic with 90 zombies, and
`net_unlag_*.cfg` shoots at runners crossing the yard with and without the rewind.

### Limits

- One new game per address every 10 seconds, at most one per game port, 16 players a game.
- Game names are cut to 24 printable characters.
- The lobby trusts `X-Forwarded-For` for the caller's address, so it should only be reachable
  through the proxy.

## Not covered by the tests

`tests/harness/online_*.cfg` runs the lobby, a game and two players on one machine.
`online_menu_*.cfg` does it through the menu's buttons (`menu_press`), which is the same path a
click takes, but the clicking, hovering and typing a name with a real mouse and keyboard are
not tested. Latency, packet loss and players' home routers on the real internet are not tested:
the `net_*` scenarios run over localhost, so they show the drawing delay and the traffic but
not a real ping, Wi-Fi, or a connection that can't carry what's sent.
