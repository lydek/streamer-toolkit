<template>
  <!-- A turned-off feature's page (address, back button, bookmark): it keeps its address and says so, in place of the
       page, which neither loads nor calls anything. 開啟 turns it on as its switch in settings does; a feature locked
       by an unused service, or not built, only leads to settings, which says why. -->
  <main class="feature-off">
    <div class="off-card">
      <i class="pi pi-power-off" aria-hidden="true"></i>
      <h1 ref="titleEl" tabindex="-1">{{ t('features.offPage', { name }) }}</h1>
      <Button v-if="canTurnOn" :label="t('features.turnOn')" @click="turnOn" />
      <Button
        :label="t('features.toSettings')"
        :text="canTurnOn"
        :severity="canTurnOn ? undefined : 'secondary'"
        @click="toSettings"
      />
    </div>
    <FeatureConfirm ref="confirmEl" />
  </main>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { errorMessage } from '../i18n'
import { ApiError, api, client } from './api'
import FeatureConfirm from './FeatureConfirm.vue'
import { FEATURES, type Feature, isOn, reloadModules, unusedBy, useModules } from './features'
import { turnedOn } from './page'
import { profileWrite } from './profiles'
import { requestScopes } from './scopes'
import { useServices } from './services'
import { tabPage } from './tabs'
import { errorToast } from './toasts'
import { turnOnSteps } from './turnOn'

const props = defineProps<{ feature: Feature }>()
const { t } = useI18n()
const router = useRouter()
const route = useRoute()
const toast = useToast()
const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
const titleEl = ref<HTMLElement>()
// A page opened by other features' modules has no feature name of its own: it goes by its tab's.
const name = computed(() => {
  const page = props.feature.openWith && tabPage(props.feature.pages[0])
  return page ? t(page.label) : t(`features.${props.feature.id}.name`)
})

// The feature list lands on the feature's row (FeatureList.vue); a page opened by other features' modules (兌換播放:
// sound or media) has no row of its own, so it lands on the first of those.
const row = () => (props.feature.openWith && FEATURES.find((f) => f.module && props.feature.openWith!.includes(f.module))) || props.feature
const toSettings = () => router.push({ path: '/settings/features', hash: `#feat-${row().id}` })

const { modules } = useModules()
const services = useServices()
const on = (f: Feature) => isOn(f, modules.value ?? [])
// A page set opened by other features' modules has no switch of its own, like a feature not built yet.
const canTurnOn = computed(() => !!props.feature.module && !unusedBy(props.feature, services.unused).length)
const confirmEl = ref<InstanceType<typeof FeatureConfirm>>()

/** What it requires is confirmed first. With Twitch scopes missing, the permission list opens with them ticked, then
 *  設定 › 連線 for the sign-in, where the feature turns on once they are granted (scopes.ts useGrant). */
function turnOn() {
  const { features, scopes, confirm } = turnOnSteps(props.feature, on, t)
  const changes = features.map((f) => ({ id: f.module!, enabled: true }))
  const go = scopes.length ? () => void requestScopes(scopes, router, changes).catch(report) : () => void enable(changes)
  if (confirm) confirmEl.value?.ask({ ...confirm, then: go })
  else go()
}

// Not disabled while it saves, so the focus stays on 開啟 if it fails; a second press meanwhile does nothing.
let saving = false
async function enable(changes: { id: string; enabled: boolean }[]) {
  if (saving) return
  saving = true
  // The page shows in place of this notice once the switches are read again, and focuses its title (FullPage.vue).
  turnedOn.path = route.path
  try {
    await profileWrite(async () => {
      for (const c of changes)
        await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id: c.id } }, body: { enabled: true, close: false } }))
    })
    await reloadModules()
  } catch (e) {
    turnedOn.path = ''
    report(e)
    // What did turn on (something it requires) shows in the tabs and settings.
    await reloadModules().catch(() => {})
  } finally {
    saving = false
  }
}

onMounted(() => titleEl.value?.focus())
</script>

<style scoped>
.off-card {
  max-width: 40rem;
  margin: 1rem auto 0;
  display: grid;
  justify-items: center;
  gap: 0.75rem;
  padding: 2.5rem 1.5rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
  background: var(--p-surface-900);
  text-align: center;
}

.off-card i {
  font-size: 1.75rem;
  color: var(--p-text-muted-color);
}

.off-card h1 {
  margin: 0;
  font-size: 1.125rem;
}

.off-card h1:focus {
  outline: none;
}
</style>
