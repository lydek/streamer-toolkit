<template>
  <!-- 虛擬形象 › 跳跳: the mic avatar that swaps images for talking, idle and AFK. Drawn ahead of its backend (dev mode only). -->
  <FullPage :status="t('avatar.mic.summary')">
    <div class="mic-avatar">
      <FormPanel>
        <FormRow :label="t('avatar.mic.device')" input-id="av-mic">
          <Select
            input-id="av-mic" :aria-label="t('avatar.mic.device')"
            :model-value="preview?.mic"
            :options="preview ? [preview.mic] : []"
            :placeholder="t('avatar.mic.noDevice')"
            disabled
          />
        </FormRow>
        <FormRow :label="t('avatar.mic.level')" label-id="av-level">
          <!-- No mic yet: the bar stays empty; the line marks the speaking threshold. -->
          <span class="meter" role="img" :aria-label="t('avatar.mic.levelNone')">
            <b :style="{ left: `${threshold}%` }"></b>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.threshold')" input-id="av-threshold">
          <span class="range">
            <input id="av-threshold" v-model.number="threshold" type="range" min="0" max="100" />
            <output for="av-threshold">{{ threshold }}%</output>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.highPass')" label-id="av-high-pass" end>
          <ToggleSwitch disabled aria-labelledby="av-high-pass" />
        </FormRow>
        <FormRow :label="t('avatar.mic.smoothing')" input-id="av-smoothing">
          <span class="range">
            <input id="av-smoothing" v-model.number="smoothing" type="range" min="0" max="100" />
            <output for="av-smoothing">{{ smoothing }}%</output>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.afk')" input-id="av-afk">
          <span class="unit-field">
            <InputNumber v-model="afk" input-id="av-afk" :min="0" :max="60" :max-fraction-digits="0" :use-grouping="false" />
            <span>{{ t('avatar.mic.afkUnit') }}</span>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.animation')" input-id="av-animation">
          <Select
            v-model="animation"
            input-id="av-animation" :aria-label="t('avatar.mic.animation')"
            :options="ANIMATIONS"
            :option-label="(a: string) => t(`avatar.mic.animations.${a}`)"
          />
        </FormRow>
      </FormPanel>
      <section class="tbl-wrap" aria-labelledby="av-sets">
        <div class="tbl-top">
          <h3 id="av-sets" class="tbl-head">{{ t('avatar.sets') }}</h3>
          <Button ref="addButton" :label="t('avatar.addSet')" icon="pi pi-plus" text size="small" @click="dialog?.open()" />
        </div>
        <p v-if="loadFailed" role="alert" class="none">{{ loadFailed }}</p>
        <ul v-if="list?.sets.length" class="list">
          <li v-for="(s, i) in list.sets" :key="s.id" :class="{ on: s.id === list.active }">
            <b>{{ s.name }} <Tag v-if="s.id === list.active" :value="t('avatar.inUse')" severity="success" /></b>
            <div class="trio">
              <span v-for="slot in SLOTS" :key="slot" :style="{ background: `url(&quot;${(s[slot] ?? s.idle).url}&quot;) center / contain no-repeat` }">{{ t(`avatar.mic.slot.${slot}`) }}</span>
            </div>
            <div class="acts">
              <Button
                v-if="s.id !== list.active"
                :label="t('avatar.use')"
                severity="secondary"
                size="small"
                :aria-label="t('avatar.mic.useLabel', { name: s.name })"
                @click="use(s, i)"
              />
              <Button :label="t('avatar.mic.edit')" text size="small" data-edit :aria-label="t('avatar.mic.editLabel', { name: s.name })" @click="dialog?.open(s)" />
            </div>
          </li>
        </ul>
        <p v-else-if="list" class="none">{{ t('avatar.mic.noSets') }}</p>
      </section>
    </div>
    <MicSetDialog ref="dialog" :active="list?.active" :total="list?.sets.length ?? 0" @changed="load" @removed="focusAdd" />
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import Select from 'openvue/select'
import Tag from 'openvue/tag'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { nextTick, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'
import MicSetDialog from './MicSetDialog.vue'
import { successToast } from './toasts'

const ANIMATIONS = ['bounce', 'fade', 'zoom', 'slide', 'cut']
const SLOTS = ['idle', 'talk', 'afk'] as const

const { t } = useI18n()
const toast = useToast()
const threshold = ref(30)
const smoothing = ref(60)
const afk = ref(3)
const animation = ref('bounce')
const preview = shallowRef<typeof import('./preview/scene')>()
// The microphone, as the prototype shows it, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/scene').then((m) => (preview.value = m))

/** The image sets; undefined until loaded. */
const list = shallowRef<Schemas['MicSets']>()
const loadFailed = ref('')
const dialog = ref<InstanceType<typeof MicSetDialog>>()
const addButton = ref<{ $el: HTMLElement }>()

async function load() {
  try {
    list.value = await api(client.GET('/api/admin/mic-avatar/sets'))
    loadFailed.value = ''
  } catch (e) {
    loadFailed.value = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
  }
}
void load()

async function use(set: Schemas['MicSet'], at: number) {
  try {
    await api(client.POST('/api/admin/mic-avatar/sets/{id}/use', { params: { path: { id: set.id } } }))
    toast.add(successToast(t('avatar.mic.used', { name: set.name })))
  } catch (e) {
    // A toast, since the reload below clears `loadFailed`.
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
  }
  await load()
  await nextTick()
  document.querySelectorAll<HTMLElement>('[data-edit]')[at]?.focus()
}

async function focusAdd() {
  await nextTick()
  addButton.value?.$el.focus()
}
</script>

<style scoped>
/* More sets than fit scroll inside the card. */
.list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.75rem;
  max-height: 26rem;
  margin: 0;
  padding: 0.75rem;
  overflow-y: auto;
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
  background-color: var(--p-surface-800);
  color: #fff;
  font-size: 0.75rem;
  text-shadow: 0 0 3px #000;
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

.mic-avatar {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(22rem, 100%), 1fr));
  gap: 1rem;
  align-items: start;
  max-width: 90rem;
}

.mic-avatar .tbl-wrap {
  margin-top: 0;
}

.meter {
  position: relative;
  display: block;
  width: min(14rem, 100%);
  height: 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
}

.meter b {
  position: absolute;
  top: -0.25rem;
  bottom: -0.25rem;
  width: 2px;
  background: var(--p-text-muted-color);
}

.range {
  display: inline-flex;
  align-items: center;
  gap: 0.75rem;
}

.range input {
  width: min(14rem, 100%);
}
</style>
