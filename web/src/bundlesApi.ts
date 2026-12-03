// bundles ("micro packs"): reusable sets of mods packs are built from, and the
// plain-language summary of what a pack changes. mirrors server/src/bundles.rs
// and summary.rs

import { post, request } from './api'

export interface BundleMod {
  project_id: string
  title: string
  icon_url: string | null
}

export interface Bundle {
  id: string
  name: string
  description: string
  created_at: string
  mods: BundleMod[]
  /** packs built with this bundle */
  used_by: { pack_id: string; name: string }[]
}

export interface PackBundle {
  bundle: Bundle
  excluded: string[]
  /** mods of the bundle the pack's newest revision lacks: what the bundle gained since */
  missing: BundleMod[]
}

export interface SummaryMod {
  project_id: string
  title: string
  summary: string
  icon_url: string | null
  required_by: string | null
}

export interface PackSummary {
  rule_changers: SummaryMod[]
  topics: { key: string; title: string; mods: SummaryMod[] }[]
}

export const bundlesApi = {
  list: () => request<Bundle[]>('/api/bundles'),
  create: (name: string, description: string, projectIds: string[]) => post<Bundle>('/api/bundles', { name, description, project_ids: projectIds }),
  get: (id: string) => request<Bundle>(`/api/bundles/${id}`),
  update: (id: string, name: string, description: string, projectIds: string[]) =>
    request<Bundle>(`/api/bundles/${id}`, { method: 'PUT', body: JSON.stringify({ name, description, project_ids: projectIds }) }),
  remove: (id: string) => request<{ deleted: boolean }>(`/api/bundles/${id}`, { method: 'DELETE' }),
  ofPack: (packId: string) => request<PackBundle[]>(`/api/packs/${packId}/bundles`),
  recordUse: (packId: string, bundleId: string, excluded: string[]) => post<PackBundle[]>(`/api/packs/${packId}/bundles`, { bundle_id: bundleId, excluded }),
  stopUsing: (packId: string, bundleId: string) => request<PackBundle[]>(`/api/packs/${packId}/bundles/${bundleId}`, { method: 'DELETE' }),
  summary: (packId: string, revision: number) => request<PackSummary>(`/api/packs/${packId}/revisions/${revision}/summary`),
}
