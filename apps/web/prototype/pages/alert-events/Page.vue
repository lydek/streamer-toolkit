<template>
  <!-- 每種事件: each alert kind's sound, template and time on screen, with a test that plays the kind with them.
       The preview above shows the row in use, with the template OBS uses for it. -->
  <FullPage tile="alerts" overlay="alerts">
    <LoadFailed v-if="secondsFailed" :message="secondsFailed" @retry="loadSeconds" />
    <div class="preview">
      <div class="stage">
        <TemplateCanvas :state="look" :title="t('alerts.template.preview', { kind: t(`alerts.kinds.${kind}`) })" :replay="play" />
        <PreviewReplay @click="replay(kind)" />
      </div>
    </div>
    <SoundSlots
      ref="rows"
      built-in
      volumes
      layout="table"
      :extra-labels="[t('alerts.template.title'), t('alerts.seconds.title')]"
      :current="`alert.${kind}`"
      :slots="KINDS.map((k) => ({ slot: `alert.${k}`, label: t(`alerts.kinds.${k}`), unbuilt: isUnbuiltKind(k) }))"
      @row="(slot) => (kind = kindOf(slot))"
      @previewed="(slot) => animate(kindOf(slot))"
    >
      <template #extra="{ slotId, label, value }">
        <Select
          :model-value="library.alertKinds[kindOf(slotId)] ?? SAME"
          :options="templates"
          :filter="templates.length > 15"
          reset-filter-on-hide
          option-label="label"
          option-value="value"
          :aria-label="t('alerts.template.of', { kind: label })"
          @update:model-value="(key: string) => pickTemplate(kindOf(slotId), key)"
        />
        <AlertSeconds
          v-if="seconds?.[kindOf(slotId)]"
          :kind="kindOf(slotId)"
          :label="label"
          :saved="seconds[kindOf(slotId)]"
          :silent="value === 'silent'"
        />
        <span v-else />
      </template>
      <template #actions="{ slotId, label }">
        <Button
          :label="t('alerts.test')"
          icon="pi pi-play"
          text
          :aria-label="t('alerts.testKind', { kind: label })"
          :disabled="testing"
          @click="test(kindOf(slotId))"
        />
      </template>
    </SoundSlots>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, ref, shallowRef, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ALERT_KINDS, type AlertKind } from '../../../src/overlay/alerts/alerts'
import AlertSeconds from '../../../src/admin/AlertSeconds.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import FullPage from '../../../src/admin/FullPage.vue'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import PreviewReplay from '../../../src/admin/PreviewReplay.vue'
import { errorToast, infoToast, successToast } from '../../../src/admin/toasts'
import { ALERT_AMOUNTS, isUnbuiltKind, simulateAlert, unbuiltKinds } from '../../../src/admin/simulate'
import SoundSlots from './SoundSlots.vue'
import { keysOf, library, lookOf, nameOfTemplate, setAlertTemplate, shownOf } from '../template-editor/store'
import TemplateCanvas from '../template-editor/TemplateCanvas.vue'

const { t } = useI18n()
const toast = useToast()
const KINDS = [...ALERT_KINDS, ...unbuiltKinds()]
const testing = ref(false)
// Select shows '' as nothing chosen.
const SAME = 'same'
// One with nothing for OBS to show yet (it could not be applied yet) cannot be picked, as for the default.
const templates = computed(() => [
  { value: SAME, label: t('alerts.template.same') },
  ...keysOf('alerts').filter(shownOf).map((key) => ({ value: key, label: nameOfTemplate(key) })),
])
// The preview: the kind of the row in use, as OBS shows it.
const kind = ref<AlertKind>(KINDS[0]!)
const look = computed(() => {
  const key = library.alertKinds[kind.value] ?? library.defaults.alerts
  return { ...(shownOf(key) ?? lookOf(key)), sample: kind.value }
})
const play = shallowRef<{ all: true }>()
const rows = useTemplateRef('rows')
function animate(of: AlertKind) {
  kind.value = of
  play.value = { all: true }
}
/** The kind's picture and sound together; the rows answer with `previewed`, which plays the picture. */
const replay = (of: AlertKind) => rows.value?.preview(`alert.${of}`)
function pickTemplate(of: AlertKind, key: string) {
  setAlertTemplate(of, key === SAME ? undefined : key)
  replay(of)
}
const seconds = shallowRef<Record<string, Schemas['AlertSeconds']>>()
const secondsFailed = ref('')
const kindOf = (slot: string) => slot.slice('alert.'.length) as AlertKind
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code) : String(e))

async function loadSeconds() {
  try {
    seconds.value = await api(client.GET('/api/admin/alerts/seconds'))
    secondsFailed.value = ''
  } catch (e) {
    secondsFailed.value = message(e)
  }
}
void loadSeconds()

/** A simulated alert of `kind`: it goes through the presentation queue and is never recorded. Its sound plays in OBS, so here only the picture does. */
async function test(kind: AlertKind) {
  animate(kind)
  if (isUnbuiltKind(kind)) return toast.add(infoToast(t('home.unbuilt')))
  testing.value = true
  try {
    await simulateAlert({ kind, amount: ALERT_AMOUNTS[kind] ?? null })
    toast.add(successToast(t('alerts.tested')))
  } catch (e) {
    toast.add(errorToast(message(e)))
  } finally {
    testing.value = false
  }
}
</script>

<style scoped>
.preview {
  z-index: 2;
  max-width: 76rem;
  margin-top: 0.75rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

/* OBS browser sources are transparent: a dark checkerboard stands in for the scene. */
.stage {
  position: relative;
  width: min(100%, 26rem, 53svh);
  margin-inline: auto;
  aspect-ratio: 16 / 9;
  background: repeating-conic-gradient(#1b1d2a 0 25%, #222433 0 50%) 0 0 / 1rem 1rem;
}

/* In view while the rows scroll under it, where that leaves room for them. */
@media (min-height: 34rem) {
  .preview {
    position: sticky;
    top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px));
  }

  /* What gets the focus stops below the preview, never under it. */
  .preview + :deep(.slot-list) :is(button, input, [role='combobox']) {
    scroll-margin-top: 15.5rem;
  }
}
</style>
