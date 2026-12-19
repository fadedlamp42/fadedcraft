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
# the client half of verification (see "the client half of verification")
docker build -t fadedcraft-client-test:latest deploy/client-test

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
| `FADEDCRAFT_AI_KEY` / `FADEDCRAFT_AI_KEY_FILE` | unset | DeepSeek key for Fade (or a file holding it, preferred: it never lands in a unit file); unset means no AI anywhere |
| `FADEDCRAFT_AI_MODEL` | `deepseek-v4-pro` | the model Fade chats through, thinking off (`fade_model.rs` holds each model's prices and whether it reads images) |
| `FADEDCRAFT_AI_SMALL_MODEL` | `deepseek-flash` | the model for the small jobs around the chat: running summaries, thread names, reading screenshots (the big model takes no images) |
| `FADEDCRAFT_AI_DAILY_CAP_USD` | `5.0` | dollars Fade may spend per UTC day; past it he says he is tired and sends nothing. the heaviest day so far (12-15, 193 rounds) is about $2.50 at the big model's prices |
| `FADEDCRAFT_CLIENT_TEST_IMAGE` | `fadedcraft-client-test:latest` | image for the client half of verification; `off` turns client checks off, a missing image skips them with that reason |
| `FADEDCRAFT_CLIENT_TEST_MEMORY` | `12g` | the client container's hard memory cap (no swap) |
| `FADEDCRAFT_CLIENT_TEST_CACHE` | `~/.fadedcraft/client-test` | headlessmc's state, the shared minecraft directory and the downloaded-file cache |
| `FADEDCRAFT_EXA_KEY` | unset | Exa api key for Fade's `web_search` tool; unset means the tool is not described to him and nothing contacts Exa |
| `FADEDCRAFT_SOURCE` | the working directory | the git checkout Fade's `list_code` / `search_code` / `read_code` read (tracked files only); not a git checkout means no code tools |
| `RUST_LOG` | `fadedcraft=info` | log filter |

## players on the home network (Windows + WSL2)

WSL2 is behind its own NAT: a game port published inside WSL reaches Windows on `127.0.0.1` but not other machines. `deploy/windows-lan.ps1` forwards the game ports from the PC's home-network address to `127.0.0.1` (`netsh interface portproxy`), opens them in the firewall for the local subnet only, and writes the address to `C:\ProgramData\fadedcraft\lan-address`. Install it once from an elevated PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File deploy\windows-lan.ps1 -Install   # 25565-25584 by default; -FirstPort/-Count to change
```

It registers the scheduled task "fadedcraft LAN forward" (SYSTEM, at startup and every 30 minutes, so a new DHCP address is followed); `-Uninstall` removes the task, the forwards, the firewall rule and the address file when fadedcraft leaves the PC. Then point fadedcraft at the address file: `FADEDCRAFT_LAN_ADDRESS_FILE=/mnt/c/ProgramData/fadedcraft/lan-address` in `~/.config/fadedcraft.env`. Check from another machine with any server list ping to `<lan address>:25565`.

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
- every page sets the browser tab title with `useTitle` (`web/src/title.ts`): "<subject> - fadedcraft"; a pack page includes the revision on screen ("Aged r16 - fadedcraft"), the same way an exported .mrpack's profile name does (`mrpack::index`). Packs are renamed in place on their page (`PATCH /api/packs/{id}`).
- **phone first**: every page is designed at phone size first. `components/Shell.tsx` is the frame (bottom tab bar under 768px, sidebar above). `src/storybook/phone.ts` holds the viewports and `expectPhoneFriendly()`, which fails a story when anything runs past the right edge or a tappable element is under 44px; `pages/phone.stories.tsx` renders every page in the frame at phone size. New UI gets a phone story.
- **storybook** (`cd web && npm run storybook`, http://localhost:6006) shows every shared component and whole pages against fixture data, no server needed. `src/storybook/fixtures.ts` holds api answers typed against `api.ts`; `src/storybook/mockApi.ts` answers `fetch` from a story's `parameters.api` and routes it via `parameters.route`. Every story is also a test (`npm run test-storybook`, headless chromium through vitest); its `play` function is the interaction test. New ui goes in as a story first, and a ui bug gets a story whose play function fails on it: `Term.stories.tsx` checks with `document.elementFromPoint` that the glossary tooltip is painted on top of neighbouring cards and stays inside the viewport, which failed on the old in-card tooltip.
- the layout: `server/src/resolve.rs` (compatibility resolution, tested against fixtures in `resolve_tests.rs`), `changes.rs` (edits to revisions, diffs), `monitor.rs` (log classifier: phases, fatal patterns), `ping.rs` (server list ping), `docker.rs` + `hosting.rs` (containers and their live state), `verify.rs` (boot a revision, record the verdict), `import.rs` (modrinth modpacks), `mrpack.rs` (export).
- more of the layout: `targets.rs` (which loader runs which versions, from each loader's metadata service), `properties.rs` (server.properties: lossless parse, schema, validation), `files.rs` (the config file editor's allowed places and parse checks), `lifecycle.rs` (console commands over rcon, announced countdowns), `backups.rs`, `diagnose.rs` + `diagnose_rules.rs` + `diagnose_mods.rs` (failure classes: pattern, plain explanation, fixes), `autofix.rs` (applying fixes; the supervisor that repairs and reboots hosted servers), `api_server_config.rs` (settings, files, backups routes).
- a new fatal log pattern goes in `FATAL_PATTERNS` in `monitor.rs` with a test using the real line. a failure fadedcraft can explain or repair is a rule in `diagnose_rules.rs` (environment: memory, java, ports, downloads) or `diagnose_mods.rs` (a particular mod), with a test in `diagnose_tests.rs` using the line exactly as the loader prints it. fixes that change what the person chose (removing a mod, restoring a world) are never `automatic`.
- a config file changed through fadedcraft (the Files tab, `files/keys`, Fade's config cards) is recorded in `config_edits` and passed to itzg as `MODRINTH_OVERRIDES_EXCLUSIONS` at every launch (`docker::environment`), because itzg lays the pack's overrides over `config/` at every start: Aged's Distant Horizons settings went back to the pack's on the next boot (12-05). Change a mod's config while the server is stopped: mods like Distant Horizons write their in-memory config back on shutdown.
- fadedcraft owns `server.properties` (itzg gets `SKIP_SERVER_PROPERTIES=true`); `hosting::launch` writes the managed keys (port, rcon) before every start, and every start recreates the container, so a changed memory, java or port always applies.

## moving a world to another pack revision

A server stays on the revision it was started from; editing the pack never touches it. The server page's "Pack version" panel moves it, in three steps (`upgrade.rs`): the plan (`GET /api/servers/{id}/upgrade?revision=N`: the diff, plus `world_scan.rs` reading every region and player file for the namespaces of mods that would leave, with mod ids read from the installed jars); the preview (`POST /api/servers/{id}/preview`: a second server, `preview_of` set, with a copy of the worlds, config and settings but not mods, on its own port, autofix on, left running so people can join and look around); and the move (`POST /api/servers/{id}/move`: refused until the preview reached Done and the real server is stopped; backs up, moves to whatever revision the preview ended on, carries over memory/java the preview needed, removes the preview, starts). Deleting a server ends its preview.

## the client half of verification

After a revision's server boots, `client_check.rs` has a real client with the same pack join it and stay in for 45 s; the result is `Verification::client` (joined, failed with a reason, the client's crash report or log and its diagnoses, or skipped with why), shown as a second badge. `client_assets.rs` lists what would be a checkerboard for players: textures and models the joined client's log says it could not find (`missing_assets`), and art the pack's FancyMenu layouts point at that no mod jar, bundled jar, resource pack or `resources/` folder provides (`missing_menu_art`; a client joining straight in never draws the title screen, so its log cannot catch that). A whole namespace missing usually means the pack left a resource folder behind: Aged's exported pack lost `resources/aged`, its title screen art. `client_stage.rs` lays out the client like a launcher: every index file a client installs, sha1-checked through a cache in `$FADEDCRAFT_CLIENT_TEST_CACHE/files`, then `overrides/` and `client-overrides/`; the loader is pinned to the pack's own version by writing its launcher profile and libraries from the loader's metadata service. The client runs in `deploy/client-test` (headlessmc, offline, xvfb, headless: every mod and patch loads, nothing is drawn, so shader and rendering crashes are out of scope until one bites), on the verification server's network (`container:fadedcraft-<id>`, joining 127.0.0.1), with a hard memory cap and no swap. Verification servers run `online-mode=false` for the offline client. One check at a time. Fabric and Quilt only so far; Forge and NeoForge are skipped with that reason. Build the image once per machine:

```bash
docker build -t fadedcraft-client-test:latest deploy/client-test
```

A big pack (Aged, 259 mods) needs about 8 GB for the client: keep `FADEDCRAFT_CLIENT_TEST_MEMORY` at 12g or above, or set `FADEDCRAFT_CLIENT_TEST_IMAGE=off` on a machine without the room.

## player stats a removed mod left behind

Mods write player stats into each player's save (`world/playerdata/<uuid>.dat`, gzip NBT), and removing the mod does not undo them: after LevelZ left Aged, its owner still had max health 6 (three hearts) because LevelZ's `healthBase` was in her save. `players.rs` reads every player file with `fastnbt`, reports vanilla attributes whose base differs from vanilla (`VANILLA`) with the config line that most likely set it, and resets them: in the file when the player is offline (a copy is kept as `.dat.before-fadedcraft-reset`), by `attribute ... base set` when they are online, since the server would overwrite an edited file (`api_players.rs`, `GET /api/servers/{id}/players`, `POST .../players/reset`). The upgrade plan lists changed players and the move resets them while the world is stopped (`reset_player_stats`, on by default). Fade has `inspect_players`, `propose_reset_player_stats` and `propose_command` (one console command, shown exactly; not stop, op, ban, whitelist) in `fade_players.rs`, and may propose any `server.properties` key except the managed ones. `initial-enabled-packs` / `initial-disabled-packs` are only read at world creation; an existing world keeps its data packs in `level.dat`, and packs from removed mods drop out on their own.

## Fade investigates on his own

Read tools that never change a world, so Fade uses them without Apply: `fade_world.rs` has `read_server_log` (newest 4,000 followed lines, filtered), `inspect_world` (`world_facts.rs`: game rules and data packs from `level.dat`, each player's game mode, mined versus picked-up stats with the blocks that drop nothing by hand marked), `search_server_files` / `read_server_file` (mod jars' `data/`, data packs, configs; one config file through `files.rs`' allowed places), `query_console` (only commands `read_only_command` accepts: `data get`, `execute ... if`, `execute ... run <read-only>`, `gamerule <name>`, `list`...; no `store`) and `test_block_drop` (sets a block at 0 318 0 only if that is air, breaks it with `destroy`, reports the drop, removes it). `fade_mods.rs` has `get_mod_page` (the whole Modrinth page in 8,000-character pages, links, builds for a pack, the pinned build's changelog) and `search_pack_mods` (title, summary, categories and page text of every mod in a pack). Born on Aged, where "nothing drops" was blocks that drop nothing by hand and HT's TreeChop, which drops logs only when a tree falls.

## lag and rubberbanding

`performance.rs` gathers what explains a lagging server without touching the game: stalls ("Can't keep up! Running N ms behind") with whether Distant Horizons logged generation in the five minutes before and who the server saw "moving too quickly" then; the jvm's heap and garbage collection decoded from its hotspot performance file (`/tmp/hsperfdata_*`, copied out with docker's archive api; nothing attaches); the disk under the world (`/sys/dev/block/.../queue/rotational`) and the host's io pressure; and the settings that matter. `judge` turns that into findings and suggested key changes (sync-chunk-writes, Distant Horizons' generation distance, update radius and thread ratio, view distance). Fade calls it as `measure_performance` and proposes `server.properties` changes with `propose_server_settings` and mod config changes with `propose_config_change`, which sets named keys line by line (`config_keys.rs`, toml/json/properties) through `POST /api/servers/{id}/files/keys`, with the file editor's parse check and undo history. Born on Aged (12-05): rubberbanding that looked like memory (4 of 6 GB used, no full collections) was 6 to 23 second stalls during Distant Horizons generation, with synchronous chunk writes on the rack's spinning-disk RAID.

## sleeping servers

`sleep.rs` (the supervisor, putting a server to sleep, waking it) and `wake.rs` (the stand-in that answers on the port: handshake, status reply with the client's own protocol echoed, ping, login disconnect, and passing a held login through). A server empty for `sleep_after_minutes` (default 30, 0 never; previews always 0) is pinged to confirm nobody is on, backed up, stopped and its container removed; `asleep` is stored so a restart of fadedcraft brings the stand-in back (`resume_sleepers`). A join wakes it: when its last measured start (`wake_seconds`, launch to "Done") was under `wake::hold_limit` the player is held and relayed, otherwise disconnected with a "rejoin in about N seconds" message. The limit is 75 s for 1.13+ clients, which the stand-in keeps listening by asking a login plugin request every 8 s (a channel nobody speaks, so the client answers "not understood"; each answer is read before the next is asked, so none reaches the real server), and 25 s for older clients, which drop a silent login at 30 s. `lifecycle::start` always releases the stand-in's port first. A real pause (Minecraft's own or the image's `ENABLE_AUTOPAUSE`) was rejected: both keep the server's memory, which is the scarce resource on the PC.

## copying

`components/CopyButton.tsx` is the one way to copy. Browsers only allow the clipboard in a secure context (https or localhost), and fadedcraft is served over plain http on the tailnet, so `navigator.clipboard` is undefined there; `CopyButton` copies when it can and otherwise opens the text as a selected `CopyBlock` with how to copy it by hand, never a toast claiming it copied. The real fix is https through Traefik once the `*.internal` wildcard certificate issues (PRI-1196).

## Fade (the AI assistant)

`fade.rs` (chat loop, spending, the `fade_messages` log), `fade_routes.rs` (his http routes) and `fade_tools.rs` (tool definitions and their fence). Read tools return trimmed json; `propose_*` tools validate through the same resolver and properties schema as the routes and return a card; the web applies a card through `api.commit` / `api.saveSettings`. Nothing Fade calls writes. Fade can also drive the app (`drive_ui`, executed by `web/src/fadeDrive.ts`): go to a page, click, type into a search box; he floats to each element, spins, then uses it. Both ends enforce the same fence (`is_allowed_click` / `is_allowed_path` in `fade_tools.rs`, `isAllowedClick` / `isAllowedPath` in `fadeDrive.ts`): tabs, links, opening and closing only, never save, apply, delete, start or stop. Each chat message carries a snapshot of what he may press on screen. What he knows about the app is the skills in `server/skills/<name>/SKILL.md` plus `web/src/glossary.ts` (`fade_skills.rs`), compiled into his system prompt and served to every MCP agent (see "fadedcraft over MCP"); a test fails if a skill folder is not compiled in or a glossary entry does not reach him. A lesson learned on a server is a skill edit, so Fade and every agent learn it at once. Emoticons in his replies (:D ;) :3 ^-^ o_o) show as faces on the sprite. What he is sent is bounded by `fade_history.rs`: the newest messages within a 32k-token budget, tool results older than three turns trimmed, and a running summary of what fell out (rewritten every 10 left-out messages, logged as role `summary`); each round's numbers are in `fade_context`. Two tool groups exist only where they are set up (`fade_tools::definitions(state)`): `fade_code.rs` reads the app's own source, read-only, limited to files `git ls-files` lists (a path must match one exactly, so untracked keys, the database and build output are unreachable), capped at 200 lines / 12,000 characters per read and 40 search hits; `fade_web.rs` searches through Exa when `FADEDCRAFT_EXA_KEY` is set and the Settings switch is on, 5 pages of short highlights per search, at most 3 searches per message, each logged with Exa's stated cost so it counts toward the daily cap, results marked as untrusted text. New replies appear word by word (`components/fade/SpookyReply.tsx`, `spooky-*` keyframes in `index.css`): only fresh replies, a tap finishes, reduced motion turns it off. The composer (`FadeComposer.tsx`) is a textarea: Enter sends, Shift+Enter is a new line, and on touch screens return adds a line. Up to 3 screenshots per message (picture button, paste or drop): the browser shrinks each to 1600px jpeg (`attachImages.ts`), `fade_images.rs` checks the bytes (never the declared type) and keeps them under `<data>/fade-images/`, and `fade_history` sends them as pictures only in the newest 3 turns (older ones become a note). Up to 3 screenshots reach the big model as words: it takes no images, so each one is read once by the small model (`fade_images::described`, kept as `<id>.txt` beside the image) and handed over marked as a helper's reading. His last tool round sends no tools at all plus a nudge to answer: describing tools with `tool_choice: none` made deepseek write the call as DSML text (12-06). The chat is full screen on phones and 36x48rem on desktop. Every turn is logged with tokens and cost: `GET /api/fade/log` (or `SELECT * FROM fade_messages` in `fadedcraft.db`) is how to judge whether he needs a bigger model. The switch (`PUT /api/fade {"enabled": false}`, Settings page) turns off every AI feature. The sprite is text: `web/src/components/fade/sprite.ts`, drawn by `components/PixelSprite.tsx` (self-contained, reusable elsewhere); every pose has a story under Fade.

## threads

`fade_threads.rs`: every conversation is a thread (its id is the conversation id), listed newest first on every device (the chat's history button), opened by `?thread=<id>` links (`FadeCorner`), and named once by one small flash call after its first reply (`title_source` "auto"); renaming by tapping the title sets "person", which is never replaced. The table definition backfills old conversations itself (`INSERT OR IGNORE ... SELECT`), so it is idempotent. `rose-check-*` conversations are test runs, hidden from the list. A device remembers only which thread it had open (`localStorage` `fade-conversation`).

## fadedcraft over MCP

`mcp.rs` serves `/mcp` (rmcp, streamable http): Fade's own tool definitions through `fade_tools::run` (minus drive_ui and web_search), the skills through MCP's skills extension (written to `<data>/skills/` at startup for rmcp's `SkillCatalog`) and `list_skills` / `read_skill`, `list_fade_threads` / `read_fade_thread`, and `apply_proposal`. A `propose_*` result over MCP carries a stored proposal id (`fade_apply.rs`, table `fade_proposals`); `apply_proposal` applies it at most once by making the same requests the web's Apply button makes, to the app's own routes on 127.0.0.1, so every check runs for agents too. Agents ask the person in their own conversation before applying (the server's instructions say so; there is no extra machinery). Connect with `{"fadedcraft": {"type": "http", "url": "http://100.64.0.1:8425/mcp"}}` (`faded-setup/mcp-servers/fadedcraft.json`). No login, like the rest of the api: tailnet and home network only.

## config changes to a running server

`files/keys` (config cards, `apply_proposal`) on a running server does not write the file: the change is queued (`config_pending.rs`, table `pending_config_keys`) and `hosting::launch` writes it just before the next start, after the stop, with undo history. Distant Horizons writes its in-memory settings back on shutdown, which undid changes made while it ran (Aged, 12-05). A stopped server's file is written at once. The Files tab's whole-file editor still writes at once.

## server-only suggestions

`server_only.rs`: mods placed on both sides whose Modrinth authors say clients do not need them, minus anything a mod staying on clients requires (the pinned builds' dependency graph, re-checked until stable; the lockfile's `required_by` is unreliable for imported packs). Author-labeled "server only" ones are ticked by default; "optional on clients" ones are listed unticked, since optional often still does something on players' computers (Fabric Seasons' colours, AppleSkin, voice chat, Distant Horizons). The pack page panel (`ServerOnlySuggestions.tsx`) moves the ticked ones into one new revision and starts its pre-flight without autofix, so the client check is the proof; Fade and agents have `suggest_server_only`. Aged r22 (12-06): 27 server-only by label, 53 optional.

## overrides and seen warnings

A pack's override files (configs, scripts, menu art: the `overrides/` of an .mrpack) belong to revisions like its lockfile (`db_overrides.rs`): a `revision_overrides` row holds the zip that revision and later ones export until a later row takes over, so r7 gaining files leaves r1 to r6 exporting exactly what they did. `POST /api/packs/{id}/overrides?message=...` with a zip of files under `overrides/` (or `client-`/`server-overrides/`) makes a new revision with the same mods and those files added or replaced (`overrides.rs`); a pack fork carries its source revision's overrides.

`diagnosis_review.rs` is the async pass over a server page's diagnoses: warnings get a key (id plus their evidence without timestamps, so it survives restarts and a different skipped patch shows again) that `PUT`/`DELETE /api/packs/{id}/seen-warnings/{key}` marks as seen, folded away on the page; and an "Update X" fix is dropped, with a sentence saying why, when X already runs the build an update would pick (newest release, else newest anything, for the pack's version and loader).

## dependencies

`dependencies.rs` builds a revision's dependency graph from each pinned build's own `required` dependencies on Modrinth (`Modrinth::versions`), not from the lockfile's `required_by` marks: an .mrpack import marks every mod as chosen, since the file does not say which mods are dependencies. A mod the pack ships switched off (`.jar.disabled`, `changes::switched_off`) is never loaded, so the resolver does not follow its dependencies and the graph does not count them (Aged's LevelZ could not be removed because the disabled JobsAddon required it). `GET /api/packs/{id}/revisions/{n}/dependencies` feeds the pack page's Dependencies tab; `Edit::remove_dependents` / `remove_exclusive_dependencies` widen a removal before it is resolved (`expand_removals`), for the tab's two remove actions and Fade's `propose_pack_change`. A removed mod that the resolution puts back is reported in `Proposal::kept` ("LevelZ stays: JobsAddon needs it"), never as a bare "nothing changed"; `keep_unchanged_entries` keeps an entry's sides and file name but takes `required_by` from the fresh resolution so that reason survives.

## where mods run

A pack's lockfile sides (`client_side` / `server_side`) are the pack's own choice: they export as the .mrpack's `env`, decide what the client check stages (`client_stage::client_installs`) and what the server installs. `placement.rs` reads them as one of three placements (both, server only, clients only) and `Edit::placements` sets them (pack page's "where it runs" picker, `PlacementPicker.tsx`; Fade's `propose_pack_change` `placements`). A mod keeps its sides across version updates too (`keep_sides_across_updates`), since resolving rebuilds entries from Modrinth's labels and would put a server-only mod back on clients. Modrinth's "optional" on clients is not server only: launchers install it. Born on Aged (12-05), where C2ME, optional on clients, made Distant Horizons break every join.

Fade's `get_pack` carries `client_check` (`client_check::for_fade`): whether players can join and the crash that stops them. `boots` alone is the server's half, and on Aged r21 it read "verified" while every client crashed. Client crash excerpts keep the report's description and "Caused by" chain with mod frames and mods' patch frames, dropping the JDK's, the loader's and Minecraft's own (`crash_reading::crash_excerpt`; see "what a pre-flight found").

## bundles and summaries

`bundles.rs`: reusable sets of modrinth projects (never files). Using one is an ordinary commit of its mods; `pack_bundles` remembers it afterwards, with the mods the pack leaves out, so the pack page can offer what a bundle gained since. `summary.rs` groups a revision's mods by topic from modrinth categories, and calls out mods whose summary mentions health, hunger, thirst or temperature as rule changers.

## what a pre-flight found (read it, never ask for a paste)

Each side of a pre-flight is kept whole under `<data>/preflights/<pack>/r<revision>/` when its verdict is recorded (`preflight_evidence.rs`): `server.log`, `client.log`, and `crash.txt` when the client crashed; the newest 30 revisions per pack keep theirs, and a re-run replaces them. `crash_reading.rs` cuts a failure to what a person can act on: a server's error lines from their fatal line on (`what_stopped_it`, without the "recommends any version of..." warnings above it), a crash report without the JDK's, the loader's and Minecraft's own frames, and the mods a failure names (`mods_named`). One kind of Minecraft frame is kept: a mod's patch (mixin) runs inside a Minecraft class in a method named after the mod, `class_742.handler$bge000$badoptimizations$onGetFovModifier`, and that frame is the culprit. Dropping it is why Aged r45 to r49 stored five lines naming no mod.

Fade and every MCP agent read it with two tools (`fade_preflight.rs`): `read_preflight` (any revision: both halves, the mods named, diagnoses, options already tested, the pack's recent verdicts, the last revision a player joined and every build that changed since) and `search_preflight_log` (the kept logs). `get_pack`'s `boots` is one word for the server half of the newest revision; nothing about why a pre-flight failed may be said from it. Two rules name the mod in the app's own diagnoses too (`diagnose_crashes.rs`): a mod that threw while starting ("provided by 'smallships'") and a crash inside a mod's patch; a client's Java mismatch is worded for players (`client_check::in_players_terms`), since launchers run 1.20.1 on Java 17 whatever the server runs.

A pre-flight started from one of Fade's cards carries the conversation it came from (`VerifyBody::conversation_id`); when its last verdict is in, the app writes "Finished: the pre-flight of Aged r47. ..." into that conversation and runs his turn (`fade_reports.rs`). The server owns that loop: the chat can be closed. An open chat polls its thread and shows what arrived (`FadeChat` `withNewsFromServer`), the closed corner says "I have news!" (`FadeCorner`), and a message starting "Finished:" is drawn as the app's note, not the person's bubble. A chat read back from the log shows each turn's last words only (`fade_routes::as_shown`): between tool calls he thinks out loud, wrong guesses included, and a live turn never showed those. While he is mid-turn the unfinished turn is left out and `thinking` is true, so a reply arrives whole. `fade::chat` takes one turn at a time per conversation (`turn_lock`), since the app starts turns too.

**A turn survives its request** (12-19). `chat_route` runs the turn on its own task, so a phone that sleeps or a tab that closes no longer cancels it mid-tool. Before, a cancelled turn left a tool call logged with no answer, and deepseek refused every later request of that conversation with a 400 ("insufficient tool messages following tool_calls message"): Aged's thread failed on every message from 12-17 to 12-19 with plenty of balance. `fade_history::answered` makes the sent history valid whatever the log holds (an app restart mid-turn does the same thing): a call with no answer gets an "interrupted, did nothing" result, an answer to a call it cannot see is dropped; the log itself is never rewritten. A cold pack change used to make ~540 Modrinth requests one after another (76 s for Aged); `Modrinth::warm` fetches them 12 at a time first.

`get_mod_page` with a `pack_id` takes a mod by what a log or a person calls it ("smallships", "Small Ships"), not only its Modrinth slug or id. Fade can set one mod to another build (`propose_pack_change` `pin`: project id or name -> version number or id, resolved against the builds that fit the pack) and take a pack back to an earlier revision's exact builds (`restore_revision`, alone in its proposal). A pack-change result lists every build that moves. `update_all` never moves a mod to a build older than the one the pack runs (`resolve::newer_than_the_pick`): Aged's r38 took Fabric Seasons from 2.4.2-BETA back to release 2.3, and SeasonHud refused the pack.

## what players like (12-19, from the 12-18 talk)

Fade talks plainly (`fade.rs` persona: one to three short sentences, no pet names or puns, at most one emoticon) and a failed turn says what broke: `fade_failure.rs` turns the model's error into a kind and one sentence ("DeepSeek refused the request (400): ...", "out of credit (402)", "did not answer within 2 minutes", "today's spending limit"), `Turn::failure` carries it with the raw error, `FadeChat`'s `FailureNote` shows it with a details toggle, and a chat read back from the log shows the same sentence (error rows come back as role `failure`). The ghost-brain line is gone: two days of 400s looked like an empty wallet.

`taste.rs` stores what a player says, never what the model guesses: words (starters plus her own; hidden, never deleted; `liking` is built in), ratings 1-10 per word per mod per player (`who` is the name a device picked in Settings, `player.ts`; there are no accounts yet, PRI-1512), about the mod in general or only in one pack; a changed rating closes its old row (`valid_to`). Keep marks (`protected_mods`, per pack) and non-negotiable Modrinth categories (`protected_categories`, every pack: decoration is furniture, food is farming) protect mods: `propose_pack_change` refuses any change whose diff removes one, however it came about (remove, remove_dependents, restore, retarget), unless the person named that mod in the same message (`fade_tools::named_in`, from `run_for`'s `person_said`; MCP agents never name, so always refused). Liking 1-3 drops a mod from `search_mods` and `suggest_from_other_packs`; a rating of 8+ makes the card say `ask_first`. Fade reads and proposes through `fade_taste.rs` (`read_taste`, `propose_rating`, `propose_keep`, `propose_theme`, `like_pack`); the skill is `skills/what-players-like`. The rating page is the pack page's "Rate mods" tab (`RateMods.tsx`); nothing asks her to rate on its own (Peter, 12-19: chat and the page, not shoved in her face).

A pack's theme is `revisions.theme`: `append_revision` carries it forward like overrides, `POST /api/packs/{id}/theme` makes a revision with the same mods and copies the previous verdict (same mods and files, same boot). `mod_fit.rs` scores every mod 1-10 against it on the small model, keyed by a hash of theme, build, that mod's ratings and its report summary, so only what changed is scored again. `mod_reports.rs` reads each build once (`version_id`): `jar_evidence.rs` lists what the jar shows mechanically (lang names, data files, refmap patch targets, how many classes name or mention each mechanic), the small model writes a fixed-shape report from that plus the Modrinth page, and `overlaps` warns when two mods both change one rule for players and the jar backs it (a single mention does not; a mod's add-on, by `depends`/`recommends`, is not a rival). Measured on Aged r51's real jars: EnvironmentZ names temperature in 8 of 60 classes, Fabric Seasons mentions it in 8 of 55, Lithium once. `insights_worker.rs` fills reports then scores for every pack's newest revision every minute, within 60% of the daily cap; an older revision's overlaps route reads it on demand. `used_together.rs` reads the 200 most-downloaded Modrinth modpacks for a version and loader once a week (their builds list embedded mods) for `suggest_from_other_packs`. Routes: `api_insights.rs`. Spoken voice for Fade ("give Fade a voice": speech in and out, maybe through sttts) is wanted later, not built.

## evals: the evenings Fade lost, replayed

`fadedcraft eval [--model M] [--repeat N] [--only name] [--show]` (`fade_eval.rs`) plays every scenario in `server/evals/*.json` against the real model: the same system prompt, request shape, tool definitions and round as the live chat, with his tool calls answered from the scenario's scripted world. It needs only the deepseek key (no database, no docker), costs about $0.07 per pass over the set on the big model, and exits 1 when any scenario fails any repeat. Run it before changing his prompt, a skill, a tool description or the model; `--model deepseek-flash` shows what a cheaper model would do with the same tools.

A scenario is a moment from a real conversation: `born` (which conversation, what went wrong), `history`, `person` (what is said now, or the app's "Finished: ..."), `world` (tool -> answer, first rule whose `when` arguments match), and `world` rules may also match an argument by pattern (`when_matches`: a mod asked for by id, slug or name), and the last rule for a tool should answer what the real tool answers for anything else (an error), or he spends his rounds on a world that agrees with every guess. `expect`: `calls`, `calls_any`, `never_calls`, `proposes` / `never_proposes` (a tool with an arguments pattern), `may_only_remove` (the only project ids a pack change may remove; `[]` means none), `reply_matches` (the final reply), `shown_matches` (the final reply together with his cards' arguments: a short reply beside a clear card is fine), `reply_never_matches` (anything he said in the turn), `reply_max_words` (the final reply's length). Patterns judge behaviour, so write them for the bad behaviour itself ("I can't see", "check back in"), not for words a good reply may also use. A new file must be listed in `SCENARIOS`; a test fails when it is not, or when it names a tool he does not have.

The first eight are Aged's 12-14 and 12-15 (r37 to r49). The answers `read_preflight` gives in them are the real function's output on the real revisions (`evals/fixtures/aged-revisions.json`: their verdicts as stored, their mods cut to the ones that changed, r49's crash report as the client wrote it), written by `FADE_REPORTS_OUT=<folder> cargo test print_reports -- --ignored`; the same fixture is what `fade_preflight_tests.rs` asserts on. Measured 12-15: that morning's Fade (flash, that morning's tools) 1/8; the big model on that morning's tools 1/8 (the model was not what was missing); flash with the new tools and skill 7/8 (22 of 24 turns: twice it named the mod in the card and not in his words); the big model with them 8/8 (24 of 24).

Seven more came from the 12-18 talk (12-19): a short answer to a one-line question, a kept mod never proposed for removal, a reaction written down as a rating, a turned-down removal offered a keep mark, a new pack started from what she loved in Aged, an overlap named before adding a mod, and a mod explained from its jar.

Seven of the first eight need a tool or an argument he did not have before 12-15 (`read_preflight`, `pin`), so 1/8 is the ceiling for any model on the old tools.

A lesson learned on a server is a skill edit; an evening lost to Fade is a scenario. `skills/when-a-pre-flight-fails` holds the procedure (read the verdict, name the mod from the evidence, what changed since a player last joined, another build before going back before removal, never update everything to fix one mod, never remove on a guess). Keep culprits' names out of a skill's worked examples: the first draft named the mods that broke Aged, and in the scenario where the crash names nobody he blamed one of them from the example.

## what a request to the model looks like (and why it is cheap)

`fade::request_messages`: the system prompt (persona, every skill, the glossary: identical for every request on a machine), then the running summary and the history window, then one last system line saying where the person is in the app. deepseek bills a request's unchanged beginning at its cached price (1/30th on the big model), so everything that changes sits as late as it can. `fade_history::plan` keeps the window's start still: it begins right after what the summary covers and only moves when the window no longer fits, then jumps to 60% of the budget. Before 12-15 the start slid every round and the page line sat inside the system prompt, and 2.7M of that day's 7M input tokens were billed in full.

## troubleshooting

- **"docker is not reachable"** at startup: the user cannot open the socket. `docker ps` must work as that user.
- **verification fails with a network error during install**: retried automatically (3 attempts); repeated failures mean Modrinth or a CDN is unreachable from the host.
- **"the java version is too old"**: the image tag comes from `docker::java_tag`; a new Minecraft version needing newer Java means updating that table.
- **a pack verifies but players cannot join from another machine**: the port is published on the host running fadedcraft; check its firewall, and on WSL see the Windows note above.
- **a server crashes and autofix does nothing**: the console says why (`[fadedcraft] autofix: ...`): it is off for that server, the failure is not one it recognizes, or it already made 5 repairs in a row. The server page shows the diagnosis and the manual fixes either way.
- **console commands fail with "the server is not running"** or an rcon error: commands go through `rcon-cli` inside the container with the password fadedcraft wrote into server.properties; a server created before 0.2 gets one at the next fadedcraft start and needs one restart.
- **backups stay local**: the backups tab shows the last copy's error; usually ssh to the remote prompts (fix the key) or rsync is older than 3.2.3 (`--mkpath`).
- **CurseForge**: not supported yet. Its API needs an approved key (applied for), and some files are only downloadable by hand; Modrinth covers the rest.
