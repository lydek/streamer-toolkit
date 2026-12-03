import { computed, shallowRef } from 'vue'
import type { Router } from 'vue-router'
import { api, client } from './api'
import { FEATURES, type Feature } from './features'
import { twitchOverview } from './status'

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
const pick = shallowRef<{ pre: string[]; done: (picked: { scopes: string[]; enable: string[] } | undefined) => void }>()
export const picking = computed(() => pick.value)
/** Closes the list (the picker calls `done` itself). */
export const clearPicking = () => {
  pick.value = undefined
}

/** Modules to turn on once the sign-in started for them grants `scopes` (Settings applies them); one declined, expired
 *  or signed out of leaves them off. `seen`: that sign-in has shown its code, so a signed-in overview from then on is
 *  its outcome, not the one from before it. */
const grant = shallowRef<{ scopes: string[]; changes: Change[]; seen: boolean }>()
export const pendingGrant = computed(() => grant.value)
export const markGrantSeen = () => {
  if (grant.value) grant.value = { ...grant.value, seen: true }
}
export const clearGrant = () => {
  grant.value = undefined
}

/** Opens the permission list with `pre` ticked; once confirmed, signs in for exactly what is ticked, and the features
 *  ticked while off (with `changes`) turn on once Twitch grants it. False: the list was cancelled. */
export async function signIn(pre: string[] = [], changes: Change[] = []): Promise<boolean> {
  const picked = await new Promise<{ scopes: string[]; enable: string[] } | undefined>((done) => (pick.value = { pre, done }))
  if (!picked) return false
  await api(client.POST('/api/admin/twitch/login', { body: { scopes: picked.scopes } }))
  // The opener's changes (a feature and what it requires) hold only while that feature stays ticked.
  const covered = (id: string) => (FEATURES.find((f) => f.module === id)?.scopes ?? []).every((s) => picked.scopes.includes(s))
  const kept = changes.every((c) => covered(c.id)) ? changes : []
  const ids = [...new Set([...kept.filter((c) => c.enabled).map((c) => c.id), ...picked.enable])]
  grant.value = ids.length ? { scopes: picked.scopes, changes: ids.map((id) => ({ id, enabled: true })), seen: false } : undefined
  return true
}

/** The permission list with `scopes` ticked, then Settings → Connections, where the sign-in code waits. */
export async function requestScopes(scopes: string[], router: Router, changes: Change[] = []) {
  if (await signIn(scopes, changes)) await router.push({ path: '/settings/connections', hash: '#twitch' })
}
