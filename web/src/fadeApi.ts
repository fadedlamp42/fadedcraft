// Fade, the ghost assistant: his switch, the chat, and the cards he proposes.
// mirrors server/src/fade.rs and fade_tools.rs. Fade only ever proposes;
// applying a card goes through the app's normal routes (api.commit, api.saveSettings).

import { post, request, type Loader, type Placement } from './api'
import type { DriveStep } from './fadeDrive'

export interface FadeStatus {
  enabled: boolean
  /** the settings switch itself; `enabled` is false without a key even when this is on */
  switch: boolean
  has_key: boolean
  model: string
  spent_today_usd: number
  daily_cap_usd: number
  /** web search exists only when the machine has an Exa key; `enabled` is the key plus the switch */
  web_search?: { configured: boolean; enabled: boolean }
  /** he can read fadedcraft's own source (read-only) */
  code_reading?: boolean
}

export type FadeCard =
  | {
      kind: 'pack_change'
      pack_id: string
      reason: string
      edit: { add: string[]; remove: string[]; message: string | null; game_version?: string | null; loader?: Loader | null; update_all?: boolean; allow_partial?: boolean; remove_dependents?: boolean; remove_exclusive_dependencies?: boolean; placements?: Record<string, Placement>; pin?: Record<string, string>; restore_from?: number | null }
      added: string[]
      /** "C2ME: server only" */
      placed?: string[]
      removed: string[]
      retarget?: string | null
      updated?: number
      /** every build that moves: "Small Ships: 2.0.2 -> 2.0.0-b1.4" */
      builds_changed?: string[]
      /** the earlier revision this goes back to, when it is a restore */
      restores?: number | null
      left_out?: string[]
    }
  | { kind: 'server_action'; server_id: string; server_name: string; action: 'start' | 'stop' | 'restart'; countdown_seconds: number; reason: string }
  | { kind: 'preview'; server_id: string; server_name: string; revision: number; reason: string }
  | { kind: 'move'; server_id: string; server_name: string; revision: number; could_not_load: string[]; reason: string }
  | { kind: 'end_preview'; server_id: string; server_name: string; reason: string }
  | { kind: 'server_settings'; server_id: string; server_name: string; reason: string; properties: [string, string][]; notes?: string[] }
  | { kind: 'reset_player_stats'; server_id: string; server_name: string; player: string | null; players: { name: string; online: boolean; changes: string[] }[]; reason: string }
  | { kind: 'command'; server_id: string; server_name: string; command: string; reason: string }
  | { kind: 'config_change'; server_id: string; server_name: string; path: string; changes: [string, string, string][]; reason: string }
  | { kind: 'bundle_change'; bundle_id: string | null; name: string; description: string; project_ids: string[]; added: string[]; removed: string[]; reason: string }
  | { kind: 'drive'; steps: DriveStep[] }
  | { kind: 'new_pack'; name: string; game_version: string; loader: Loader; mods: string[]; bundle_ids: string[]; mod_count: number; left_out: string[]; reason: string }
  | { kind: 'verify'; pack_id: string; pack_name: string; revision: number; reason: string }
  | { kind: 'new_server'; pack_id: string; pack_name: string; revision: number; name: string; memory: string | null; preflight: 'passed' | 'running' | 'failed' | 'not run'; reason: string }
  /** her words about a mod, written down when she taps Apply (fade_taste.rs) */
  | { kind: 'rating'; project_id: string; title: string; who: string; pack_id: string | null; ratings: [string, number][]; reason: string }
  /** a keep mark on one mod, or a category made non-negotiable; keep false takes it off */
  | { kind: 'keep'; pack_id: string; pack_name: string; keep: boolean; who: string; project_id: string | null; title: string | null; category: string | null; reason: string }
  /** the pack's theme, as a new revision with the same mods */
  | { kind: 'theme'; pack_id: string; pack_name: string; theme: string; before: string | null; reason: string }

/** what broke when Fade could not answer (fade_failure.rs): `reply` is its sentence, `detail` the raw error */
export interface FadeFailure {
  kind: string
  detail: string
}

export interface FadeTurn {
  conversation_id: string
  reply: string
  mood: 'ok' | 'tired' | 'off' | 'oops'
  cards: FadeCard[]
  spent_today_usd: number
  failure?: FadeFailure
}

/** `fresh`: arrived in this sitting, so it animates in (never set on messages read back from the log) */
/** a thread: one conversation with Fade, listed on every device (server/src/fade_threads.rs) */
export interface FadeThread {
  id: string
  title: string | null
  /** 'auto' when Fade named it, 'person' once renamed by hand (then never renamed again) */
  title_source: 'auto' | 'person' | null
  created_at: string
  last_active_at: string
  /** the opening words of its first message */
  opening: string | null
  messages: number
}

/** what the app writes into a chat by itself when a pre-flight Fade started is over (server/src/fade_reports.rs) */
export const FINISHED = 'Finished:'

/** `images`: a fresh message's data urls, or a stored message's image ids */
export type FadeMessage =
  | { role: 'user' | 'assistant'; content: string; images?: string[]; fresh?: boolean }
  | { role: 'card'; card: FadeCard; fresh?: boolean; delayMs?: number }
  /** a turn that failed: what broke in one sentence, the raw error behind a details tap */
  | { role: 'failure'; content: string; failure: FadeFailure; fresh?: boolean }

export const fadeApi = {
  status: () => request<FadeStatus>('/api/fade'),
  setEnabled: (enabled: boolean) => request<FadeStatus>('/api/fade', { method: 'PUT', body: JSON.stringify({ enabled }) }),
  setWebSearch: (on: boolean) => request<FadeStatus>('/api/fade', { method: 'PUT', body: JSON.stringify({ web_search: on }) }),
  /** `player`: who this device says is playing (Settings), so ratings are written under that name */
  chat: (message: string, conversationId: string | null, page: string, screen: { target: string; label: string }[] = [], images: string[] = [], player = '') =>
    post<FadeTurn>('/api/fade/chat', { message, conversation_id: conversationId, page, screen, images, player: player || undefined }),
  /** `thinking`: he is mid-turn right now (the app started it: a pre-flight finished); his reply is not in `messages` until it is whole */
  conversation: (id: string) => request<{ messages: FadeMessage[]; thinking?: boolean; thread: FadeThread | null }>(`/api/fade/conversations/${encodeURIComponent(id)}`),
  threads: () => request<{ threads: FadeThread[] }>('/api/fade/threads'),
  thread: (id: string) => request<FadeThread>(`/api/fade/threads/${encodeURIComponent(id)}`),
  renameThread: (id: string, title: string) => request<FadeThread>(`/api/fade/threads/${encodeURIComponent(id)}`, { method: 'PATCH', body: JSON.stringify({ title }) }),
}
