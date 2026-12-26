<template>
  <!-- 虛擬形象 › 跳跳: the mic avatar that swaps images for talking, idle and AFK. -->
  <FullPage :status="t('avatar.mic.summary')" overlay="mic-avatar">
    <template #actions>
      <Button ref="addButton" :label="t('avatar.addSet')" icon="pi pi-plus" @click="dialog?.open()" />
    </template>
    <div class="mic-avatar">
      <FormPanel>
        <LoadFailed v-if="formFailed || animationFailed" :message="formFailed || animationFailed" @retry="retryForm" />
        <template v-if="form">
          <FormRow :label="t('avatar.mic.device')" input-id="av-mic">
            <!-- The mic is one of OBS's audio inputs; the level comes from OBS's volume meters. -->
            <Select
              :model-value="form.input"
              input-id="av-mic" :aria-label="t('avatar.mic.device')"
              :options="micOptions"
              :placeholder="t('avatar.mic.noDevice')"
              show-clear
              :disabled="obsDown"
              @update:model-value="(v: string | null) => save({ input: v ?? null })"
            />
            <template v-if="form.input && up && !names.includes(form.input)" #hint><span role="status">{{ t('mixer.micMissing', { input: form.input }) }}</span></template>
          </FormRow>
          <FormRow :label="t('avatar.mic.level')" label-id="av-level">
            <span class="level">
              <span class="meter" role="meter" :aria-label="t('avatar.mic.meter')" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="percent">
                <i :style="{ transform: `scaleX(${percent / 100})` }"></i>
                <b :style="{ left: `min(${form.threshold}%, calc(100% - 2px))` }" :title="t('avatar.mic.threshold')"></b>
              </span>
              <output :class="{ talking: mood === 'talking' }" aria-live="off">{{ mood ? t(`avatar.mic.state.${LOOKS[mood]}`) : '' }}</output>
            </span>
          </FormRow>
          <p v-if="obsDown" role="status" class="banner error">
            <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
            <span>{{ t('avatar.mic.obsDown') }}</span>
            <RouterLink to="/settings/connections#obs" class="p-button p-button-sm p-button-secondary">{{ t('avatar.mic.connect') }}</RouterLink>
          </p>
          <FormRow :label="t('avatar.mic.threshold')" input-id="av-threshold">
            <span class="range">
              <input id="av-threshold" v-model.number="form.threshold" type="range" min="0" max="100" @change="save({})" />
              <output for="av-threshold">{{ form.threshold }}%</output>
            </span>
          </FormRow>
          <FormRow :label="t('avatar.mic.smoothing')" input-id="av-smoothing">
            <span class="range">
              <input id="av-smoothing" v-model.number="form.smoothing" type="range" min="0" max="100" @change="save({})" />
              <output for="av-smoothing">{{ form.smoothing }}%</output>
            </span>
          </FormRow>
          <FormRow :label="t('avatar.mic.afk')" input-id="av-afk">
            <span class="unit-field">
              <InputNumber :model-value="form.afkMinutes" input-id="av-afk" :min="0" :max="limits.micAvatar.afkMinutesMax" :max-fraction-digits="0" :use-grouping="false" :allow-empty="false" @update:model-value="(v: number | null) => (v ?? 0) !== form?.afkMinutes && save({ afkMinutes: v ?? 0 })" />
              <span>{{ t('avatar.mic.afkUnit') }}</span>
            </span>
          </FormRow>
        </template>
        <FormRow v-if="animation" :label="t('avatar.mic.animation')" input-id="av-animation">
          <Select
            :model-value="animation"
            input-id="av-animation" :aria-label="t('avatar.mic.animation')"
            :options="ANIMATIONS"
            :option-label="(a: string) => t(`avatar.mic.animations.${a}`)"
            @update:model-value="saveAnimation"
          />
        </FormRow>
      </FormPanel>
      <section class="tbl-wrap" aria-labelledby="av-sets">
        <ShownList ref="shownSets" :items="list?.sets ?? []" head-class="tbl-top" :label="t('avatar.mic.searchSets')" :text="(s) => s.name">
        <template #head>
          <h3 id="av-sets" class="tbl-head">{{ t('avatar.sets') }}</h3>
        </template>
        <template #default="{ items }">
        <LoadFailed v-if="setsFailed" :message="setsFailed" @retry="load" />
        <ul v-if="list?.sets.length" class="list">
          <li v-for="s in items" :key="s.id" :class="{ on: s.id === list.active }">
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
                @click="use(s, items.indexOf(s))"
              />
              <Button :label="t('avatar.mic.edit')" text size="small" data-edit :aria-label="t('avatar.mic.editLabel', { name: s.name })" @click="dialog?.open(s)" />
            </div>
          </li>
        </ul>
        <p v-else-if="list" class="none">{{ t('avatar.mic.noSets') }}</p>
        </template>
        </ShownList>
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
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from './ShownList.vue'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'
import { latestOnly } from './latest'
import { useLiveEvents } from './liveState'
import LoadFailed from './LoadFailed.vue'
import { meterFill, useMeters } from './mixer'
import MicSetDialog from './MicSetDialog.vue'
import { obsReady } from './scenes'
import { errorToast, successToast } from './toasts'
import { WS_RETRY_MS } from '../overlay/socket'
import limits from '../api/limits.json'

const ANIMATIONS: Schemas['MicAnimation'][] = ['bounce', 'fade', 'zoom', 'slide', 'cut']
const SLOTS = ['idle', 'talk', 'afk'] as const

const { t } = useI18n()
const toast = useToast()
const reason = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
const shownSets = useTemplateRef<{ reveal: (match: (set: { id: string }) => boolean) => void }>('shownSets')

/** Which picture each state shows, by the locale's state names. */
const LOOKS = { idle: 'idle', talking: 'talk', afk: 'afk' } as const

// The Host reads the mic only while this page (or the overlay) shows, which this socket says on every reconnect; the
// state it sends is what the page shows, never worked out here.
const live = useLiveEvents(WS_RETRY_MS, undefined, (send) => send(JSON.stringify({ action: 'subscribe', topic: 'mic-avatar' })))
const obs = computed(() => live.value.obsState)
const up = computed(() => obsReady(obs.value))
const obsDown = computed(() => live.value.status === 'open' && !up.value)
const mood = computed(() => live.value.micAvatar?.state)
const meters = useMeters(up)
const names = computed(() => obs.value?.inputs.map((i) => i.name) ?? [])
const micOptions = computed(() => (form.value?.input && !names.value.includes(form.value.input) ? [form.value.input, ...names.value] : names.value))
// The meter reads the same scale as the mixer's, so the threshold line sits where the bar reaches it.
const percent = computed(() => {
  const input = obs.value?.inputs.find((i) => i.name === form.value?.input)
  return up.value && input ? meterFill(meters.value.get(input.name), input.muted) : 0
})

/** The mic and tuning; undefined until loaded. Not the mixer's mic. */
const form = ref<Schemas['MicDetect']>()
// Each read has its own error, so one that works never clears another's.
const formFailed = ref('')
async function loadForm() {
  try {
    form.value = await api(client.GET('/api/admin/mic-avatar/detect'))
    formFailed.value = ''
  } catch (e) {
    formFailed.value = reason(e)
  }
}

// Saves go one at a time in the order they were made (as afterNumbers.ts does), so an older one never lands last.
let queue: Promise<unknown> = Promise.resolve()
let latest = 0
/** Sends `put` after the saves before it; a refused one shows why and, if no newer save follows, reloads. */
async function inOrder(put: () => Promise<unknown>, reload: () => Promise<void>) {
  const mine = ++latest
  const run = queue.then(put)
  queue = run.catch(() => undefined)
  try {
    await run
  } catch (e) {
    toast.add(errorToast(reason(e)))
    if (mine === latest) await reload()
  }
}

/** Saves the form with `change` applied; it takes effect at once. A refused save puts the saved values back. */
async function save(change: Partial<Schemas['MicDetect']>) {
  if (!form.value) return
  const next = { ...form.value, ...change }
  form.value = next
  await inOrder(() => api(client.PUT('/api/admin/mic-avatar/detect', { body: next })), loadForm)
}

/** How the overlay switches pictures; undefined until loaded. */
const animation = ref<Schemas['MicAnimation']>()
const animationFailed = ref('')
async function loadAnimation() {
  try {
    animation.value = (await api(client.GET('/api/admin/mic-avatar/animation'))).animation
    animationFailed.value = ''
  } catch (e) {
    animationFailed.value = reason(e)
  }
}
function retryForm() {
  if (formFailed.value) void loadForm()
  if (animationFailed.value) void loadAnimation()
}

/** Saves the animation; the overlay applies it at once. A refused save puts the saved one back. */
async function saveAnimation(next: Schemas['MicAnimation']) {
  animation.value = next
  await inOrder(() => api(client.PUT('/api/admin/mic-avatar/animation', { body: { animation: next } })), loadAnimation)
}

/** The image sets; undefined until loaded. */
const list = shallowRef<Schemas['MicSets']>()
const setsFailed = ref('')
const dialog = ref<InstanceType<typeof MicSetDialog>>()
const addButton = ref<{ $el: HTMLElement }>()

const load = latestOnly(
  () => api(client.GET('/api/admin/mic-avatar/sets')),
  (sets) => {
    list.value = sets
    setsFailed.value = ''
  },
  (e) => (setsFailed.value = reason(e)),
)
void load()
void loadForm()
void loadAnimation()

// A set just added is at the end, past the rows shown.
watch(
  () => list.value?.sets,
  (now, before) => {
    const added = before && now?.length === before.length + 1 ? now.find((s) => !before.some((b) => b.id === s.id)) : undefined
    if (added) shownSets.value?.reveal((s) => s.id === added.id)
  },
)

async function use(set: Schemas['MicSet'], at: number) {
  try {
    await api(client.POST('/api/admin/mic-avatar/sets/{id}/use', { params: { path: { id: set.id } } }))
    toast.add(successToast(t('avatar.mic.used', { name: set.name })))
  } catch (e) {
    // A toast, since the reload below clears `setsFailed`.
    toast.add(errorToast(reason(e)))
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
</style>
