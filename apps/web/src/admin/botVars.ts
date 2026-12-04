// The chat bot's message variables (docs/modules/chat-bot.md), by their English names, and where each applies.

export type BotVar = 'user' | 'args' | 'target' | 'followage' | 'random' | 'pick' | 'count' | 'uptime' | 'amount'

/** The part after the `:` a chip inserts, for typing over. */
export const VAR_SAMPLES: Partial<Record<BotVar, string>> = { random: '1-100', pick: 'a|b', count: 'name' }

export const token = (v: BotVar) => (VAR_SAMPLES[v] ? `{${v}:${VAR_SAMPLES[v]}}` : `{${v}}`)

export const COMMAND_VARS: readonly BotVar[] = ['user', 'args', 'target', 'followage', 'random', 'pick', 'count', 'uptime']
export const TIMER_VARS: readonly BotVar[] = ['random', 'pick', 'count', 'uptime']
export const GREETING_VARS: readonly BotVar[] = ['user', 'amount']
