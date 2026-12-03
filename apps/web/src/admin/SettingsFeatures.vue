<template>
  <section v-show="shown" aria-labelledby="features">
    <h2 id="features" tabindex="-1">{{ t('settings.features') }}</h2>
    <FeatureList
      :modules="modules"
      :busy="busy"
      :load-text="loadText"
      :with-settings="['checkin']"
      @toggle="toggleModule"
      @bulk="bulkModules"
      @service="switchService"
      @scopes="grantThenEnable"
    >
      <!-- Check-in's held redemptions belong to its switch; its rules have their own page (打卡規則). -->
      <template #settings>
        <CheckinOutbox ref="checkinOutbox" :state="checkinState" @close="(n) => disableDialog?.open(n)" @error="report" />
      </template>
    </FeatureList>
  </section>
  <CheckinDisableDialog ref="disableDialog" @choose="disableCheckin" @cancel="pendingBulk = pendingService = undefined" />
</template>

<script setup lang="ts">
import { useToast } from 'primevue/usetoast'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import CheckinDisableDialog from './CheckinDisableDialog.vue'
import CheckinOutbox from './CheckinOutbox.vue'
import FeatureList from './FeatureList.vue'
import { FEATURES, type Service, unusedBy } from './features'
import { errorToast } from './toasts'
import { twitchOverview } from './status'
import { clearGrant, markGrantSeen, pendingGrant, requestScopes } from './scopes'
import { saveServices, useServices } from './services'

// Settings › features. `run` is the page's action runner (it sets `busy`, then refreshes the Twitch overview and the
// modules and reports failures); `refresh` reads both again.
const props = defineProps<{
  shown: boolean
  modules?: Schemas['ModuleState'][]
  busy: boolean
  loadText: string
  run: (action: () => Promise<unknown>) => Promise<void>
  refresh: () => Promise<void>
}>()
const { t } = useI18n()
const toast = useToast()
const router = useRouter()
const overview = twitchOverview
const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))

const disableDialog = ref<InstanceType<typeof CheckinDisableDialog>>()
const checkinOutbox = ref<InstanceType<typeof CheckinOutbox>>()
const checkinState = computed(() => props.modules?.find((m) => m.id === 'checkin'))

const putModule = (id: string, enabled: boolean, close = false) =>
  props.run(async () => {
    await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id } }, body: { enabled, close } }))
    await checkinOutbox.value?.load()
  })
// Check-ins take redemptions through the outbox, so turning them off asks whether to keep (pause) or skip them.
const toggleModule = (m: Schemas['ModuleState']) =>
  m.id === 'checkin' && m.enabled ? disableDialog.value?.open() : putModule(m.id, !m.enabled)
const disableCheckin = (mode: 'pause' | 'close') => {
  const bulk = pendingBulk.value
  const service = pendingService.value
  pendingBulk.value = pendingService.value = undefined
  if (service) return applyService(service.service, service.off, mode === 'close')
  return bulk ? applyBulk(bulk, mode === 'close') : putModule('checkin', false, mode === 'close')
}

// 使用 Twitch／OBS (FeatureList, already confirmed). Off: the choice and what goes off are saved first, then those
// modules are turned off (check-in asks pause or close first; a cancel changes nothing). On: the modules parked for
// it are turned on again, except those still needing the other service while that is unused.
const services = useServices()
const pendingService = ref<{ service: Service; off: string[] }>()
function switchService(service: Service, use: boolean, off: string[]) {
  if (use) return restoreService(service)
  if (off.includes('checkin') && checkinState.value?.enabled) {
    pendingService.value = { service, off }
    return disableDialog.value?.open()
  }
  return applyService(service, off, false)
}
const applyService = (service: Service, off: string[], closeCheckin: boolean) =>
  props.run(async () => {
    const before = { unused: [...services.unused], parked: [...services.parked] }
    const done: string[] = []
    try {
      await saveServices({
        unused: [...services.unused.filter((s) => s !== service), service],
        parked: [...services.parked, ...off.map((id) => ({ service, id }))],
      })
      for (const id of off) {
        await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id } }, body: { enabled: false, close: id === 'checkin' && closeCheckin } }))
        done.push(id)
      }
    } catch (e) {
      // All goes back as it was (the modules already off, then the choice), so switching the service off again
      // retries.
      for (const id of done)
        await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id } }, body: { enabled: true, close: false } })).catch(() => {})
      await saveServices(before).catch(() => {})
      await props.refresh().catch(() => {})
      throw e
    } finally {
      await checkinOutbox.value?.load()
    }
  })
const restoreService = (service: Service) =>
  props.run(async () => {
    const unused = services.unused.filter((s) => s !== service)
    const stillBlocked = (id: string) => FEATURES.some((f) => f.module === id && unusedBy(f, unused).length)
    const back = services.parked.filter((p) => p.service === service && !stillBlocked(p.id))
    const before = { unused: [...services.unused], parked: [...services.parked] }
    const done: string[] = []
    try {
      // Still needing the other unused service: parked for that one now, back when it is.
      const parked = services.parked.filter((p) => !back.includes(p)).map((p) => (p.service === service ? { ...p, service: unused[0] } : p))
      await saveServices({ unused, parked })
      for (const p of back) {
        await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id: p.id } }, body: { enabled: true, close: false } }))
        done.push(p.id)
      }
    } catch (e) {
      // All goes back as it was (the choice, parked modules, and the ones already on again), so switching the
      // service on again retries.
      for (const id of done)
        await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id } }, body: { enabled: false, close: false } })).catch(() => {})
      await saveServices(before).catch(() => {})
      await props.refresh().catch(() => {})
      throw e
    } finally {
      await checkinOutbox.value?.load()
    }
  })

// A whole group at once (FeatureList, already confirmed): check-in going off asks pause or close first, and nothing
// is sent if that is cancelled. Applied one by one; a failure shows its reason and the real state is read again.
const pendingBulk = ref<{ id: string; enabled: boolean }[]>()
// A feature that needs Twitch scopes (FeatureList) opens the permission list with them ticked. Features ticked while
// off, from here or any other page's list (scopes.ts pendingGrant), turn on once a sign-in grants their scopes; a
// sign-in that is declined or never finished leaves them off.
const grantThenEnable = (scopes: string[], changes: { id: string; enabled: boolean }[]) =>
  props.run(() => requestScopes(scopes, router, changes))
// Read on each fresh overview only, never on the grant changing, so it always compares the latest read.
watch(
  overview,
  (o) => {
    const p = pendingGrant.value
    if (!p || !o) return
    // Until the new sign-in shows its code, a signed-in overview is still the one from before it.
    if (o.status.state === 'pending') {
      if (!p.seen) markGrantSeen()
      return
    }
    if (!p.seen) return
    clearGrant()
    if (o.status.state === 'signed_in' && p.scopes.every((s) => o.scopes?.includes(s))) void applyBulk(p.changes, false)
  },
  { immediate: true },
)

function bulkModules(changes: { id: string; enabled: boolean }[]) {
  const offCheckin = changes.some((c) => c.id === 'checkin' && !c.enabled) && checkinState.value?.enabled
  if (!offCheckin) return applyBulk(changes, false)
  pendingBulk.value = changes
  disableDialog.value?.open()
}
const applyBulk = (changes: { id: string; enabled: boolean }[], closeCheckin: boolean) =>
  props.run(async () => {
    try {
      for (const c of changes)
        await api(
          client.PUT('/api/admin/modules/{id}', {
            params: { path: { id: c.id } },
            body: { enabled: c.enabled, close: c.id === 'checkin' && !c.enabled && closeCheckin },
          }),
        )
    } catch (e) {
      await props.refresh().catch(() => {})
      throw e
    } finally {
      await checkinOutbox.value?.load()
    }
  })
</script>
