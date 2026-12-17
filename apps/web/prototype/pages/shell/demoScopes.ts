// The pages the old prototype shows a missing-permission notice on. The fake Twitch grants every scope but 揪團's (which
// has its own notice), because the app locks a page whose scope is missing, so the notice is drawn from this list.
import { reactive } from 'vue'

const bot = { name: '聊天機器人', scopes: ['user:write:chat'] }
export const DEMO_NEEDS: Record<string, { name: string; scopes: string[] }> = {
  '/chat-filter': { name: '聊天過濾', scopes: ['moderator:manage:chat_messages'] },
  '/commands': bot,
  '/commands-other': bot,
  '/timers': bot,
  '/greetings': bot,
  '/polls': { name: '投票與預測', scopes: ['channel:manage:polls', 'channel:manage:predictions'] },
}
/** The names granted since the app opened. */
export const granted = reactive(new Set<string>())
