import { reactive, watch } from 'vue'
import { twitchOverview } from '../../../src/admin/status'

/** The scopes every sign-in asks for, as the permission lists show them. */
export const BASE_SCOPES = ['user:read:chat', 'moderator:read:followers', 'channel:read:subscriptions', 'channel:read:redemptions', 'bits:read']
// shortcut: the settings lists show these as not granted, as the single-file prototype does, while the Host's overview
// grants them so their pages open (the contract has one list of scopes). Strip this list and `isGranted` (use the overview's
// scopes) when the pages move back to the app.
export const NOT_GRANTED = reactive(['moderator:manage:chat_messages', 'user:write:chat', 'channel:manage:polls', 'channel:manage:predictions', 'channel:manage:raids', 'user:read:follows'])

/** Whether the sign-in has granted `scope`, as the settings lists show it. */
export const isGranted = (scope: string) => !!twitchOverview.value?.scopes.includes(scope) && !NOT_GRANTED.includes(scope)

const waiting = new Set<string>()
/** Called when a sign-in starts: these count as granted once it ends signed in; a sign-in that ends otherwise grants nothing. */
export const grantWhenSignedIn = (scopes: string[]) => scopes.forEach((s) => waiting.add(s))
watch(
  () => twitchOverview.value?.status.state,
  (state) => {
    if (state === 'pending' || !waiting.size) return
    if (state === 'signed_in') for (const scope of waiting) while (NOT_GRANTED.includes(scope)) NOT_GRANTED.splice(NOT_GRANTED.indexOf(scope), 1)
    waiting.clear()
  },
)
