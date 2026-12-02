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
| `FADEDCRAFT_PUBLIC_LABEL` | `Join address` | what the ui calls the public host's address ("Tailscale", "Internet") |
| `FADEDCRAFT_LAN_ADDRESS_FILE` | unset | a file holding this machine's home-network address; when set, servers show a second join address (see "players on the home network") |
| `FADEDCRAFT_BACKUP_REMOTE` | unset | rsync destination for world backups, e.g. `rack:backups/fadedcraft`; unset keeps backups on this machine only |
| `FADEDCRAFT_BACKUPS` | `~/.fadedcraft/backups` | where world backups go, one folder per server named `<server-name>-<id>`; outside the data directory so they are easy to find and carry |
| `FADEDCRAFT_BACKUPS_KEPT` | `12` | backups kept per server, locally and on the remote |
| `RUST_LOG` | `fadedcraft=info` | log filter |

## players on the home network (Windows + WSL2)

WSL2 is behind its own NAT: a game port published inside WSL reaches Windows on `127.0.0.1` but not other machines. `deploy/windows-lan.ps1` forwards the game ports from the PC's home-network address to `127.0.0.1` (`netsh interface portproxy`), opens them in the firewall for the local subnet only, and writes the address to `C:\ProgramData\fadedcraft\lan-address`. Install it once from an elevated PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File deploy\windows-lan.ps1 -Install   # 25565-25584 by default; -FirstPort/-Count to change
```

It registers the scheduled task "fadedcraft LAN forward" (SYSTEM, at startup and every 30 minutes, so a new DHCP address is followed). Then point fadedcraft at the address file: `FADEDCRAFT_LAN_ADDRESS_FILE=/mnt/c/ProgramData/fadedcraft/lan-address` in `~/.config/fadedcraft.env`. Check from another machine with any server list ping to `<lan address>:25565`.

## backups

With `FADEDCRAFT_BACKUP_REMOTE` set, every backup is copied with `rsync -a --mkpath` (rsync 3.2.3+ on both ends) and the remote is trimmed to `FADEDCRAFT_BACKUPS_KEPT` per server over `ssh`. The user running fadedcraft needs non-interactive ssh to that host (`ssh -o BatchMode=yes <host> true` must succeed). Backups live in `~/.fadedcraft/backups/<server-name>-<id>/<timestamp>_<reason>.tar.gz` (`FADEDCRAFT_BACKUPS` moves them) and survive deleting the server.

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
- `cargo test`, `cargo clippy`, `npx tsc -b` and `npm run test-storybook` must stay clean.
- **storybook** (`cd web && npm run storybook`, http://localhost:6006) shows every shared component and whole pages against fixture data, no server needed. `src/storybook/fixtures.ts` holds api answers typed against `api.ts`; `src/storybook/mockApi.ts` answers `fetch` from a story's `parameters.api` and routes it via `parameters.route`. Every story is also a test (`npm run test-storybook`, headless chromium through vitest); its `play` function is the interaction test. New ui goes in as a story first, and a ui bug gets a story whose play function fails on it: `Term.stories.tsx` checks with `document.elementFromPoint` that the glossary tooltip is painted on top of neighbouring cards and stays inside the viewport, which failed on the old in-card tooltip.
- the layout: `server/src/resolve.rs` (compatibility resolution, tested against fixtures in `resolve_tests.rs`), `changes.rs` (edits to revisions, diffs), `monitor.rs` (log classifier: phases, fatal patterns), `ping.rs` (server list ping), `docker.rs` + `hosting.rs` (containers and their live state), `verify.rs` (boot a revision, record the verdict), `import.rs` (modrinth modpacks), `mrpack.rs` (export).
- more of the layout: `targets.rs` (which loader runs which versions, from each loader's metadata service), `properties.rs` (server.properties: lossless parse, schema, validation), `files.rs` (the config file editor's allowed places and parse checks), `lifecycle.rs` (console commands over rcon, announced countdowns), `backups.rs`, `diagnose.rs` + `diagnose_rules.rs` + `diagnose_mods.rs` (failure classes: pattern, plain explanation, fixes), `autofix.rs` (applying fixes; the supervisor that repairs and reboots hosted servers), `api_server_config.rs` (settings, files, backups routes).
- a new fatal log pattern goes in `FATAL_PATTERNS` in `monitor.rs` with a test using the real line. a failure fadedcraft can explain or repair is a rule in `diagnose_rules.rs` (environment: memory, java, ports, downloads) or `diagnose_mods.rs` (a particular mod), with a test in `diagnose_tests.rs` using the line exactly as the loader prints it. fixes that change what the person chose (removing a mod, restoring a world) are never `automatic`.
- fadedcraft owns `server.properties` (itzg gets `SKIP_SERVER_PROPERTIES=true`); `hosting::launch` writes the managed keys (port, rcon) before every start, and every start recreates the container, so a changed memory, java or port always applies.

## troubleshooting

- **"docker is not reachable"** at startup: the user cannot open the socket. `docker ps` must work as that user.
- **verification fails with a network error during install**: retried automatically (3 attempts); repeated failures mean Modrinth or a CDN is unreachable from the host.
- **"the java version is too old"**: the image tag comes from `docker::java_tag`; a new Minecraft version needing newer Java means updating that table.
- **a pack verifies but players cannot join from another machine**: the port is published on the host running fadedcraft; check its firewall, and on WSL see the Windows note above.
- **a server crashes and autofix does nothing**: the console says why (`[fadedcraft] autofix: ...`): it is off for that server, the failure is not one it recognizes, or it already made 5 repairs in a row. The server page shows the diagnosis and the manual fixes either way.
- **console commands fail with "the server is not running"** or an rcon error: commands go through `rcon-cli` inside the container with the password fadedcraft wrote into server.properties; a server created before 0.2 gets one at the next fadedcraft start and needs one restart.
- **backups stay local**: the backups tab shows the last copy's error; usually ssh to the remote prompts (fix the key) or rsync is older than 3.2.3 (`--mkpath`).
- **CurseForge**: not supported yet. Its API needs an approved key (applied for), and some files are only downloadable by hand; Modrinth covers the rest.
