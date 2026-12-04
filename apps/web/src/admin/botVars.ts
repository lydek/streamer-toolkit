// The chat bot's message variables (docs/modules/chat-bot.md), by their English names, and where each applies.
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'

/** What the chat would get for a message: filled in by the Host, never sent. */
export const tryMessage = (body: Schemas['BotPreviewBody']) => api(client.POST('/api/admin/bot/preview', { body }))
export const tryError = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

/** A variable short enough to list: a very long one is cut. */
export const shortVar = (v: string) => (v.length > 16 ? `${v.slice(0, 15)}…` : v)

export type BotVar = 'user' | 'args' | 'target' | 'followage' | 'random' | 'pick' | 'count' | 'uptime' | 'amount'

/** The part after the `:` a chip inserts, for typing over. */
export const VAR_SAMPLES: Partial<Record<BotVar, string>> = { random: '1-100', pick: 'a|b', count: 'name' }

export const token = (v: BotVar) => (VAR_SAMPLES[v] ? `{${v}:${VAR_SAMPLES[v]}}` : `{${v}}`)

export const COMMAND_VARS: readonly BotVar[] = ['user', 'args', 'target', 'followage', 'random', 'pick', 'count', 'uptime']
export const TIMER_VARS: readonly BotVar[] = ['random', 'pick', 'count', 'uptime']
export const GREETING_VARS: readonly BotVar[] = ['user', 'amount']
