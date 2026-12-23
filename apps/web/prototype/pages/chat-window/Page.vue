<template>
  <!-- 桌面置頂聊天室: the chat in its own always-on-top window (the desktop app opens it). -->
  <FullPage>
    <div class="split">
      <FormPanel aria-labelledby="cw-title">
        <template #head>
          <div class="card-title">
            <h2 id="cw-title">{{ t('chatWindow.title') }}</h2>
            <Button :label="t('chatWindow.open')" icon="pi pi-external-link" @click="openWindow" />
          </div>
        </template>
        <FormRow :label="t('chatWindow.style')" input-id="cw-style">
          <Select v-model="look.style" input-id="cw-style" :aria-label="t('chatWindow.style')" :options="styles" option-label="label" option-value="value" :disabled="!loaded" append-to="self" @update:model-value="save" />
        </FormRow>
        <FormRow :label="t('chatWindow.opacity')" input-id="cw-opacity">
          <span class="range">
            <input id="cw-opacity" v-model.number="look.opacity" type="range" :min="limits.chatWindow.opacityMin" :max="limits.chatWindow.opacityMax" :disabled="!loaded" @change="save" />
            <output for="cw-opacity">{{ look.opacity }}%</output>
          </span>
        </FormRow>
        <FormRow :label="t('chatWindow.zoom')" input-id="cw-zoom">
          <span class="range">
            <input id="cw-zoom" v-model.number="look.zoom" type="range" :min="limits.chatWindow.zoomMin" :max="limits.chatWindow.zoomMax" :step="limits.chatWindow.zoomStep" :disabled="!loaded" @change="save" />
            <output for="cw-zoom">{{ look.zoom }}%</output>
          </span>
        </FormRow>
        <FormRow :label="t('chatWindow.clickThrough')" label-id="cw-through" end>
          <ToggleSwitch v-model="look.clickThrough" :disabled="!loaded" aria-labelledby="cw-through" :pt="{ input: { 'aria-describedby': 'cw-through-hint' } }" @update:model-value="save" />
          <template #hint><span id="cw-through-hint">{{ t('chatWindow.clickThroughHint') }}</span></template>
        </FormRow>
        <FormRow :label="t('chatWindow.unlock')" label-id="cw-unlock">
          <span class="keys">
            <KeyCombo :combo="unlock.combo" />
            <Button :label="t('chatWindow.rebind')" text size="small" @click="rebinding = true" />
          </span>
          <template v-if="hotkeyTaken" #hint><span class="taken" role="status">{{ t('chatWindow.hotkeyTaken') }}</span></template>
        </FormRow>
        <FormRow :label="t('chatWindow.show')" label-id="cw-show" top>
          <div class="checks" role="group" aria-labelledby="cw-show">
            <span v-for="s in SHOW" :key="s" class="check">
              <Checkbox
                :model-value="look.show[s]"
                binary
                :input-id="`cw-${s}`"
                :disabled="!loaded"
                @update:model-value="(on: boolean) => toggle(s, on)"
              />
              <label :for="`cw-${s}`">{{ t(`chatWindow.items.${s}`) }}</label>
            </span>
          </div>
        </FormRow>
      </FormPanel>
      <!-- Sample lines in the window's look; no viewer data. -->
      <section class="preview" aria-labelledby="cw-preview">
        <h2 id="cw-preview" class="preview-head">{{ t('chatWindow.preview') }}</h2>
        <div class="desk">
          <ol :class="['win', `style-${drawn}`]" :style="{ background: `rgb(0 0 0 / ${look.opacity / 100})`, zoom: look.zoom / 100 }">
            <li v-for="line in sample" :key="line.id" :class="line.item ? 'item' : 'chat'" :style="line.color ? { '--user-color': line.color } : undefined">
              <time v-if="look.show.time">{{ line.time }}</time>
              <template v-if="line.item"><i v-if="line.icon" :class="line.icon" aria-hidden="true"></i>{{ line.text }}</template>
              <template v-else>
                <span v-if="line.badge && look.show.badges" :class="['bdg', line.badge]" :title="t(`chatWindow.sample.${line.badge}`)" role="img" :aria-label="t(`chatWindow.sample.${line.badge}`)">
                  <i :class="['pi', line.badge === 'mod' ? 'pi-shield' : 'pi-star-fill']" aria-hidden="true"></i>
                </span>
                <span v-if="line.avatar" class="av" aria-hidden="true">{{ firstChar(line.name!) }}</span>
                <b :style="{ color: line.color }">{{ line.name }}</b>
                <template v-if="look.show.badges">
                  <RoleChip v-for="g in rolesOf(line.name!).slice(0, ROLES_SHOWN)" :key="g.name" :name="g.name" :color="g.color" />
                  <span v-if="rolesOf(line.name!).length > ROLES_SHOWN" class="more-roles" :title="formatList(rolesOf(line.name!).slice(ROLES_SHOWN).map((g) => g.name))"
                    ><span aria-hidden="true">+{{ rolesOf(line.name!).length - ROLES_SHOWN }}</span
                    ><span class="sr-only">{{ t('viewers.moreRoles', { n: rolesOf(line.name!).length - ROLES_SHOWN }) }}</span></span
                  >
                </template>
                <span class="text">{{ line.text }}</span>
                <span v-if="line.first && look.show.firstChat" class="tag">{{ t('chatWindow.items.firstChat') }}</span>
              </template>
            </li>
          </ol>
        </div>
      </section>
    </div>
    <HotkeyDialog v-model:visible="rebinding" :label="t('chatWindow.unlockAction')" :entry="unlock" />
  </FullPage>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { errorToast, successToast } from '../../../src/admin/toasts'
import HotkeyDialog from '../settings-hotkeys/HotkeyDialog.vue'
import KeyCombo from '../settings-hotkeys/KeyCombo.vue'
import { hotkeys } from '../settings-hotkeys/hotkeys'
import RoleChip from '../viewers/RoleChip.vue'
import { ROLES_SHOWN } from '../../../src/overlay/chat/chat'
import { formatList } from '../../../src/format'
import { viewers } from '../viewers/store'
import { firstChar } from '../../../src/admin/viewerAvatar'
import limits from '../../../src/api/limits.json'

type Show = Schemas['ChatWindowShow']
const unlock = hotkeys.find((k) => k.action === 'unlock')!
const rebinding = ref(false)
const rolesOf = (name: string) => viewers.find((v) => v.name === name)?.groups.filter((g) => g.show) ?? []
const SHOW: (keyof Show)[] = ['time', 'badges', 'firstChat', 'redemptions', 'support']

const { t } = useI18n()
const toast = useToast()
// The Host's defaults until the saved look loads.
const look = ref<Schemas['ChatWindowLook']>({
  opacity: 70,
  zoom: 100,
  style: 'obs',
  show: { time: true, badges: true, firstChat: true, redemptions: true, support: false },
  clickThrough: false,
})
const loaded = ref(false)
const hotkeyTaken = ref(false)
type Look = Schemas['ChatWindowLook']
const copy = (l: Look): Look => ({ ...l, show: { ...l.show } })
/** The last look the Host saved; a failed save goes back to it. */
let saved = copy(look.value)
/** Saves go one after another, so the last change is the one kept. */
let write: Promise<void> = Promise.resolve()
let revision = 0

const styles = computed(() => [
  { value: 'obs', label: t('chatWindow.styles.obs') },
  ...(['default', 'compact', 'bubble'] as const).map((value) => ({ value, label: t(`preview.templates.${value}`) })),
])
/** The chat overlay's template, which the `obs` style follows. */
const obsTemplate = ref<Schemas['ChatTemplate']>('default')
api(client.GET('/api/admin/templates/chat'))
  .then((status) => (obsTemplate.value = status.selected))
  // The preview just keeps the default look.
  .catch(() => {})
/** As the Host draws it: the user's own template is never run in the window. */
const drawn = computed(() => {
  const style = look.value.style === 'obs' ? obsTemplate.value : look.value.style
  return style === 'compact' || style === 'bubble' ? style : 'default'
})

const sample = computed(() => {
  const { redemptions, support } = look.value.show
  return [
    { id: 1, time: '21:04', badge: 'mod', name: t('chatWindow.sample.fish'), color: '#7dd3fc', text: t('chatWindow.sample.fishSays') },
    { id: 2, time: '21:04', name: t('chatWindow.sample.newcomer'), color: '#e4e4e7', text: t('chatWindow.sample.newcomerSays'), first: true, avatar: true },
    ...(redemptions ? [{ id: 3, time: '21:05', item: true, icon: 'pi pi-gift', text: t('chatWindow.sample.redemption') }] : []),
    ...(support ? [{ id: 4, time: '21:05', item: true, text: t('chatWindow.sample.sub') }] : []),
    { id: 5, time: '21:06', badge: 'vip', name: t('chatWindow.sample.berry'), color: '#f9a8d4', text: t('chatWindow.sample.berrySays') },
  ]
})

const failed = (e: unknown) => toast.add(errorToast(errorMessage(e instanceof ApiError ? e.code : String(e))))

api(client.GET('/api/admin/chat-window'))
  .then((initial) => {
    look.value = copy(initial)
    saved = copy(initial)
    loaded.value = true
  })
  .catch(failed)
void checkHotkey()

/** Whether another program holds the unlock hotkey; the desktop app knows once the window clicks through. */
async function checkHotkey() {
  try {
    hotkeyTaken.value = await invoke<boolean>('chat_window_hotkey_taken')
  } catch {
    // Outside the desktop app: nothing to say.
  }
}

/** Saves the look; an open window follows at once. */
function save() {
  const next = copy(look.value)
  const version = ++revision
  const request = write.then(async () => {
    await api(client.PUT('/api/admin/chat-window', { body: next }))
    saved = next
  })
  write = request.catch(() => {})
  request
    .catch((e: unknown) => {
      // Only when nothing newer was changed meanwhile: that change is still on its way.
      if (revision === version) look.value = copy(saved)
      failed(e)
    })
    .finally(checkHotkey)
}

function toggle(item: keyof Show, on: boolean) {
  look.value.show[item] = on
  save()
}

async function openWindow() {
  try {
    await invoke('open_chat_window')
    toast.add(successToast(t('chatWindow.opened')))
  } catch (code) {
    failed(code)
  }
  await checkHotkey()
}
</script>

<style scoped>
.split {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 1rem;
  align-items: start;
}

/* The old prototype's breakpoints, by window width: one column at 1100px, and at 900px the label goes over its field. */
@container view (max-width: 64rem) {
  .split {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (max-width: 1100px) {
  .split {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (max-width: 900px) {
  :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }
}

.range,
.keys,
.check {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
}

.range {
  display: flex;
  flex-wrap: nowrap;
  width: 100%;
}

.range input {
  flex: 1;
  min-width: 0;
}

.range output {
  min-width: 3rem;
  text-align: end;
}

.checks {
  display: grid;
  justify-items: start;
  gap: 0.5rem;
}

kbd {
  padding: 0.125rem 0.375rem;
  border: 1px solid var(--p-surface-600);
  border-radius: 4px;
  font: inherit;
  font-size: 0.8125rem;
}

.card-title {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: center;
  gap: 0.5rem;
  padding: 0.75rem 1rem 0;
}

.card-title h2 {
  margin: 0;
  font-size: 1.0625rem;
}

.preview-head {
  margin: 0 0 0.5rem;
  font-size: 1rem;
}

/* Stands in for a game or the desktop behind the window. */
.desk {
  padding: 2rem;
  border-radius: 6px;
  background: linear-gradient(135deg, #1f4b5a, #3a2f5a);
  overflow: hidden;
}

.win {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.375rem;
  max-width: 22rem;
  margin: 0;
  padding: 0.75rem 1rem;
  border-radius: 6px;
  list-style: none;
  /* The window is dark in either admin theme, so role chips take light text here. */
  --p-text-color: #fff;
  --p-text-muted-color: #a1a1aa;
  color: #fff;
  font-size: 0.875rem;
}

.more-roles {
  margin-left: 0.25rem;
  color: #a1a1aa;
  font-size: 0.75rem;
  white-space: nowrap;
}

.chat :deep(.role) {
  margin-left: 0.25rem;
}

.chat .text {
  margin-left: 0.375rem;
}

.win time {
  margin-right: 0.375rem;
  color: #a1a1aa;
  font-variant-numeric: tabular-nums;
}

.bdg {
  display: inline-flex;
  margin-right: 0.25rem;
  padding: 0.125rem 0.25rem;
  border-radius: 4px;
  color: #0b0c14;
  font-size: 0.625rem;
}

.bdg.mod {
  background: #4ade80;
}

.bdg.vip {
  background: #f472b6;
}

.tag {
  margin: 0 0.25rem 0 0.375rem;
  padding: 0 0.375rem;
  border-radius: 999px;
  background: #0e7490;
  font-size: 0.75rem;
}

.item {
  color: #fca5a5;
}

.item .pi {
  margin-right: 0.375rem;
  font-size: 0.875em;
}

/* A sample avatar, in the window's own colours. */
.av {
  display: inline-grid;
  place-items: center;
  width: 1.25rem;
  height: 1.25rem;
  margin-right: 0.25rem;
  border-radius: 50%;
  background: #2f4b5a;
  font-size: 0.6875rem;
  vertical-align: -0.25rem;
}

/* As ChatWindow.vue draws each style. */
.style-compact {
  gap: 0;
}

.style-compact li {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.style-compact .chat b::after {
  content: ':';
  color: #fff;
}

.style-bubble {
  justify-items: start;
  gap: 0.5em;
}

.style-bubble li {
  max-width: 90%;
  padding: 0.4em 0.8em;
  border-left: 4px solid var(--user-color, #fff);
  border-radius: 1em;
  background: rgb(0 0 0 / 0.7);
}

.style-bubble .chat .text {
  display: block;
  margin-left: 0;
}

.taken {
  color: var(--p-yellow-400);
}
</style>
