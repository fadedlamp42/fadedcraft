// every word fadedcraft uses that a new player might not know, in plain language.
// the home page lists them all; <Term> shows one on hover wherever it appears.

export interface Entry {
  term: string
  short: string
  long?: string
}

export const GLOSSARY: Record<string, Entry> = {
  minecraft_version: {
    term: 'Minecraft version',
    short: 'Which release of the game, like 1.21.1. Everyone joining a server must run the same one.',
    long: 'Mods are built for specific versions, so a pack is always tied to one. Newer is not always better: many big mods stay on an older version for months.',
  },
  loader: {
    term: 'Mod loader',
    short: 'The program that loads mods into Minecraft. Each mod works with one or more loaders.',
    long: 'Fabric and Quilt are light and update quickly. Forge is the oldest and has the most big mods on older versions. NeoForge is the modern continuation of Forge. Paper is not a mod loader: it runs plugins and makes vanilla servers faster. Vanilla means no mods at all.',
  },
  fabric: { term: 'Fabric', short: 'A light mod loader that updates to new Minecraft versions within days. Popular for performance and quality-of-life mods.' },
  quilt: { term: 'Quilt', short: 'A fork of Fabric that also runs most Fabric mods.' },
  forge: { term: 'Forge', short: 'The original mod loader. Most large mods for older versions (1.12, 1.16, 1.20.1) are Forge mods.' },
  neoforge: { term: 'NeoForge', short: 'The continuation of Forge, where most big mods for 1.21 and newer live.' },
  paper: { term: 'Paper', short: 'A faster vanilla server that runs plugins (server-side add-ons) instead of mods. Players join with an unmodified game.' },
  vanilla: { term: 'Vanilla', short: 'Minecraft exactly as Mojang ships it, no mods.' },
  mod: { term: 'Mod', short: 'An add-on that changes the game: new blocks, mobs, menus, performance. Mods come from Modrinth here.' },
  modpack: {
    term: 'Modpack',
    short: 'A ready-made set of mods (and their settings) someone put together and tested. Importing one turns it into a pack you can change.',
  },
  pack: {
    term: 'Pack',
    short: 'Your own set of mods for one Minecraft version and loader, each pinned to an exact file.',
    long: 'Pinned means the pack names the exact file of every mod, so it installs the same way every time, on every computer.',
  },
  revision: {
    term: 'Revision',
    short: 'A saved version of a pack (r1, r2, ...). Every change makes a new one; old ones never change, so you can always go back.',
  },
  bundle: {
    term: 'Bundle',
    short: 'A named, reusable set of mods (like "Always" or "Home") you can put in any pack. It holds mods, not files, so changing it never touches a pack or a world by itself.',
  },
  dependency: {
    term: 'Dependency',
    short: 'A mod another mod needs to work, often a shared library. fadedcraft adds these for you and shows which mod asked for each.',
  },
  client_side: {
    term: 'Client-only and server-only',
    short: 'Some mods only matter on players\u2019 computers (shaders, minimaps); some only on the server. Client-only mods stay in the pack but are skipped when the server installs it.',
  },
  placement: {
    term: 'Where it runs',
    short: 'Each mod in a pack runs on both sides, the server only, or clients only. Server only keeps a mod off players\u2019 computers: their download and the client check leave it out.',
    long: 'Use server only for mods that work on the server alone, like C2ME (faster chunk generation), which crashed players\u2019 games when it was installed on them. Never for anything players see or hold.',
  },
  verify: {
    term: 'Verify',
    short: 'Boot the pack on a real throwaway server and prove it starts and answers, then have a real client with the same pack join it. With autofix on, fadedcraft repairs what it can along the way.',
  },
  autofix: {
    term: 'Autofix',
    short: 'When a server fails in a way fadedcraft recognizes (out of memory, a missing library, a client-only mod), it repairs it and boots again by itself.',
    long: 'Repairs that change the server (more memory, another Java) apply directly. Repairs that change the pack become a new revision, so you can see and undo every one. Removing a mod you chose is never automatic; it is one click instead.',
  },
  mrpack: {
    term: '.mrpack',
    short: 'Modrinth\u2019s pack file. Open it in Prism Launcher or the Modrinth App to play the exact same pack on your own computer.',
  },
  server: { term: 'Server', short: 'A computer program that runs one Minecraft world that several people join together.' },
  port: {
    term: 'Port',
    short: 'The numbered door a server listens on (Minecraft uses 25565 by default). It is the part after the colon in a join address.',
  },
  join_address: {
    term: 'Join address',
    short: 'What players type under Multiplayer, Add Server. Use the home network one when you are in the same house, the other one from anywhere else it reaches.',
  },
  preview: {
    term: 'Preview',
    short: 'A copy of a server\u2019s world running a newer pack revision on its own port. Join it and look around before moving the real world; nothing there touches the real one.',
  },
  console: {
    term: 'Console',
    short: 'The server\u2019s live log, where you can also type commands like "say hello" or "op YourName" (no slash needed).',
  },
  server_properties: {
    term: 'server.properties',
    short: 'The server\u2019s main settings file: difficulty, game mode, player limit, view distance and so on. The Settings tab edits it safely.',
  },
  seed: { term: 'Seed', short: 'The number a world is generated from. Same seed, same terrain. It only matters when a new world is made.' },
  memory: {
    term: 'Memory (RAM)',
    short: 'How much of the computer\u2019s working memory the server may use. Bigger packs need more; 3G is plenty for vanilla, 6G to 8G for large packs.',
  },
  java: {
    term: 'Java',
    short: 'The language Minecraft runs on. Each Minecraft version needs a particular Java; fadedcraft picks it, and autofix changes it when a mod disagrees.',
  },
  backup: {
    term: 'Backup',
    short: 'A saved copy of the world and its settings. fadedcraft makes them on a schedule and before anything risky, and can also copy them to a second machine.',
  },
  restart_countdown: {
    term: 'Restart countdown',
    short: 'Warn players in chat ("server restarting in 30 seconds") before a restart, so nobody is cut off mid-build.',
  },
  whitelist: { term: 'Whitelist', short: 'A guest list: when on, only the players named on it can join.' },
  op: { term: 'Operator (op)', short: 'A player allowed to run admin commands in game. Make someone one with the console command: op <name>.' },
}

export const glossaryOrder = Object.keys(GLOSSARY)
