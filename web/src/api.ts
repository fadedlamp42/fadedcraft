// the rust server's json api, typed. every shape here mirrors a struct in server/src.

export type Loader = 'vanilla' | 'fabric' | 'quilt' | 'forge' | 'neoforge' | 'paper'
export type Side = 'required' | 'optional' | 'unsupported' | 'unknown'
export type Phase = 'preparing' | 'installing' | 'starting' | 'ready' | 'crashed' | 'stopped'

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

export interface Verification {
  status: 'running' | 'verified' | 'broken'
  boot_seconds: number | null
  reason: string | null
  log_excerpt: string[]
  loaded_mods: string[]
  ping: PingResult | null
  checked_at: string
}

export interface RevisionSummary {
  number: number
  message: string
  created_at: string
  game_version: string
  loader: Loader
  mod_count: number
  verification: Verification | null
}

export interface Revision {
  pack_id: string
  number: number
  message: string
  created_at: string
  lockfile: Lockfile
  verification: Verification | null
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
}

export interface Proposal {
  lockfile: Lockfile
  resolution: { mods: PackMod[]; unavailable: Unavailable[]; conflicts: Conflict[] }
  diff: Diff
  message: string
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
}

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
}

export interface DescribedServer {
  server: Server
  status: ServerStatus
  address: string
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, {
    ...init,
    headers: { 'content-type': 'application/json', ...(init?.headers ?? {}) },
  })
  const body = await response.json().catch(() => ({}))
  if (!response.ok) throw new Error(body.error ?? `${response.status} ${response.statusText}`)
  return body as T
}

const post = <T>(path: string, body: unknown = {}) => request<T>(path, { method: 'POST', body: JSON.stringify(body) })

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
  createPack: (body: { name: string; description?: string; game_version: string; loader: Loader; mods?: string[]; allow_partial?: boolean }) =>
    post<{ created: boolean; id?: string; proposal: Proposal }>('/api/packs', body),
  importPack: (project: string) =>
    post<{ id: string; revision: number; report: { name: string; source_version: string; unmatched_files: string[]; override_files: number; lockfile: Lockfile } }>(
      '/api/packs/import',
      { project },
    ),
  deletePack: (id: string) => request<{ deleted: boolean }>(`/api/packs/${id}`, { method: 'DELETE' }),
  preview: (id: string, edit: Edit) => post<Proposal>(`/api/packs/${id}/preview`, edit),
  commit: (id: string, edit: Edit) =>
    post<{ committed: boolean; revision?: number; reason?: string; proposal: Proposal }>(`/api/packs/${id}/revisions`, edit),
  diff: (id: string, from: number, to: number) => request<Diff>(`/api/packs/${id}/diff?from=${from}&to=${to}`),
  verify: (id: string, number: number) => post<{ started: boolean; server_id: string }>(`/api/packs/${id}/revisions/${number}/verify`),
  fork: (id: string, name: string, revision?: number) => post<{ id: string }>(`/api/packs/${id}/fork`, { name, revision }),
  mrpackUrl: (id: string, number: number) => `/api/packs/${id}/revisions/${number}/mrpack`,
  servers: () => request<DescribedServer[]>('/api/servers'),
  server: (id: string) => request<DescribedServer>(`/api/servers/${id}`),
  createServer: (body: { name: string; pack_id?: string; revision?: number; game_version?: string; loader?: Loader; memory?: string }) =>
    post<DescribedServer>('/api/servers', body),
  stopServer: (id: string) => post(`/api/servers/${id}/stop`),
  startServer: (id: string) => post(`/api/servers/${id}/start`),
  deleteServer: (id: string) => request(`/api/servers/${id}`, { method: 'DELETE' }),
  projectVersions: (id: string) =>
    request<{ id: string; version_number: string; version_type: string; game_versions: string[]; loaders: string[]; date_published: string }[]>(
      `/api/mods/${id}/versions`,
    ),
  logs: (id: string) => request<{ lines: string[] }>(`/api/servers/${id}/logs?lines=800`),
}

export const formatCount = (value: number) =>
  value >= 1e6 ? `${(value / 1e6).toFixed(1)}M` : value >= 1e3 ? `${(value / 1e3).toFixed(1)}k` : `${value}`

export const loaderLabel = (loader: Loader) =>
  ({ vanilla: 'Vanilla', fabric: 'Fabric', quilt: 'Quilt', forge: 'Forge', neoforge: 'NeoForge', paper: 'Paper' })[loader]
