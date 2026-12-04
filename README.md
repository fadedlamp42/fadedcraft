# fadedcraft

**Browse mods, assemble versioned Minecraft packs, and host servers that prove the packs boot.**

![fadedcraft: build a pack, verify it boots, retarget it, host it](docs/demo.gif)

A modpack is a promise that a pile of jars will load together. fadedcraft keeps that promise checkable. Every pack is a series of immutable revisions pinned to exact files. Any revision can be booted on a throwaway server, and fadedcraft watches its log and pings its port to say whether it really comes up. The same revisions export to `.mrpack` for Prism Launcher or the Modrinth app, and host as long-running servers on any Minecraft version.

## What it does

- **A front door for people new to modding.** The home page walks through the four steps and defines every word the app uses (loader, revision, dependency, client-only, port, seed...). Those words are underlined everywhere else and explain themselves on hover.
- **Discover** every mod and modpack on [Modrinth](https://modrinth.com), filtered by Minecraft version, loader and category. A mod's whole page (description, screenshots, versions, links) opens inside fadedcraft, so nobody is sent off to another site; pages are cached, so one that loaded once keeps loading when Modrinth is slow.
- **Bad combinations cannot be picked.** Choose a loader and only the Minecraft versions it really supports are offered (read from Fabric, Quilt, Forge, NeoForge and Paper's own metadata). Before a mod is added, fadedcraft resolves it against the pack and says, in plain words, either what it brings along or exactly why it cannot fit.
- **Version everything.** Each change is a new revision (`r1`, `r2`, ...) with a message, a diff and one-click restore. Pin any mod, check for updates, fork a pack, or move it to another version with a preview of what survives.
- **Prove it boots, and repair what does not.** *Verify* installs the revision on a disposable server and reads its log. A failure is matched against 19 known failure classes, each explained for a newcomer. With autofix on, fadedcraft repairs the common ones itself and verifies again: more memory, the right Java, a missing library, an outdated mod or loader, a client-only mod crashing the server, a taken port, a failed download, a duplicate jar. Pack repairs are new revisions, so every one is visible and undoable. Then a real Minecraft client with the same pack joins that server and has to stay in, which catches the client-only crashes a server never loads (Fabric and Quilt packs; it draws nothing, so shaders are not covered).
- **Removals are tested, never automatic.** When the only fixes left would remove a mod you chose, fadedcraft first tries gentler options on the throwaway server without saving anything (other builds of that mod, then the pack without it) and shows what booted, for you to approve.
- **Light on memory.** Servers start with a 512 MB heap and grow only as far as the pack needs, up to their memory setting; idle servers on Java 17+ hand unused memory back. A finished verification frees its memory at once and keeps its installed files for 15 minutes, so a repair and re-verify of the same pack skips the downloads.
- **Host and run servers.** From any revision, or plain Vanilla, Paper, Fabric, Forge, NeoForge or Quilt. Each server has a console you can type commands into, a settings form for server.properties where every field is typed and bounded, an editor for its config files that will not save a file broken, restart and stop with an optional countdown announced in chat, and the same autofix watching it while it runs.
- **Backups.** World backups on a schedule and before anything risky, kept in ~/.fadedcraft/backups (one folder per server) and optionally mirrored to another machine with rsync. Restore and "new world" never delete the world they replace.
- **Import modpacks** from Modrinth, every file matched by hash, configs carried into every export. Export any revision as `.mrpack` for Prism Launcher or the Modrinth app.

## Screenshots

| | |
| --- | --- |
| ![home](docs/screenshots/00-home.png) **Home.** The four steps, your packs and servers, what autofix repairs, and every term defined. | ![drawer](docs/screenshots/02-mod-drawer.png) **A mod, in place.** Its page inside fadedcraft, and whether it fits your pack before anything is written. |
| ![constrained](docs/screenshots/01-new-pack-constrained.png) **Only real combinations.** Each loader offers only the Minecraft versions it supports. | ![verified](docs/screenshots/05-verified.png) **Verified.** A real server loaded these mods and answered a ping; client-only mods were skipped, as they should be. |
| ![diagnosed](docs/screenshots/12-diagnosed.png) **Diagnosed.** Modrinth says the Create addon needs Create, not *which* Create. Only a boot finds out; the verdict says why in plain words and offers the fix. | ![autofixed](docs/screenshots/13-autofixed.png) **Autofixed.** With autofix on, fadedcraft updated Create as the next revision and proved it boots. |
| ![hosted autofix](docs/screenshots/14-hosted-autofix.png) **A hosted server repairs itself.** A library was missing on the server; autofix put it back and booted again. | ![settings](docs/screenshots/07-server-settings.png) **Settings.** server.properties as a typed form; saving a running server restarts it after an announced countdown. |
| ![console](docs/screenshots/09-console.png) **Console.** The live log, and commands typed straight into the server. | ![backups](docs/screenshots/11-backups.png) **Backups.** Scheduled, before risky changes, mirrored to a second machine. |

Recordings of the full end-to-end runs are in [`docs/videos/`](docs/videos/).

## How it works

One Rust binary (axum, tokio, rusqlite, bollard) serves a JSON API and the React app (Vite, TypeScript, Tailwind, TanStack Query). Mods come from Modrinth's public API, and loader builds from Fabric, Quilt, Forge and NeoForge's own metadata services. Servers are [`itzg/minecraft-server`](https://github.com/itzg/docker-minecraft-server) containers, given an exported `.mrpack` and the Java version that Minecraft version needs. A revision is a lockfile: Minecraft version, loader and loader build, and every mod's exact file with its hashes. Revisions are never edited, so `r3` means the same jars forever.

## Install

Agents and people setting it up on a new machine: **[CLAUDE.md](CLAUDE.md)** has the complete procedure (requirements, install, running it as a service, configuration, tests, troubleshooting). In short, it needs Docker, Rust and Node; build `server/` and `web/`, run the binary, and open `http://localhost:8425`.

## Tests

`cargo test` (58 tests) covers the resolver, the log classifier and every diagnosis rule against log lines as the loaders print them, server.properties parsing and validation, the config editor's path and parse checks, the server list ping, `.mrpack` export and the stores. `npx playwright test` in `web/` drives the whole app against a running instance with real Docker and Modrinth: the home page, the version constraints, a Fabric pack built through the in-app mod page, verified, retargeted, hosted and run (settings, an announced restart, console, files, backups), a mismatched Forge pack diagnosed and then repaired by autofix, a hosted server repairing a missing library, and an imported 75-mod modpack. The screenshots above come from those runs. `npm run test-storybook` runs every Storybook story (shared components and whole pages against fixture data) as an interaction test in headless Chromium.

## Not yet

CurseForge. Its API needs an approved key (applied for), and some authors forbid third-party downloads of their files. Modrinth covers most mods on current versions; CurseForge-only packs (Better MC, All the Mods) wait on the key.

## License

MIT
