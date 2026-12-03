// Fade, the ghost assistant: his switch, the chat, and the cards he proposes.
// mirrors server/src/fade.rs and fade_tools.rs. Fade only ever proposes;
// applying a card goes through the app's normal routes (api.commit, api.saveSettings).

import { post, request } from './api'
import type { DriveStep } from './fadeDrive'

export interface FadeStatus {
  enabled: boolean
  /** the settings switch itself; `enabled` is false without a key even when this is on */
  switch: boolean
  has_key: boolean
  model: string
  spent_today_usd: number
  daily_cap_usd: number
}

export type FadeCard =
  | { kind: 'pack_change'; pack_id: string; reason: string; edit: { add: string[]; remove: string[]; message: string | null }; added: string[]; removed: string[] }
  | { kind: 'server_settings'; server_id: string; server_name: string; reason: string; properties: [string, string][] }
  | { kind: 'bundle_change'; bundle_id: string | null; name: string; description: string; project_ids: string[]; added: string[]; removed: string[]; reason: string }
  | { kind: 'drive'; steps: DriveStep[] }

export interface FadeTurn {
  conversation_id: string
  reply: string
  mood: 'ok' | 'tired' | 'off' | 'oops'
  cards: FadeCard[]
  spent_today_usd: number
}

export type FadeMessage = { role: 'user' | 'assistant'; content: string } | { role: 'card'; card: FadeCard }

export const fadeApi = {
  status: () => request<FadeStatus>('/api/fade'),
  setEnabled: (enabled: boolean) => request<FadeStatus>('/api/fade', { method: 'PUT', body: JSON.stringify({ enabled }) }),
  chat: (message: string, conversationId: string | null, page: string, screen: { target: string; label: string }[] = []) =>
    post<FadeTurn>('/api/fade/chat', { message, conversation_id: conversationId, page, screen }),
  conversation: (id: string) => request<{ messages: FadeMessage[] }>(`/api/fade/conversations/${id}`),
}
