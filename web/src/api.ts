// the rust server's json api, typed. every shape here mirrors a struct in server/src.

export type Loader = 'vanilla' | 'fabric' | 'quilt' | 'forge' | 'neoforge' | 'paper'
export type Side = 'required' | 'optional' | 'unsupported' | 'unknown'
export type Phase = 'preparing' | 'installing' | 'starting' | 'ready' | 'crashed' | 'stopped' | 'sleeping'

/** a server not running anything right now (sleeping ones wake on a join) */
export const isDown = (phase: Phase) => phase === 'stopped' || phase === 'crashed' || phase === 'sleeping'

export const MOD_LOADERS: Loader[] = ['fabric', 'neoforge', 'forge', 'quilt']
export const SERVER_LOADERS: Loader[] = ['vanilla', 'paper', 'fabric', 'neoforge', 'forge', 'quilt']

export interface SearchHit {
  project_id: string
  slug: string
  title: string
  description: string
  icon_url: string | null
  author: string
  downloads: number
  follows: number
  categories: string[]
  client_side: string
  server_side: string
  date_modified: string
}

export interface SearchResults {
  hits: SearchHit[]
  offset: number
  limit: number
  total_hits: number
}

export interface PackMod {
  project_id: string
  slug: string
  title: string
  icon_url: string | null
  version_id: string
  version_number: string
  file_name: string
  url: string
  size: number
  client_side: Side
  server_side: Side
  required_by: string | null
}

export interface Lockfile {
  game_version: string
  loader: Loader
  loader_version: string | null
  mods: PackMod[]
  /** .mrpack entries carried verbatim from an import (resource packs, unidentified jars) */
  extra_files?: unknown[]
}

export interface PingResult {
  version_name: string
  protocol: number
  players_online: number
  players_max: number
  motd: string
  latency_ms: number
  advertised_mods: number
}

export type FixAction =
  | { kind: 'raise_memory'; to: string }
  | { kind: 'lower_memory'; to: string }
  | { kind: 'use_java'; tag: string }
  | { kind: 'change_port' }
  | { kind: 'relaunch' }
  | { kind: 'update_loader' }
  | { kind: 'add_mod'; mod_id: string }
  | { kind: 'update_mod'; project_id: string; title: string }
  | { kind: 'pin_mod'; project_id: string; title: string; version_id: string; version_number: string }
  | { kind: 'remove_mod'; project_id: string; title: string }
  | { kind: 'make_client_only'; project_id: string; title: string }
  | { kind: 'remove_stray_file'; file: string }
  | { kind: 'set_property'; key: string; value: string }
  | { kind: 'restore_backup' }

export const PACK_FIXES: FixAction['kind'][] = ['update_loader', 'add_mod', 'update_mod', 'pin_mod', 'remove_mod', 'make_client_only']

export interface TestedOption {
  label: string
  action: FixAction
  boots: boolean
  note: string
}

export interface Fix {
  label: string
  action: FixAction
  automatic: boolean
}

export interface Diagnosis {
  id: string
  severity: 'fatal' | 'warning'
  title: string
  explanation: string
  evidence: string[]
  fixes: Fix[]
  /** warnings only: what "mark as seen" remembers for the pack */
  key?: string | null
  /** a warning already read and marked as seen for this pack */
  seen?: boolean
}

export interface Verification {
  status: 'running' | 'verified' | 'broken'
  boot_seconds: number | null
  reason: string | null
  log_excerpt: string[]
  loaded_mods: string[]
  ping: PingResult | null
  checked_at: string
  memory: string | null
  java_tag: string | null
  repairs: string[]
  diagnoses: Diagnosis[]
  tested_options: TestedOption[]
  /** the client half: a real client with the pack joined the booted server and stayed in */
  client: ClientCheck | null
}

export interface ClientCheck {
  status: 'joined' | 'failed' | 'skipped'
  /** why it failed or was skipped, in plain words */
  reason: string | null
  join_seconds: number | null
  /** the loader version the client ran: the pack's own */
  loader_version: string | null
  log_excerpt: string[]
  diagnoses: Diagnosis[]
  /** textures the client looked up and did not find: checkerboards for players */
  missing_textures: string[]
  /** item or block models the client could not load */
  missing_models: string[]
}

export interface RevisionSummary {
  number: number
  message: string
  created_at: string
  game_version: string
  loader: Loader
  mod_count: number
  verification: Verification | null
  /** what the pack is for, in the player's words; part of the revision */
  theme?: string | null
}

export interface Revision {
  pack_id: string
  number: number
  message: string
  created_at: string
  lockfile: Lockfile
  verification: Verification | null
  theme?: string | null
}

export interface Pack {
  id: string
  name: string
  description: string
  created_at: string
  latest_revision: number
  latest: RevisionSummary | null
}

export interface Unavailable {
  project_id: string
  title: string
  required_by: string | null
  reason: string
}

export interface Conflict {
  project_id: string
  title: string
  incompatible_with: string
  incompatible_with_title: string
}

export interface Diff {
  target_changed: string | null
  added: PackMod[]
  removed: PackMod[]
  changed: { project_id: string; title: string; from: string; to: string }[]
  placements?: { project_id: string; title: string; from: Placement; to: Placement }[]
}

export interface Proposal {
  lockfile: Lockfile
  resolution: { mods: PackMod[]; unavailable: Unavailable[]; conflicts: Conflict[] }
  diff: Diff
  message: string
  /** removals that did not take because another mod needs them */
  kept: Kept[]
}

export interface Kept {
  project_id: string
  title: string
  required_by: string | null
  required_by_title: string | null
}

/** one mod's place in a revision's dependency graph, read from its build on Modrinth */
export interface DependencyNode {
  project_id: string
  title: string
  /** shipped as .jar.disabled: the game never loads it, so what it needs does not count */
  switched_off: boolean
  needs: string[]
  needed_by: string[]
  /** what "remove with what needs it" also removes */
  dependents: string[]
  /** what "remove with its dependencies" also removes */
  exclusive_dependencies: string[]
}

export interface DependencyGraph {
  mods: DependencyNode[]
  titles: Record<string, string>
}

/** a vanilla stat a mod changed on a player, which stays after the mod is removed */
export interface ChangedStat {
  attribute: string
  label: string
  base: number
  vanilla: number
  /** the config line that most likely set it */
  likely_source: string | null
}

export interface PlayerStats {
  uuid: string
  name: string
  changed: ChangedStat[]
}

export interface Edit {
  add?: string[]
  remove?: string[]
  game_version?: string
  loader?: Loader
  update_all?: boolean
  restore_from?: number
  pin?: Record<string, string>
  message?: string
  allow_partial?: boolean
  /** also remove every mod that needs a removed one */
  remove_dependents?: boolean
  /** also remove what only the removed mods needed */
  remove_exclusive_dependencies?: boolean
  /** project id or slug -> where the mod runs */
  placements?: Record<string, Placement>
}

/** where a mod in a pack runs; server_only keeps it off players' machines */
export type Placement = 'both' | 'server_only' | 'client_only'

/** a mod that could stay off players' computers, by its author's label */
export interface ServerOnlyCandidate {
  project_id: string
  slug: string
  title: string
  label: 'server only' | 'optional on clients'
  why: string
  /** ticked by default: only author-labeled server-only mods */
  suggested: boolean
}

/** how a lockfile entry's sides read as a placement (mirrors `placement.rs`) */
export const placementOf = (mod: { client_side: string; server_side: string }): Placement =>
  mod.client_side === 'unsupported' ? 'server_only' : mod.server_side === 'unsupported' ? 'client_only' : 'both'

export interface Server {
  id: string
  name: string
  pack_id: string | null
  revision: number | null
  game_version: string
  loader: Loader
  port: number
  memory: string
  created_at: string
  ephemeral: boolean
  java_tag: string | null
  autofix: boolean
  backup_interval_hours: number
  /** set on a preview: the real server whose world this copies */
  preview_of: string | null
  /** minutes empty before it sleeps (stops and wakes on a join); 0 never */
  sleep_after_minutes: number
  asleep: boolean
  wake_seconds: number | null
}

export interface ServerStatus {
  phase: Phase
  boot_seconds: number | null
  reason: string | null
  players: string[]
  ping: PingResult | null
  error_lines: string[]
  loaded_mods: string[]
  exit_code: number | null
  scheduled: { action: 'restart' | 'stop'; at: string; announce: boolean } | null
  restart_needed: boolean
  repairs: string[]
  generation: number
  /** when the last player left; null while someone plays */
  empty_since: string | null
  ready_after_seconds: number | null
}

/** a server's reusable setup: fadedcraft settings, chosen server.properties values, hand-edited config files */
export interface Preset {
  id: string
  name: string
  created_at: string
  source_server: string | null
  settings: { memory: string; java_tag: string | null; autofix: boolean; backup_interval_hours: number; sleep_after_minutes: number }
  properties: [string, string][]
  files: { path: string; content: string }[]
}

/** a fork either copies the original's world or lets minecraft make a new one */
export type WorldChoice = 'copy' | 'fresh'

export interface DescribedServer {
  server: Server
  status: ServerStatus
  address: string
  addresses: { label: string; address: string }[]
  diagnoses: Diagnosis[]
}

export interface Targets {
  releases: string[]
  loaders: Partial<Record<Loader, string[] | null>>
  unknown_because: Partial<Record<Loader, string>>
}

export interface Countdown {
  delay_seconds: number
  announce: boolean
  message?: string
}

export interface Setting {
  key: string
  label: string
  help: string
  type: 'boolean' | 'integer' | 'choice' | 'text'
  min?: number
  max?: number
  options?: string[]
  default: string
  new_world_only: boolean
  group: string
}

export interface ServerSettings {
  settings: { name: string; memory: string; java_tag: string | null; java_default: string; autofix: boolean; backup_interval_hours: number; sleep_after_minutes: number }
  memory_options: string[]
  java_options: string[]
  schema: Setting[]
  values: [string, string][]
  managed: [string, string][]
  world_exists: boolean
  running: boolean
  restart_needed: boolean
}

export interface SaveThen {
  then?: 'save' | 'restart'
  countdown?: Countdown
}

export interface Backup {
  name: string
  size: number
  created_at: string
  reason: string
}

export interface BackupList {
  backups: Backup[]
  interval_hours: number
  kept: number
  remote: string | null
  last_sync: { remote: string; ok: boolean; message: string; at: string } | null
  directory: string
}

export interface ProjectVersion {
  id: string
  name: string
  version_number: string
  version_type: string
  game_versions: string[]
  loaders: string[]
  date_published: string
  dependencies: { project_id: string | null; version_id: string | null; dependency_type: string }[]
}

export interface ProjectPage {
  project: {
    id: string
    slug: string
    title: string
    description: string
    body: string
    icon_url: string | null
    project_type: string
    downloads: number
    followers: number
    categories: string[]
    loaders: string[]
    game_versions: string[]
    client_side: string
    server_side: string
    published: string
    updated: string
    license: { id: string; name: string; url: string | null } | null
    source_url: string | null
    issues_url: string | null
    wiki_url: string | null
    discord_url: string | null
    gallery: { url: string; title: string | null; description: string | null; featured: boolean }[]
  }
  members: { role: string; user: { username: string; avatar_url: string | null } }[]
  versions: ProjectVersion[]
}

export interface Fit {
  fits: boolean
  already: boolean
  brings?: string[]
  unavailable?: Unavailable[]
  conflicts?: Conflict[]
  changes_others?: { project_id: string; title: string; from: string; to: string }[]
}

/** what an .mrpack import kept, so the person sees nothing went missing */
export interface MrpackImportReport {
  name: string
  source_version: string
  /** mod jars modrinth could not identify; kept as-is but not editable */
  unmatched_files: string[]
  override_files: number
  /** resource packs, shaders and datapacks, kept as-is */
  kept_non_mods: string[]
  lockfile: Lockfile
}

export async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, {
    ...init,
    headers: { 'content-type': 'application/json', ...(init?.headers ?? {}) },
  })
  const body = await response.json().catch(() => ({}))
  if (!response.ok) throw new Error(body.error ?? `${response.status} ${response.statusText}`)
  return body as T
}

export const post = <T>(path: string, body: unknown = {}) => request<T>(path, { method: 'POST', body: JSON.stringify(body) })

export const api = {
  gameVersions: () => request<{ version: string; major: boolean }[]>('/api/meta/game-versions'),
  categories: () => request<{ name: string; icon: string }[]>('/api/meta/categories'),
  search: (params: Record<string, string | number | undefined>) => {
    const query = new URLSearchParams()
    Object.entries(params).forEach(([key, value]) => value !== undefined && value !== '' && query.set(key, String(value)))
    return request<SearchResults>(`/api/mods/search?${query}`)
  },
  packs: () => request<Pack[]>('/api/packs'),
  pack: (id: string) => request<{ pack: Pack; revisions: RevisionSummary[] }>(`/api/packs/${id}`),
  revision: (id: string, number: number) => request<Revision>(`/api/packs/${id}/revisions/${number}`),
  dependencies: (id: string, number: number) => request<DependencyGraph>(`/api/packs/${id}/revisions/${number}/dependencies`),
  createPack: (body: { name: string; description?: string; game_version: string; loader: Loader; mods?: string[]; allow_partial?: boolean }) =>
    post<{ created: boolean; id?: string; revision?: number; proposal: Proposal }>('/api/packs', body),
  importPack: (project: string) =>
    post<{ id: string; revision: number; report: { name: string; source_version: string; unmatched_files: string[]; override_files: number; lockfile: Lockfile } }>(
      '/api/packs/import',
      { project },
    ),
  /** upload an .mrpack file as a brand-new pack (r1), its overrides and resource packs kept */
  importFile: (file: File) =>
    request<{ id: string; revision: number; report: MrpackImportReport }>(`/api/packs/import-file?file_name=${encodeURIComponent(file.name)}`, {
      method: 'POST',
      body: file,
      headers: { 'content-type': 'application/octet-stream' },
    }),
  deletePack: (id: string) => request<{ deleted: boolean }>(`/api/packs/${id}`, { method: 'DELETE' }),
  renamePack: (id: string, name: string) => request<Pack>(`/api/packs/${id}`, { method: 'PATCH', body: JSON.stringify({ name }) }),
  preview: (id: string, edit: Edit) => post<Proposal>(`/api/packs/${id}/preview`, edit),
  commit: (id: string, edit: Edit) =>
    post<{ committed: boolean; revision?: number; reason?: string; proposal: Proposal }>(`/api/packs/${id}/revisions`, edit),
  diff: (id: string, from: number, to: number) => request<Diff>(`/api/packs/${id}/diff?from=${from}&to=${to}`),
  /** `conversationId`: the Fade chat whose card started it; the app tells that chat when the verdict is in */
  verify: (id: string, number: number, conversationId?: string | null) =>
    post<{ started: boolean; server_id: string }>(`/api/packs/${id}/revisions/${number}/verify`, conversationId ? { conversation_id: conversationId } : {}),
  fork: (id: string, name: string, revision?: number) => post<{ id: string }>(`/api/packs/${id}/fork`, { name, revision }),
  mrpackUrl: (id: string, number: number) => `/api/packs/${id}/revisions/${number}/mrpack`,
  servers: () => request<DescribedServer[]>('/api/servers'),
  server: (id: string) => request<DescribedServer>(`/api/servers/${id}`),
  createServer: (body: { name: string; pack_id?: string; revision?: number; game_version?: string; loader?: Loader; memory?: string; preset_id?: string }) =>
    post<DescribedServer>('/api/servers', body),
  presets: () => request<Preset[]>('/api/presets'),
  savePreset: (name: string, serverId: string) => post<Preset>('/api/presets', { name, server_id: serverId }),
  deletePreset: (id: string) => request<{ deleted: boolean }>(`/api/presets/${id}`, { method: 'DELETE' }),
  applyPreset: (serverId: string, presetId: string) => post<DescribedServer>(`/api/servers/${serverId}/preset`, { preset_id: presetId }),
  forkServer: (serverId: string, body: { name: string; pack_id?: string; revision?: number; world: WorldChoice }) =>
    post<DescribedServer>(`/api/servers/${serverId}/fork`, body),
  stopServer: (id: string) => post(`/api/servers/${id}/stop`),
  startServer: (id: string) => post(`/api/servers/${id}/start`),
  deleteServer: (id: string) => request(`/api/servers/${id}`, { method: 'DELETE' }),
  projectVersions: (id: string) =>
    request<{ id: string; version_number: string; version_type: string; game_versions: string[]; loaders: string[]; date_published: string }[]>(
      `/api/mods/${id}/versions`,
    ),
  logs: (id: string) => request<{ lines: string[] }>(`/api/servers/${id}/logs?lines=800`),
  targets: () => request<Targets>('/api/meta/targets'),
  projectPage: (id: string) => request<ProjectPage>(`/api/mods/${id}/page`),
  fit: (id: string, pack: string) => request<Fit>(`/api/mods/${id}/fit?pack=${pack}`),
  /** mods on both sides whose authors say only the server needs them (server_only.rs) */
  serverOnly: (id: string, number: number) => request<{ revision: number; candidates: ServerOnlyCandidate[] }>(`/api/packs/${id}/revisions/${number}/server-only`),
  verifyWith: (id: string, number: number, autofix: boolean) =>
    post<{ started: boolean; server_id: string }>(`/api/packs/${id}/revisions/${number}/verify`, { autofix }),
  fixRevision: (id: string, number: number, action: FixAction) =>
    post<{ revision: number; message: string }>(`/api/packs/${id}/revisions/${number}/fix`, { action }),
  restartServer: (id: string, countdown: Countdown) => post<DescribedServer>(`/api/servers/${id}/restart`, countdown),
  stopServerIn: (id: string, countdown: Countdown) => post(`/api/servers/${id}/stop`, countdown),
  cancelScheduled: (id: string) => request(`/api/servers/${id}/scheduled`, { method: 'DELETE' }),
  command: (id: string, command: string) => post<{ output: string }>(`/api/servers/${id}/command`, { command }),
  players: (id: string) => request<{ players: { player: PlayerStats; online: boolean }[] }>(`/api/servers/${id}/players`),
  setFileKeys: (id: string, path: string, changes: [string, string][]) =>
    // a running server's change is queued (`queued`) and written at its next start, after its mods saved their own settings
    post<{ saved: boolean; queued: boolean; restart_needed: boolean; outcome: string }>(`/api/servers/${id}/files/keys`, { path, changes }),
  resetPlayerStats: (id: string, player?: string) => post<{ reset: string[] }>(`/api/servers/${id}/players/reset`, { player }),
  markWarningSeen: (packId: string, key: string, seen: boolean) =>
    request<{ seen: boolean }>(`/api/packs/${packId}/seen-warnings/${encodeURIComponent(key)}`, { method: seen ? 'PUT' : 'DELETE' }),
  fixServer: (id: string, action: FixAction, countdown?: Countdown) =>
    post<{ description: string }>(`/api/servers/${id}/fix`, { action, countdown }),
  settings: (id: string) => request<ServerSettings>(`/api/servers/${id}/settings`),
  saveSettings: (id: string, body: Record<string, unknown> & SaveThen) =>
    request<{ saved: boolean; outcome: string }>(`/api/servers/${id}/settings`, { method: 'PUT', body: JSON.stringify(body) }),
  files: (id: string) => request<{ files: { path: string; size: number; modified: string | null }[] }>(`/api/servers/${id}/files`),
  readFile: (id: string, path: string) => request<{ path: string; content: string }>(`/api/servers/${id}/files/content?path=${encodeURIComponent(path)}`),
  writeFile: (id: string, path: string, content: string, then: SaveThen) =>
    request<{ saved: boolean; outcome: string }>(`/api/servers/${id}/files/content`, { method: 'PUT', body: JSON.stringify({ path, content, ...then }) }),
  fileHistory: (id: string, path: string) =>
    request<{ edits: { id: number; before: string | null; after: string; edited_at: string }[] }>(`/api/servers/${id}/files/history?path=${encodeURIComponent(path)}`),
  backups: (id: string) => request<BackupList>(`/api/servers/${id}/backups`),
  takeBackup: (id: string) => post<{ backup: Backup }>(`/api/servers/${id}/backups`),
  restoreBackup: (id: string, name: string) => post<{ outcome: string }>(`/api/servers/${id}/backups/restore`, { name }),
  newWorld: (id: string) => post<{ outcome: string }>(`/api/servers/${id}/new-world`),
}

export const formatCount = (value: number) =>
  value >= 1e6 ? `${(value / 1e6).toFixed(1)}M` : value >= 1e3 ? `${(value / 1e3).toFixed(1)}k` : `${value}`

export const loaderLabel = (loader: Loader) =>
  ({ vanilla: 'Vanilla', fabric: 'Fabric', quilt: 'Quilt', forge: 'Forge', neoforge: 'NeoForge', paper: 'Paper' })[loader]
