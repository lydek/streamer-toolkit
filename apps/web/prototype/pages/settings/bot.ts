// The bot account card's state, kept while the page is away, and what the rest of the app hears about it.
import { ref } from 'vue'
import { botAccount } from '../shell/botAccount'

export type BotState = 'out' | 'pending' | 'lapsed' | 'same' | 'in' | 'expired' | 'refused'

export const botState = ref<BotState>('out')
/** Signing in again after the grant lapsed: cancelling then goes back to needing a sign-in, not to signed out. */
export const relogin = ref(false)

export function setBot(next: BotState) {
  if (next === 'expired') relogin.value = true
  else if (next === 'out' || next === 'in' || next === 'refused') relogin.value = false
  botState.value = next
  const needsLogin = relogin.value && (next === 'expired' || next === 'pending' || next === 'lapsed' || next === 'same')
  botAccount.value = next === 'refused' ? 'refused' : needsLogin ? 'expired' : 'ok'
}
