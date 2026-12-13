import { useToast } from 'openvue/usetoast'
import { computed, shallowRef, watch } from 'vue'
import type { Router } from 'vue-router'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { FEATURES, type Feature, reloadModules } from './features'
import { profileWrite } from './profiles'
import { twitchOverview } from './status'
import { errorToast } from './toasts'

/**
 * Twitch scopes per feature (docs/decisions.md Twitch scope): picked in one list before a sign-in (ScopePicker.vue),
 * which then grants exactly what is ticked. The Host keeps them and refuses any that are not a feature's.
 */

type Change = { id: string; enabled: boolean }

/** The scopes of `f` the current sign-in has not granted. */
export const missingScopes = (f: Feature) => {
  const granted = new Set(twitchOverview.value?.scopes ?? [])
  return (f.scopes ?? []).filter((s) => !granted.has(s))
}

/** The permission list while it is open: the scopes to tick on top of the usual, and how it ends (undefined:
 *  cancelled; otherwise the ticked scopes and the modules of features ticked while off). */
const pick = shallowRef<{ pre: string[]; changes: Change[]; done: (picked: { scopes: string[]; enable: string[] } | undefined) => void }>()
export const picking = computed(() => pick.value)
/** Closes the list (the picker calls `done` itself). */
export const clearPicking = () => {
  pick.value = undefined
}

/** Modules to turn on once the sign-in started for them grants `scopes` (`useGrant` applies them); one declined, expired
 *  or signed out of leaves them off. `seen`: that sign-in has shown its code (`code`), so a signed-in overview from then
 *  on is its outcome, not the one from before it, nor that of an earlier sign-in still waiting. */
const grant = shallowRef<{ scopes: string[]; changes: Change[]; code?: string; seen: boolean }>()
export const pendingGrant = computed(() => grant.value)
export const clearGrant = () => {
  grant.value = undefined
}

/** Whether `status` is the sign-in that showed `code` (any code shown, when the login gave none). */
const showsCode = (status: Schemas['Overview']['status'] | undefined, code: string | undefined) =>
  status?.state === 'pending' && (!code || status.user_code === code)

/** Opens the permission list with `pre` ticked; once confirmed, signs in for exactly what is ticked, and the features
 *  ticked while off (with `changes`) turn on once Twitch grants it. False: the list was cancelled. */
export async function signIn(pre: string[] = [], changes: Change[] = []): Promise<boolean> {
  const picked = await new Promise<{ scopes: string[]; enable: string[] } | undefined>((done) => (pick.value = { pre, changes, done }))
  if (!picked) return false
  const { user_code: code } = await api(client.POST('/api/admin/twitch/login', { body: { scopes: picked.scopes } }))
  // The opener's changes (a feature and what it requires) hold only while that feature stays ticked.
  const covered = (id: string) => (FEATURES.find((f) => f.module === id)?.scopes ?? []).every((s) => picked.scopes.includes(s))
  const kept = changes.every((c) => covered(c.id)) ? changes : []
  const ids = [...new Set([...kept.filter((c) => c.enabled).map((c) => c.id), ...picked.enable])]
  // The code (`pending`) can arrive before the login request answers.
  const seen = showsCode(twitchOverview.value?.status, code)
  grant.value = ids.length ? { scopes: picked.scopes, changes: ids.map((id) => ({ id, enabled: true })), code, seen } : undefined
  return true
}

/** Applies the pending grant. Call once, from the root component: the user may leave the page or close the drawer that
 *  started the sign-in while authorizing in the browser. */
export function useGrant() {
  const toast = useToast()
  async function turnOn(changes: Change[]) {
    try {
      await profileWrite(async () => {
        for (const c of changes)
          await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id: c.id } }, body: { enabled: c.enabled, close: false } }))
      })
    } catch (e) {
      toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
    }
    await reloadModules().catch(() => {})
  }
  // Read on each fresh overview only, never on the grant changing, so it always compares the latest read.
  watch(
    twitchOverview,
    (o) => {
      const p = grant.value
      if (!p || !o) return
      // Until the new sign-in shows its code, a signed-in overview is still the one from before it.
      if (o.status.state === 'pending') {
        if (!p.seen && showsCode(o.status, p.code)) grant.value = { ...p, seen: true }
        return
      }
      if (!p.seen) return
      clearGrant()
      if (o.status.state === 'signed_in' && p.scopes.every((s) => o.scopes?.includes(s))) void turnOn(p.changes)
    },
    { immediate: true },
  )
}

/** The permission list with `scopes` ticked, then Settings → Connections, where the sign-in code waits. */
export async function requestScopes(scopes: string[], router: Router, changes: Change[] = []) {
  if (await signIn(scopes, changes)) await router.push({ path: '/settings/connections', hash: '#twitch' })
}
