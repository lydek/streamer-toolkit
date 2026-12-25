<template>
  <!-- 虛擬形象 › 跳跳: the mic avatar that swaps images for talking, idle and AFK. Drawn ahead of its backend. -->
  <FullPage :status="t('avatar.mic.summary')" overlay="mic-avatar">
    <template #actions>
      <Button ref="addButton" :label="t('avatar.addSet')" icon="pi pi-plus" @click="dialog?.open()" />
    </template>
    <!-- Prototype only: the states the real level meter will give. -->
    <div class="demo" role="radiogroup" aria-labelledby="jp-demo">
      <span id="jp-demo">{{ t('avatar.mic.demo.label') }}</span>
      <label v-for="d in DEMOS" :key="d"><input v-model="demo" type="radio" name="jp-demo" :value="d" />{{ t(`avatar.mic.demo.${d}`) }}</label>
    </div>
    <div class="mic-avatar">
      <FormPanel>
        <FormRow :label="t('avatar.mic.device')" input-id="av-mic">
          <!-- The mic is one of OBS's audio inputs; the level comes from OBS's volume meters. -->
          <Select v-model="device" input-id="av-mic" :aria-label="t('avatar.mic.device')" :options="DEVICES" :disabled="off" />
        </FormRow>
        <FormRow :label="t('avatar.mic.level')" label-id="av-level">
          <span class="level">
            <span class="meter" role="meter" :aria-label="t('avatar.mic.meter')" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="percent">
              <i :style="{ transform: `scaleX(${percent / 100})` }"></i>
              <b :style="{ left: `min(${threshold}%, calc(100% - 2px))` }" :title="t('avatar.mic.threshold')"></b>
            </span>
            <output :class="{ talking: state === 'talk' }" aria-live="off">{{ t(`avatar.mic.state.${state}`) }}</output>
          </span>
        </FormRow>
        <p v-if="off" role="status" class="banner error">
          <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
          <span>{{ t('avatar.mic.obsDown') }}</span>
          <RouterLink to="/settings/connections#obs" class="p-button p-button-sm p-button-secondary">{{ t('avatar.mic.connect') }}</RouterLink>
        </p>
        <FormRow :label="t('avatar.mic.threshold')" input-id="av-threshold">
          <span class="range">
            <input id="av-threshold" v-model.number="threshold" type="range" min="0" max="100" />
            <output for="av-threshold">{{ threshold }}%</output>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.smoothing')" input-id="av-smoothing">
          <span class="range">
            <input id="av-smoothing" v-model.number="smoothing" type="range" min="0" max="100" />
            <output for="av-smoothing">{{ smoothing }}%</output>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.afk')" input-id="av-afk">
          <span class="unit-field">
            <InputNumber v-model="afk" input-id="av-afk" :min="0" :max="60" :max-fraction-digits="0" :use-grouping="false" :allow-empty="false" />
            <span>{{ t('avatar.mic.afkUnit') }}</span>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.animation')" input-id="av-animation">
          <Select
            v-model="animation"
            input-id="av-animation"
            :aria-label="t('avatar.mic.animation')"
            :options="ANIMATIONS"
            :option-label="(a: string) => t(`avatar.mic.animations.${a}`)"
          />
        </FormRow>
      </FormPanel>
      <section class="tbl-wrap" aria-labelledby="av-sets">
        <ShownList ref="shownSets" :items="sets" head-class="tbl-top" :label="t('avatar.mic.searchSets')" :text="(s) => s.name">
        <template #head>
          <h3 id="av-sets" class="tbl-head">{{ t('avatar.sets') }}</h3>
        </template>
        <template #default="{ items }">
        <ul v-if="sets.length" class="list">
          <li v-for="s in items" :key="s.id" :class="{ on: s.id === active }">
            <b>{{ s.name }} <Tag v-if="s.id === active" :value="t('avatar.inUse')" severity="success" /></b>
            <div class="trio">
              <span v-for="slot in SLOTS" :key="slot" :style="{ background: s.img[slot] ?? s.img.idle }">{{ t(`avatar.mic.slot.${slot}`) }}</span>
            </div>
            <div class="acts">
              <Button
                v-if="s.id !== active"
                :label="t('avatar.use')"
                severity="secondary"
                size="small"
                :aria-label="t('avatar.mic.useLabel', { name: s.name })"
                @click="use(s, items.indexOf(s))"
              />
              <Button :label="t('avatar.mic.edit')" text size="small" data-edit :aria-label="t('avatar.mic.editLabel', { name: s.name })" @click="dialog?.open(s)" />
            </div>
          </li>
        </ul>
        <p v-else class="none">{{ t('avatar.mic.noSets') }}</p>
        </template>
        </ShownList>
      </section>
    </div>
    <MicSetDialog ref="dialog" @removed="focusAdd" />
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import Select from 'openvue/select'
import Tag from 'openvue/tag'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from '../../../src/admin/ShownList.vue'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { obsConnected } from '../../../src/admin/status'
import { successToast } from '../../../src/admin/toasts'
import MicSetDialog from './MicSetDialog.vue'
import { type MicSet, SLOTS, active, sets } from './sets'

const ANIMATIONS = ['bounce', 'fade', 'zoom', 'slide', 'cut']
const DEVICES = ['麥克風', '桌面音訊']
const DEMOS = ['ok', 'off', 'quiet'] as const

const { t } = useI18n()
const toast = useToast()
const shownSets = useTemplateRef<{ reveal: (match: (set: { id: number }) => boolean) => void }>('shownSets')
const dialog = ref<InstanceType<typeof MicSetDialog>>()
const addButton = ref<{ $el: HTMLElement }>()
const demo = ref<(typeof DEMOS)[number]>('ok')
const device = ref(DEVICES[0])
const threshold = ref(30)
const smoothing = ref(60)
const afk = ref(3)
const animation = ref('bounce')

const off = computed(() => demo.value === 'off')
// The demo choice follows OBS dropping or coming back, and can still be changed by hand.
watch(
  obsConnected,
  (up) => {
    if (up === false) demo.value = 'off'
    else if (up && demo.value === 'off') demo.value = 'ok'
  },
  { immediate: true },
)
// Made-up speech: a few seconds talking, a few quiet.
const level = ref(0.42)
const percent = computed(() => (off.value || demo.value === 'quiet' ? 0 : Math.round(level.value * 100)))
const state = computed(() => (percent.value > threshold.value ? 'talk' : demo.value === 'quiet' && (afk.value ?? 0) > 0 ? 'afk' : 'idle'))
const timer = window.setInterval(() => {
  level.value = (Math.floor(Date.now() / 3000) % 2 ? 0.4 : 0.08) + Math.random() * 0.12
}, 300)
onBeforeUnmount(() => window.clearInterval(timer))

// A set just added is at the end, past the rows shown.
watch(
  () => sets.length,
  (now, before) => {
    if (now === before + 1) shownSets.value?.reveal((s) => s.id === sets.at(-1)!.id)
  },
)

async function use(set: MicSet, at: number) {
  active.value = set.id
  toast.add(successToast(t('avatar.mic.used', { name: set.name })))
  await nextTick()
  document.querySelectorAll<HTMLElement>('[data-edit]')[at]?.focus()
}

async function focusAdd() {
  await nextTick()
  addButton.value?.$el.focus()
}
</script>

<style scoped>
/* Two columns only past the single-file prototype's 1100px step. */
@media (min-width: 1101px) {
  @container view (min-width: 64.0625rem) {
    .mic-avatar:not(#_) {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    }
  }
}

/* A prototype switch, not a control of the app: no touch-size radios stretching its lines. */
.demo input {
  min-height: 0;
}

.demo {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.875rem;
  max-width: 90rem;
  margin: 0 0 0.75rem;
  padding: 0.25rem 0.625rem;
  border: 1px dashed var(--p-yellow-500);
  border-radius: 6px;
  color: var(--p-yellow-500);
  font-size: 0.8125rem;
}

.demo label {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
}

.mic-avatar {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  max-width: 90rem;
}

.mic-avatar .tbl-wrap {
  margin-top: 0;
}

.level {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.level output.talking {
  color: var(--p-green-500);
}

.meter {
  position: relative;
  flex: 1;
  height: 0.75rem;
  border-radius: 999px;
  background: var(--p-surface-800);
}

.meter i {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--p-green-500);
  transform-origin: left;
  transition: transform 0.12s;
}

.meter b {
  position: absolute;
  top: -0.25rem;
  bottom: -0.25rem;
  width: 2px;
  background: var(--p-text-muted-color);
}

.range {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.range input {
  flex: 1;
  min-width: 0;
}

.list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.75rem;
  margin: 0;
  padding: 0.75rem;
  list-style: none;
}

.list > li {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  justify-content: space-between;
  padding: 0.75rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: var(--p-content-border-radius);
}

.list > li.on {
  border-color: var(--p-green-500);
}

.list > li > b {
  flex-basis: 100%;
}

.trio {
  display: grid;
  grid-template-columns: repeat(3, 3.5rem);
  gap: 0.25rem;
}

.trio span {
  display: flex;
  align-items: flex-end;
  justify-content: center;
  aspect-ratio: 1;
  border-radius: 6px;
  color: #fff;
  font-size: 0.75rem;
}

.acts {
  display: flex;
  align-items: flex-end;
  justify-content: flex-end;
  margin-inline-start: auto;
  justify-self: end;
  gap: 0.25rem;
}

.none {
  margin: 0;
  padding: 0.75rem;
  color: var(--p-text-muted-color);
}

/* As the single-file prototype, a narrow window puts each label over its field. */
@media (max-width: 900px) {
  :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }

  :deep(.form-row:not(.end) .hint) {
    grid-column: 1;
  }
}
</style>
