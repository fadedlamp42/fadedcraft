# fadedcraft

**Browse mods, assemble versioned Minecraft packs, and host servers that prove the packs boot.**

![fadedcraft: build a pack, verify it boots, retarget it, host it](docs/demo.gif)

A modpack is a promise that a pile of jars will load together. fadedcraft keeps that promise checkable. Every pack is a series of immutable revisions pinned to exact files. Any revision can be booted on a throwaway server, and fadedcraft watches its log and pings its port to say whether it really comes up. The same revisions export to `.mrpack` for Prism Launcher or the Modrinth app, and host as long-running servers on any Minecraft version.

## What it does

- **Discover** every mod and modpack on [Modrinth](https://modrinth.com), filtered by Minecraft version, loader (Fabric, NeoForge, Forge, Quilt) and category. Each mod shows whether the client, the server, or both need it.
- **Assemble packs.** Adding a mod resolves its newest compatible build and follows its required dependencies, noting which mod needed which. Declared incompatibilities are flagged.
- **Version everything.** Each change is a new revision (`r1`, `r2`, …) with a message, a diff against the previous one, and one-click restore. Pin any mod to a specific build, check for updates, fork a pack, or move it to another Minecraft version with a preview of exactly which mods survive.
- **Prove it boots.** *Verify* installs the revision on a disposable server in Docker and reads the log as it streams. It looks for `Done (…)s!` or the fatal lines Fabric, Forge and the JVM print, then answers a real server list ping. The verdict, boot time, loaded mods and error lines are recorded on the revision. Network failures during install are retried; they say nothing about the pack.
- **Host servers** from any pack revision, or plain Vanilla, Paper, Fabric, Forge, NeoForge or Quilt on any version. Each server gets a live console, its phase, the online players, and its ping latency.
- **Import modpacks** from Modrinth. Every file is matched by hash to its exact Modrinth version, and the pack's configs are carried into every export.

## Screenshots

| | |
| --- | --- |
| ![discover](docs/screenshots/01-discover.png) **Discover.** Search Modrinth and add mods to the pack you are building. | ![pack](docs/screenshots/02-pack-mods.png) **A pack.** Chosen mods plus the dependencies they pulled in, each pinned to a file. |
| ![verified](docs/screenshots/03-verified.png) **Verified.** A real server loaded these mods and answered a ping; client-only mods were skipped, as they should be. | ![retarget](docs/screenshots/04-retarget-preview.png) **Change version.** A preview of every mod's build on the new Minecraft version, before anything is written. |
| ![history](docs/screenshots/05-history.png) **History.** Every revision, what changed, its verdict, and restore. | ![server](docs/screenshots/06-server-online.png) **A hosted server.** Phase, join address, players, ping, and the live console. |
| ![broken](docs/screenshots/08-broken.png) **Caught.** Modrinth says the Create addon needs Create, not *which* Create. Pinned to an old Create, the pack resolves cleanly and only a real boot shows Forge refusing it. | ![modpack](docs/screenshots/11-modpack-verified.png) **An imported modpack.** Cobblemon's official pack: 75 mods, 34 loaded on the server, 41 client-only, booted in 4.7 s. |

Recordings of the full end-to-end runs are in [`docs/videos/`](docs/videos/).

## How it works

One Rust binary (axum, tokio, rusqlite, bollard) serves a JSON API and the React app (Vite, TypeScript, Tailwind, TanStack Query). Mods come from Modrinth's public API, and loader builds from Fabric, Quilt, Forge and NeoForge's own metadata services. Servers are [`itzg/minecraft-server`](https://github.com/itzg/docker-minecraft-server) containers, given an exported `.mrpack` and the Java version that Minecraft version needs. A revision is a lockfile: Minecraft version, loader and loader build, and every mod's exact file with its hashes. Revisions are never edited, so `r3` means the same jars forever.

## Install

Agents and people setting it up on a new machine: **[CLAUDE.md](CLAUDE.md)** has the complete procedure (requirements, install, running it as a service, configuration, tests, troubleshooting). In short, it needs Docker, Rust and Node; build `server/` and `web/`, run the binary, and open `http://localhost:8425`.

## Tests

`cargo test` covers the resolver (pins, dependencies, retargeting, conflicts, cycles), the log classifier against real log lines, the server list ping protocol, `.mrpack` export and the revision store. `npx playwright test` in `web/` drives the whole app against a running instance with real Docker and Modrinth. It builds and verifies a Fabric pack, moves it to a newer Minecraft, hosts it, catches a mismatched Forge pack, restores a good revision, and imports and verifies a 75-mod modpack. The screenshots above come from that run.

## Not yet

CurseForge. Its API needs an approved key, and some authors forbid third-party downloads of their files. Modrinth covers most mods on current versions; CurseForge-only packs (Better MC, All the Mods) still need a key.

## License

MIT
