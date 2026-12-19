import { useToast } from 'openvue/usetoast'
import { useRouter } from 'vue-router'
import { errorMessage } from '../i18n'
import { ApiError, api, client } from './api'
import { errorToast } from './toasts'
import { twitchOverview } from './status'
import { requestScopes } from './scopes'
import { SCOPES } from './twitch'


// One at a time across the page: the bar and the list each call useChatPin.
let busy = false

/** 置頂 and 取消置頂. What is pinned arrives as `chat.pinned` (chatLog.ts), so nothing here assumes it worked. */
export function useChatPin() {
  const toast = useToast()
  const router = useRouter()
  async function change(send: () => Promise<unknown>) {
    if (busy) return
    busy = true
    try {
      const overview = twitchOverview.value
      // Signed in without the permission: ask for it and send nothing.
      if (overview?.status.state === 'signed_in' && !overview.scopes?.includes(SCOPES.chatMessages)) await requestScopes([SCOPES.chatMessages], router)
      else await send()
    } catch (e) {
      toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
    } finally {
      busy = false
    }
  }
  return {
    pin: (messageId: string) => change(() => api(client.PUT('/api/admin/chat/pin', { body: { message_id: messageId } }))),
    unpin: (messageId: string) =>
      change(() => api(client.DELETE('/api/admin/chat/pin/{message_id}', { params: { path: { message_id: messageId } } }))),
  }
}
