// moving a live world to another revision of its pack: the plan (with a scan of
// the world for what removed mods own), the playable preview, and the move.
// mirrors server/src/upgrade.rs and world_scan.rs.

import { post, request, type DescribedServer, type Diff, type Server } from './api'
import type { PlayerStats } from './api'

export interface ModFootprint {
  mod_id: string
  chunks: number
  entity_chunks: number
  examples: string[]
  players: string[]
  dimensions: string[]
  mentions: number
}

export interface Leaving {
  project_id: string
  title: string
  mod_ids: string[]
  footprints: ModFootprint[]
}

export interface UpgradePlan {
  from_revision: number
  to_revision: number
  diff: Diff
  leaving: Leaving[]
  scan: { worlds: string[]; chunks_read: number; unreadable_chunks: number }
  preview: Server | null
  preview_booted: boolean
  /** players whose vanilla stats a mod changed; the move can put them back */
  players?: PlayerStats[]
}

export const upgradeApi = {
  plan: (id: string, revision?: number) => request<UpgradePlan>(`/api/servers/${id}/upgrade${revision ? `?revision=${revision}` : ''}`),
  startPreview: (id: string, revision?: number) => post<DescribedServer>(`/api/servers/${id}/preview`, { revision }),
  endPreview: (id: string) => request<{ ended: string }>(`/api/servers/${id}/preview`, { method: 'DELETE' }),
  move: (id: string, resetPlayerStats = true) => post<{ description: string; server: DescribedServer }>(`/api/servers/${id}/move`, { reset_player_stats: resetPlayerStats }),
  setSpawn: (id: string, player: string) => post<{ output: string }>(`/api/servers/${id}/spawn`, { player }),
}
