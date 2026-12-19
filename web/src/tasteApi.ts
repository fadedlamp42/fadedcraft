// what players think of mods and what fadedcraft has read about them.
// mirrors server/src/taste.rs, mod_fit.rs, mod_reports.rs and api_insights.rs

import { post, request } from './api'

export interface TasteWord {
  word: string
  starter: boolean
  hidden: boolean
  /** current ratings that use it; the words she uses come first */
  uses: number
}

export interface ModRating {
  project_id: string
  title: string
  word: string
  /** 1 is "never show me this again", 5 neutral, 10 "amazing" */
  strength: number
  who: string
  /** null: the mod in general; set: only in that pack */
  pack_id: string | null
  valid_from: string
}

export interface ProtectedCategory {
  category: string
  who: string
  since: string
}

export interface Kept {
  project_id: string
  title: string
  who: string
  since: string
}

export interface Fit {
  score: number
  reason: string
}

export interface Overlap {
  mechanic: string
  /** "Fabric Seasons: changes biome temperatures by season" */
  mods: string[]
  project_ids: string[]
}

export interface PackTasteMod {
  project_id: string
  slug: string
  title: string
  icon_url: string | null
  required_by: string | null
  categories: string[]
  ratings: ModRating[]
  kept: Kept | null
  /** why it may not be removed (a keep mark or a non-negotiable category) */
  protected: string | null
  fit: Fit | null
  /** what the mod is, from its jar report */
  summary: string | null
}

export interface PackTaste {
  revision: number
  theme: string | null
  mods: PackTasteMod[]
  words: TasteWord[]
  categories: ProtectedCategory[]
  overlaps: Overlap[]
  /** mods whose builds have no report yet */
  unread: number
  fits_pending: boolean
}

export interface ModReport {
  summary: string
  adds: string[]
  mechanics: { mechanic: string; kind: 'changes' | 'shows'; how: string }[]
  runs_on: string
  watch_out: string[]
}

/** the liking word is built in: low means Fade never suggests the mod again */
export const LIKING = 'liking'

/** what each end of the 1-10 scale means, in her words (12-18) */
export function strengthWords(strength: number): string {
  if (strength <= 1) return 'never show me this again'
  if (strength <= 3) return 'not for me'
  if (strength <= 4) return 'meh'
  if (strength === 5) return 'neutral'
  if (strength <= 7) return 'nice'
  if (strength <= 9) return 'love it'
  return 'amazing'
}

/** Modrinth categories that cover what she calls non-negotiable, in her words */
export const CATEGORY_WORDS: Record<string, string> = {
  decoration: 'furniture, shelves, countertops, building',
  food: 'farming, cooking, drinks',
  storage: 'chests, backpacks, sorting',
  adventure: 'dungeons, quests, exploring',
  mobs: 'animals and creatures',
  magic: 'magic',
  technology: 'machines',
  worldgen: 'new biomes and structures',
  equipment: 'weapons, tools, armor',
  transportation: 'boats, carts, travel',
}

export const tasteApi = {
  overview: () =>
    request<{
      words: TasteWord[]
      categories: ProtectedCategory[]
      players: string[]
    }>('/api/taste'),
  addWord: (word: string, who: string) => post<{ word: string }>('/api/taste/words', { word, who }),
  hideWord: (word: string, hidden: boolean) =>
    request<{ word: string; hidden: boolean }>(`/api/taste/words/${encodeURIComponent(word)}`, { method: 'PATCH', body: JSON.stringify({ hidden }) }),
  ratings: (projectId: string, packId?: string | null) =>
    request<{ ratings: ModRating[] }>(`/api/taste/ratings?project=${encodeURIComponent(projectId)}${packId ? `&pack=${encodeURIComponent(packId)}` : ''}`),
  /** strength null clears the rating */
  rate: (rating: { project_id: string; title: string; word: string; strength: number | null; who: string; pack_id: string | null }) =>
    request<{ ratings: ModRating[] }>('/api/taste/ratings', {
      method: 'PUT',
      body: JSON.stringify(rating),
    }),
  protectCategory: (category: string, who: string) =>
    request<{ categories: ProtectedCategory[] }>(`/api/taste/categories/${encodeURIComponent(category)}`, { method: 'PUT', body: JSON.stringify({ who }) }),
  unprotectCategory: (category: string) => request<{ categories: ProtectedCategory[] }>(`/api/taste/categories/${encodeURIComponent(category)}`, { method: 'DELETE' }),
  packTaste: (packId: string) => request<PackTaste>(`/api/packs/${packId}/taste`),
  keep: (packId: string, projectId: string, who: string) =>
    request<{ kept: Kept[] }>(`/api/packs/${packId}/keeps/${projectId}`, {
      method: 'PUT',
      body: JSON.stringify({ who }),
    }),
  unkeep: (packId: string, projectId: string) =>
    request<{ kept: Kept[] }>(`/api/packs/${packId}/keeps/${projectId}`, {
      method: 'DELETE',
    }),
  setTheme: (packId: string, theme: string) =>
    post<{ revision: number; changed: boolean }>(`/api/packs/${packId}/theme`, {
      theme,
    }),
  overlaps: (packId: string, revision: number) => request<{ overlaps: Overlap[]; unread: number; reading?: boolean }>(`/api/packs/${packId}/revisions/${revision}/overlaps`),
  report: (packId: string, project: string) =>
    request<{
      report: ModReport | null
      error: string | null
      evidence: {
        items: number
        blocks: number
        creatures: number
        names: string[]
        needs: string[]
      }
    }>(`/api/packs/${packId}/mods/${encodeURIComponent(project)}/report`),
}
