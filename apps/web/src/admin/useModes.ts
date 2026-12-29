// The saved modes and applying one, shared by the modes page and the top bar.
import { useToast } from 'openvue/usetoast'
import { readonly, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { api, ApiError, client } from './api'
import { useLiveEvents } from './liveState'
import type { Mode } from './modes'
import { successToast, warnToast, errorToast } from './toasts'
import { WS_RETRY_MS } from '../overlay/socket'
import { formatList } from '../format'

const reason = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

/** Read again whenever the Host says the modes or the one in use changed, and after a reconnect. */
export function useModes() {
  const modes = shallowRef<Mode[]>([])
  const active = ref<string | null>(null)
  const loaded = ref(false)
  const failed = ref('')
  // Only the latest read lands, so a slow old one never overwrites it.
  let reads = 0
  async function load() {
    const read = ++reads
    try {
      const got = await api(client.GET('/api/admin/modes'))
      if (read !== reads) return
      modes.value = got.modes
      active.value = got.active
      loaded.value = true
      failed.value = ''
    } catch (e) {
      if (read === reads) failed.value = reason(e)
    }
  }
  const live = useLiveEvents(WS_RETRY_MS, (msg) => {
    if (msg.type === 'modes.changed' || msg.type === 'snapshot') void load()
  })
  void load()
  return { modes, active, loaded, failed, live, load }
}

/** The mode being applied: one at a time, across the top bar and the modes page. */
const applying = ref<string>()

export function useApplyMode() {
  const { t } = useI18n()
  const toast = useToast()
  async function apply(mode: Mode) {
    // The buttons stay enabled (disabling one drops keyboard focus), so a second press is ignored here.
    if (applying.value) return
    applying.value = mode.id
    try {
      const { failed } = await api(client.POST('/api/admin/modes/{id}/apply', { params: { path: { id: mode.id } } }))
      if (!failed.length) return toast.add(successToast(t('modes.applied', { name: mode.name })))
      const list = failed.map((f) => t('app.parenthesized', { name: t(`modes.failed.${f.step}`, { name: f.name }), note: errorMessage(f.code) }))
      toast.add(warnToast(t('modes.appliedPartly', { name: mode.name, list: formatList(list) })))
    } catch (e) {
      toast.add(errorToast(reason(e)))
    } finally {
      applying.value = undefined
    }
  }
  return { applying: readonly(applying), apply }
}
