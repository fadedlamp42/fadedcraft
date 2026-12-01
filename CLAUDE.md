# fadedcraft: setup for agents

Everything an agent needs to install, run, test and change fadedcraft on an arbitrary machine. The README is for people; this file is the procedure.

## what it is

One Rust binary (`server/`) serves a JSON API under `/api` and the built React app (`web/dist`) at `/`. Mods come from Modrinth's public API (no key). Minecraft servers run as Docker containers from `itzg/minecraft-server`, one per server, each with a data directory under `$FADEDCRAFT_DATA/servers/<id>` and a published host port.

## requirements

| need | why | check |
| --- | --- | --- |
| Linux or macOS with Docker Engine (Docker Desktop works) | every server, including verification, is a container | `docker info` |
| the running user can reach the docker socket | the binary talks to `/var/run/docker.sock` directly | `docker ps` without sudo |
| Rust 1.85+ (`rustup`) | building `server/` | `cargo --version` |
| Node 20.19+ and npm | building `web/` | `node --version` |
| outbound https to api.modrinth.com, cdn.modrinth.com, meta.fabricmc.net, maven.neoforged.net, files.minecraftforge.net, piston-data.mojang.com | resolving mods and installing servers | |
| ~3 GB free RAM per running server (the default `FADEDCRAFT_SERVER_MEMORY`) | each verification boots a real server | `free -g` |

Windows: run it inside WSL2 with Docker Engine installed in the distro (not Docker Desktop's WSL integration, which also works but is heavier). Game ports published in WSL are reachable from Windows on `localhost`, and from other machines only via the distro's own address (e.g. its Tailscale IP) or a `netsh interface portproxy` rule.

## install from scratch (Debian/Ubuntu)

```bash
# docker engine, and docker without sudo (log out and back in, or use `sg docker -c ...`)
curl -fsSL https://get.docker.com | sudo sh
sudo usermod -aG docker "$USER"

# rust and node
curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
sudo apt-get install -y build-essential pkg-config nodejs npm   # or node via nvm/mise if the distro's is older than 20.19

git clone https://github.com/fadedlamp42/fadedcraft ~/code/fadedcraft
cd ~/code/fadedcraft
(cd server && cargo build --release)
(cd web && npm ci && npm run build)

# pre-pull the server images so the first verification is not a 600 MB download
docker pull itzg/minecraft-server:java21 && docker pull itzg/minecraft-server:java17

FADEDCRAFT_WEB=web/dist ./server/target/release/fadedcraft   # then open http://localhost:8425
```

## run it as a service (systemd user unit)

```bash
mkdir -p ~/.config/systemd/user
cp deploy/fadedcraft.service ~/.config/systemd/user/
printf 'FADEDCRAFT_PUBLIC_HOST=%s\n' "$(hostname -I | awk '{print $1}')" > ~/.config/fadedcraft.env
systemctl --user daemon-reload && systemctl --user enable --now fadedcraft
loginctl enable-linger "$USER"        # keep it running with nobody logged in
journalctl --user -u fadedcraft -f    # logs
```

The unit assumes the checkout lives at `~/code/fadedcraft`; edit its paths otherwise. It starts the binary through `sg docker` so a user manager started before `usermod -aG docker` still reaches the socket.

## configuration (environment)

| variable | default | meaning |
| --- | --- | --- |
| `FADEDCRAFT_LISTEN` | `0.0.0.0:8425` | http address |
| `FADEDCRAFT_DATA` | `~/.local/share/fadedcraft` | sqlite database and every server's world |
| `FADEDCRAFT_WEB` | `web/dist` | built web app; relative to the working directory |
| `FADEDCRAFT_FIRST_PORT` | `25565` | first game port handed out; later servers count up |
| `FADEDCRAFT_PUBLIC_HOST` | `/etc/hostname` | the host shown in join addresses |
| `FADEDCRAFT_SERVER_MEMORY` | `3G` | default jvm heap per server |
| `FADEDCRAFT_CONTACT` | repo url | contact string in the Modrinth user agent (Modrinth asks for one) |
| `RUST_LOG` | `fadedcraft=info` | log filter |

## verify an install

```bash
curl -s localhost:8425/api/health                       # {"ok":true,...}
(cd server && cargo test)                               # unit tests, no network
(cd web && FADEDCRAFT_URL=http://localhost:8425 npx playwright install chromium && \
  FADEDCRAFT_URL=http://localhost:8425 npx playwright test)   # full ui journey, real docker + modrinth, ~3 min
```

The Playwright suite creates packs, boots them, hosts one, and proves a mismatched pack is caught; it writes the README screenshots to `docs/screenshots/` and leaves its packs behind (delete them in the ui).

## develop

- `cd server && cargo run` with `FADEDCRAFT_WEB` unset serves only the api; `cd web && npm run dev` serves the ui on :5180 and proxies `/api` to :8425.
- `cargo test`, `cargo clippy`, `npx tsc -b` must stay clean.
- the layout: `server/src/resolve.rs` (compatibility resolution, tested against fixtures in `resolve_tests.rs`), `changes.rs` (edits to revisions, diffs), `monitor.rs` (log classifier: phases, fatal patterns), `ping.rs` (server list ping), `docker.rs` + `hosting.rs` (containers and their live state), `verify.rs` (boot a revision, record the verdict), `import.rs` (modrinth modpacks), `mrpack.rs` (export).
- a new fatal log pattern goes in `FATAL_PATTERNS` in `monitor.rs` with a test using the real line.

## troubleshooting

- **"docker is not reachable"** at startup: the user cannot open the socket. `docker ps` must work as that user.
- **verification fails with a network error during install**: retried automatically (3 attempts); repeated failures mean Modrinth or a CDN is unreachable from the host.
- **"the java version is too old"**: the image tag comes from `docker::java_tag`; a new Minecraft version needing newer Java means updating that table.
- **a pack verifies but players cannot join from another machine**: the port is published on the host running fadedcraft; check its firewall, and on WSL see the Windows note above.
- **CurseForge**: not supported yet. Its API needs an approved key, and some files are only downloadable by hand; Modrinth covers the rest.
