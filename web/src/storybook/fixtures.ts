// realistic api answers for stories, shaped exactly like the rust server's json
// (typed against api.ts, so a change to the api breaks the stories at compile time)

import type {
  DependencyGraph, DescribedServer, Diagnosis, Pack, PackMod, ProjectPage, Revision, ServerSettings, Targets, TestedOption, Verification } from '../api'

export const targets: Targets = {
  releases: ['1.21.4', '1.21.1', '1.20.4', '1.20.1', '1.16.5', '1.12.2'],
  loaders: {
    vanilla: ['1.21.4', '1.21.1', '1.20.4', '1.20.1', '1.16.5', '1.12.2'],
    paper: ['1.21.4', '1.21.1', '1.20.4', '1.20.1', '1.16.5', '1.12.2'],
    fabric: ['1.21.4', '1.21.1', '1.20.4', '1.20.1', '1.16.5'],
    quilt: ['1.21.4', '1.21.1', '1.20.4', '1.20.1'],
    forge: ['1.21.1', '1.20.4', '1.20.1', '1.16.5', '1.12.2'],
    neoforge: ['1.21.4', '1.21.1', '1.20.4'],
  },
  unknown_because: {},
}

const mod = (slug: string, title: string, requiredBy: string | null = null, server: PackMod['server_side'] = 'required'): PackMod => ({
  project_id: `id-${slug}`,
  slug,
  title,
  icon_url: null,
  version_id: `v-${slug}`,
  version_number: '1.0.0',
  file_name: `${slug}-1.0.0.jar`,
  url: '',
  size: 1_200_000,
  client_side: 'required',
  server_side: server,
  required_by: requiredBy,
})

export const createMods = [mod('create', 'Create'), mod('createaddition', 'Create Crafts & Additions')]

/** C2ME as modrinth labels it: optional on clients, so it is installed there unless the pack says server only */
export const c2me: PackMod = { ...mod('c2me-fabric', 'Concurrent Chunk Management Engine (Fabric)'), client_side: 'optional' }

export const forgeDependency: Diagnosis = {
  id: 'forge_dependency',
  severity: 'fatal',
  title: "A mod's required mods are missing or the wrong version",
  explanation: 'Forge checks every mod\u2019s list of required mods before starting. At least one is missing, or present at a version outside the range the mod asked for.',
  evidence: ["\tMod ID: 'create', Requested by: 'createaddition', Expected range: '[6.0.3,)', Actual version: '0.5.1.j'"],
  fixes: [{ label: 'Update Create', action: { kind: 'update_mod', project_id: 'id-create', title: 'Create' }, automatic: true }],
}

export const incompatible: Diagnosis = {
  id: 'incompatible_mods',
  severity: 'fatal',
  title: 'Two mods refuse to run together',
  explanation: 'A mod declared that it does not work alongside another mod in the pack. Only one of them can stay, and which one is your call.',
  evidence: ["\t - Remove mod 'Create Crafts & Additions' (createaddition)."],
  fixes: [{ label: 'Remove Create Crafts & Additions', action: { kind: 'remove_mod', project_id: 'id-createaddition', title: 'Create Crafts & Additions' }, automatic: false }],
}

export const testedOptions: TestedOption[] = [
  { label: 'Create Crafts & Additions 1.2.5 instead', action: { kind: 'pin_mod', project_id: 'id-createaddition', title: 'Create Crafts & Additions', version_id: 'v-old', version_number: '1.2.5' }, boots: false, note: 'forge found incompatible mods' },
  { label: 'the pack without Create Crafts & Additions', action: { kind: 'remove_mod', project_id: 'id-createaddition', title: 'Create Crafts & Additions' }, boots: true, note: 'boots without it' },
]

const verdict = (status: Verification['status'], extra: Partial<Verification> = {}): Verification => ({
  status,
  boot_seconds: status === 'verified' ? 8.17 : null,
  reason: status === 'broken' ? 'forge: a required dependency is missing or the wrong version' : null,
  log_excerpt: status === 'broken' ? ['[main/ERROR] Missing or unsupported mandatory dependencies:', ...forgeDependency.evidence] : [],
  loaded_mods: [],
  ping: status === 'verified' ? { version_name: '1.20.1', protocol: 763, players_online: 0, players_max: 20, motd: 'fadedcraft', latency_ms: 4, advertised_mods: 2 } : null,
  checked_at: '2026-12-01T18:47:35Z',
  memory: '3G',
  java_tag: 'java17',
  repairs: [],
  diagnoses: [],
  tested_options: [],
  client: null,
  ...extra,
})

export const brokenRevision: Revision = {
  pack_id: 'p1',
  number: 4,
  message: 'set Create to 0.5.1.j',
  created_at: '2026-12-01T18:44:00Z',
  lockfile: { game_version: '1.20.1', loader: 'forge', loader_version: '47.4.28', mods: createMods },
  verification: verdict('broken', { diagnoses: [forgeDependency, incompatible], tested_options: testedOptions, repairs: ['tried Update Create: nothing to change'] }),
}

export const pack: Pack = {
  id: 'p1',
  name: 'Create Mismatch',
  description: 'A Forge pack whose mods disagree',
  created_at: '2026-12-01T18:40:00Z',
  latest_revision: 4,
  latest: { number: 4, message: brokenRevision.message, created_at: brokenRevision.created_at, game_version: '1.20.1', loader: 'forge', mod_count: 2, verification: brokenRevision.verification },
}

export const verifiedPack: Pack = {
  ...pack,
  id: 'p2',
  name: 'Cozy Survival',
  latest: { ...pack.latest!, loader: 'fabric', game_version: '1.21.1', mod_count: 9, verification: verdict('verified') },
}

/** a fabric pack whose server boots but whose client crashes on a client-only mod */
export const clientFailedRevision: Revision = {
  pack_id: 'p2',
  number: 6,
  message: 'add PartyAddon',
  created_at: '2026-12-04T06:10:00Z',
  lockfile: { game_version: '1.20.1', loader: 'fabric', loader_version: '0.19.5', mods: [] },
  verification: verdict('verified', {
    client: {
      status: 'failed',
      reason: 'the client exited (code 255)',
      join_seconds: null,
      loader_version: '0.19.5',
      log_excerpt: ['org.spongepowered.asm.mixin.transformer.throwables.MixinTransformerError: An unexpected critical error was encountered', 'Caused by: Critical injection failure: @Inject(method = "render") in partyaddon.mixins.json:WorldMapMixin'],
      diagnoses: [],
      missing_textures: [],
      missing_models: [],
    },
  }),
}

/** the same pack with the mod gone: both halves pass */
export const clientJoinedRevision: Revision = {
  ...clientFailedRevision,
  number: 7,
  message: 'remove PartyAddon',
  verification: verdict('verified', { client: { status: 'joined', reason: null, join_seconds: 96.4, loader_version: '0.19.5', log_excerpt: [], diagnoses: [], missing_textures: [], missing_models: [] } }),
}

/** joined, but the pack left its menu art behind: the aged r6 title screen */
export const missingTexturesRevision: Revision = {
  ...clientFailedRevision,
  number: 8,
  message: 'r6 as exported',
  verification: verdict('verified', {
    client: {
      status: 'joined',
      reason: null,
      join_seconds: 101.2,
      loader_version: '0.19.5',
      log_excerpt: [],
      diagnoses: [],
      missing_textures: ['aged:textures/main_menu_background.png', 'aged:textures/main_menu_background_with_aged.png', 'aged:textures/modrinth.png', 'aged:textures/discord.png', 'aged:textures/language.png'],
      missing_models: ['smallships:natures_spirit_saxaul_brigg#inventory', 'endrem:ancient_portal_frame#eye=end_crystal_eye,facing=south'],
    },
  }),
}

export const crashedServer: DescribedServer = {
  server: { id: 's1', name: 'Cozy Survival r6', pack_id: 'p2', revision: 6, game_version: '1.21.1', loader: 'fabric', port: 25565, memory: '3G', created_at: '2026-12-01T18:48:00Z', ephemeral: false, java_tag: null, autofix: true, backup_interval_hours: 6, preview_of: null, sleep_after_minutes: 30, asleep: false, wake_seconds: 12.5 },
  status: { phase: 'crashed', boot_seconds: null, reason: 'fabric found incompatible mods', players: [], ping: null, error_lines: ['[main/ERROR]: Incompatible mods found!'], loaded_mods: [], exit_code: 1, scheduled: null, restart_needed: false, repairs: ['autofix: install Balm on servers again (from r2) -> r3'], generation: 2, empty_since: null, ready_after_seconds: null },
  address: '100.64.0.15:25565',
  addresses: [
    { label: 'Tailscale', address: '100.64.0.15:25565' },
    { label: 'On your home network', address: '10.0.0.54:25565' },
  ],
  diagnoses: [incompatible],
}

export const onlineServer: DescribedServer = {
  ...crashedServer,
  server: { ...crashedServer.server, id: 's2', name: 'Vanilla 1.21.1', loader: 'vanilla', pack_id: null, revision: null },
  status: { ...crashedServer.status, phase: 'ready', boot_seconds: 2.9, reason: null, error_lines: [], exit_code: null, repairs: [], players: ['fadedlamp'], ping: { version_name: '1.21.1', protocol: 767, players_online: 1, players_max: 20, motd: 'fadedcraft smoke', latency_ms: 2, advertised_mods: 0 }, scheduled: { action: 'restart', at: new Date(Date.now() + 25_000).toISOString(), announce: true } },
  diagnoses: [],
}

export const settings: ServerSettings = {
  settings: { name: 'Vanilla 1.21.1', memory: '3G', java_tag: null, java_default: 'java21', autofix: true, backup_interval_hours: 6, sleep_after_minutes: 30 },
  memory_options: ['2G', '3G', '4G', '6G', '8G'],
  java_options: ['java8', 'java11', 'java17', 'java21', 'java25'],
  schema: [
    { key: 'difficulty', label: 'Difficulty', help: 'How dangerous mobs are.', type: 'choice', options: ['peaceful', 'easy', 'normal', 'hard'], default: 'easy', new_world_only: false, group: 'Gameplay' },
    { key: 'view-distance', label: 'View distance', help: 'Chunks sent around each player.', type: 'integer', min: 3, max: 32, default: '10', new_world_only: false, group: 'Performance' },
    { key: 'level-seed', label: 'Seed', help: 'The number the world is generated from.', type: 'text', default: '', new_world_only: true, group: 'World' },
  ],
  values: [
    ['difficulty', 'easy'],
    ['view-distance', '10'],
    ['level-seed', ''],
  ],
  managed: [['server-port', '25565']],
  world_exists: true,
  running: true,
  restart_needed: false,
}

export const projectPage: ProjectPage = {
  project: {
    id: 'LOpKHB2A',
    slug: 'waystones',
    title: 'Waystones',
    description: 'Teleport from waystone to waystone or craft magical scrolls to warp.',
    body: 'This mod adds **waystone blocks**.\n\nThis mod requires [Balm](https://modrinth.com/mod/balm), which must be installed alongside it.\n\n<center>centered html survives sanitizing</center>',
    icon_url: null,
    project_type: 'mod',
    downloads: 28_600_000,
    followers: 6100,
    categories: ['adventure', 'fabric', 'forge'],
    loaders: ['fabric', 'forge', 'neoforge'],
    game_versions: ['1.21.1'],
    client_side: 'required',
    server_side: 'required',
    published: '2020-01-01T00:00:00Z',
    updated: '2026-11-15T00:00:00Z',
    license: { id: 'LicenseRef-All-Rights-Reserved', name: '', url: null },
    source_url: 'https://github.com/TwelveIterationMods/Waystones',
    issues_url: null,
    wiki_url: null,
    discord_url: null,
    gallery: [],
  },
  members: [{ role: 'Owner', user: { username: 'BlayTheNinth', avatar_url: null } }],
  versions: [{ id: 'v1', name: 'Waystones 21.1.5', version_number: '21.1.5', version_type: 'release', game_versions: ['1.21.1'], loaders: ['fabric'], date_published: '2026-11-15T00:00:00Z', dependencies: [] }],
}

/** the aged server on the rack: up, with necronomicon's two skipped patches, already the newest build */
const necronomiconWarning = {
  id: 'mixin_skipped',
  severity: 'warning' as const,
  title: 'A mod skipped one of its optional patches',
  explanation: 'Mods work by patching Minecraft as it loads. One patch did not fit, but the mod marked it optional, so it was skipped. Necronomicon API already runs the newest build for this Minecraft version, so there is nothing to update to.',
  evidence: ['[22:33:00] [main/WARN]: Mixin apply for mod necronomicon failed necronomicon-common.mixins.json:item.AnimatedItemNameMixin'],
  fixes: [{ label: 'Remove Necronomicon API', action: { kind: 'remove_mod' as const, project_id: 'P1Kv5EAO', title: 'Necronomicon API' }, automatic: false }],
  key: 'mixin_skipped:6b1f0c2a9e44',
}

export const agedServer: DescribedServer = {
  ...onlineServer,
  server: { ...onlineServer.server, id: 's3', name: 'Aged', pack_id: 'a1', revision: 7, loader: 'fabric', game_version: '1.20.1' },
  diagnoses: [{ ...necronomiconWarning, seen: false }],
}

export const agedServerSeen: DescribedServer = { ...agedServer, diagnoses: [{ ...necronomiconWarning, seen: true }] }

/** aged after the fix: levelz needed by a live addon, jobsaddon switched off */
export const agedMods: PackMod[] = [
  { ...mod('jobsaddon', 'JobsAddon'), file_name: 'jobsaddon-1.1.6.jar.disabled' },
  mod('levelz', 'LevelZ'),
  mod('levelz-addon', 'LevelZ Addon'),
  mod('sodium', 'Sodium'),
]

export const agedRevision: Revision = {
  pack_id: 'a1',
  number: 14,
  message: 'Fade: remove Camera Overhaul and First-person Model',
  created_at: '2026-12-05T08:50:00Z',
  lockfile: { game_version: '1.20.1', loader: 'fabric', loader_version: '0.19.5', mods: agedMods },
  verification: null,
}

export const agedGraph: DependencyGraph = {
  titles: { 'id-jobsaddon': 'JobsAddon', 'id-levelz': 'LevelZ', 'id-levelz-addon': 'LevelZ Addon', 'id-sodium': 'Sodium' },
  mods: [
    { project_id: 'id-jobsaddon', title: 'JobsAddon', switched_off: true, needs: ['id-levelz'], needed_by: [], dependents: [], exclusive_dependencies: [] },
    { project_id: 'id-levelz', title: 'LevelZ', switched_off: false, needs: [], needed_by: ['id-levelz-addon'], dependents: ['id-levelz-addon'], exclusive_dependencies: [] },
    { project_id: 'id-levelz-addon', title: 'LevelZ Addon', switched_off: false, needs: ['id-levelz'], needed_by: [], dependents: [], exclusive_dependencies: [] },
    { project_id: 'id-sodium', title: 'Sodium', switched_off: false, needs: [], needed_by: [], dependents: [], exclusive_dependencies: [] },
  ],
}
