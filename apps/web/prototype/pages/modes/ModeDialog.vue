<template>
  <!-- 編輯／新增模式 (prototype dlg-mode) and its delete confirmation. -->
  <AppDialog ref="dialog" class="sheet mode-dialog" aria-labelledby="mode-title" @keydown.esc="back">
    <template v-if="deleting">
      <h2 id="mode-title">{{ t('modes.deleteTitle', { name: editing?.name }) }}</h2>
      <div class="buttons sheet-actions">
        <Button ref="keep" :label="t('features.cancel')" text @click="deleting = false" />
        <Button :label="t('modes.delete')" severity="danger" @click="remove" />
      </div>
    </template>
    <form v-else @submit.prevent="save">
      <h2 id="mode-title">{{ t(editing ? 'modes.editTitle' : 'modes.add') }}</h2>
      <div class="form-grid">
        <div class="field span2">
          <label for="mode-name">{{ t('modes.name') }}</label>
          <InputText id="mode-name" v-model="form.name" maxlength="20" required />
        </div>
        <div class="field">
          <label aria-hidden="true">{{ t('modes.icon') }}</label>
          <SelectButton v-model="form.icon" class="icon-pick" :options="ICONS" option-label="name" option-value="value" :allow-empty="false" :aria-label="t('modes.icon')">
            <template #option="{ option }"><i :class="option.value" aria-hidden="true"></i><span class="sr-only">{{ t(`modes.icons.${option.name}`) }}</span></template>
          </SelectButton>
        </div>
        <div class="field two">
          <label for="mode-scene">{{ t('mixer.scene') }}</label>
          <Select v-model="form.scene" input-id="mode-scene" :aria-label="t('mixer.scene')" :options="scenes.map((s) => s.name)" append-to="self" />
        </div>
        <div class="span2">
          <p class="section-label">{{ t('modes.sources') }}</p>
          <div class="tbl-wrap src">
            <table class="table">
              <thead>
                <tr>
                  <th scope="col">{{ t('scene.item') }}</th>
                  <th scope="col">{{ t('scene.shown') }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="r in rows" :key="r.key" :class="{ child: r.child }">
                  <th scope="row">
                    <Button
                      v-if="r.count !== undefined"
                      :icon="unfolded(r.name) ? 'pi pi-chevron-down' : 'pi pi-chevron-right'"
                      text
                      rounded
                      size="small"
                      :aria-expanded="unfolded(r.name)"
                      :aria-label="t(unfolded(r.name) ? 'scene.fold' : 'scene.unfold', { group: r.name })"
                      @click="open[r.name] = !unfolded(r.name)"
                    />
                    <i v-if="r.count !== undefined" class="pi pi-folder" aria-hidden="true"></i>
                    <span>{{ r.name }}</span>
                    <small v-if="r.count !== undefined" class="muted">{{ t('modes.count', { n: r.count }) }}</small>
                    <span v-if="r.gone" class="tag warn">{{ t('modes.gone') }}</span>
                  </th>
                  <td>
                    <SelectButton
                      :model-value="choice(r.name)"
                      :options="SHOWN"
                      :option-label="(v: Change) => t(`modes.shown.${v}`)"
                      :allow-empty="false"
                      :aria-label="r.gone ? t('modes.goneLabel', { name: r.name }) : r.name"
                      size="small"
                      @update:model-value="(v: Change) => (chosen[form.scene] = { ...chosen[form.scene], [r.name]: v })"
                    />
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
        <div v-for="a in AUDIO" :key="a" class="field">
          <label :for="`mode-${a}`">{{ t(`modes.audio.${a}`) }}</label>
          <Select v-model="form[a][0]" :input-id="`mode-${a}`" :aria-label="t(`modes.audio.${a}`)" :options="['keep', 'mute', 'on']" :option-label="(v: string) => t(`modes.audioState.${v}`)" append-to="self" />
          <span v-if="form[a][0] === 'on'" class="unit-row">
            <InputText v-model="db[a]" type="number" min="-100" max="26" step="0.1" required :aria-label="t('modes.volumeOf', { name: t(`modes.audio.${a}`) })" />
            <span>dB</span>
          </span>
        </div>
        <div class="field">
          <label for="mode-music">{{ t('modules.names.bgm') }}</label>
          <Select v-model="form.music" input-id="mode-music" :aria-label="t('modules.names.bgm')" :options="musicOptions" option-label="label" option-value="value" append-to="self" />
        </div>
        <fieldset class="span2 acts">
          <legend class="section-label">{{ t('modes.actions') }}</legend>
          <div class="act">
            <label for="mode-rest">{{ t('modes.rest') }}</label>
            <Select v-model="form.rest" input-id="mode-rest" :aria-label="t('modes.rest')" :options="SHOWN" :option-label="(v: Change) => t(`modes.restState.${v}`)" append-to="self" />
            <span v-if="form.rest === 'on'" class="unit-row">
              {{ t('modes.countdown') }}
              <InputText v-model="minutes" type="number" min="1" max="1440" required :aria-label="t('modes.minutesLabel')" />
              {{ t('modes.minutes') }}
            </span>
          </div>
          <div class="act">
            <span class="check">
              <Checkbox v-model="sends" binary input-id="mode-chat" />
              <label for="mode-chat">{{ t('modes.chat') }}</label>
            </span>
            <InputText v-model="form.chat" class="text" maxlength="500" pattern=".*\S.*" :disabled="!sends" :required="sends" :aria-label="t('modes.chatText')" />
          </div>
          <div v-for="k in (['clips', 'rewards'] as const)" :key="k" class="act">
            <label :for="`mode-${k}`">{{ t(`modes.${k}`) }}</label>
            <Select v-model="form[k]" :input-id="`mode-${k}`" :aria-label="t(`modes.${k}`)" :options="['keep', 'off', 'on']" :option-label="(v: Change) => t(`modes.pause.${v}`)" append-to="self" />
          </div>
        </fieldset>
      </div>
      <div class="buttons sheet-actions">
        <Button v-if="editing" :label="t('modes.delete')" icon="pi pi-trash" severity="danger" text class="delete" @click="deleting = true" />
        <Button :label="t('features.cancel')" text @click="dialog?.close()" />
        <Button type="submit" :label="t('modes.save')" />
      </div>
    </form>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import SelectButton from 'openvue/selectbutton'
import { useToast } from 'openvue/usetoast'
import { computed, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { api, client } from '../../../src/admin/api'
import { useLiveEvents } from '../../../src/admin/liveState'
import { successToast } from '../../../src/admin/toasts'
import { type Change, type Mode, modes } from './modes'

const SHOWN: Change[] = ['keep', 'on', 'off']
const AUDIO = ['mic', 'desk'] as const
const ICONS = ['microphone', 'comments', 'moon', 'desktop', 'star'].map((name) => ({ name, value: `pi pi-${name}` }))

const { t } = useI18n()
const toast = useToast()
const live = useLiveEvents()
const scenes = computed(() => live.value.obsState?.scenes ?? [])
const dialog = ref<InstanceType<typeof AppDialog>>()
const editing = ref<Mode>()
const deleting = ref(false)
const keep = ref<{ $el: HTMLElement }>()
// The confirmation opens on 取消, and Esc goes back to the form.
watch(keep, (button) => button?.$el.focus())
function back(e: KeyboardEvent) {
  if (!deleting.value) return
  e.preventDefault()
  deleting.value = false
}

const blank = (): Mode => ({
  name: '', icon: ICONS[0].value, lines: [], scene: '唱歌', sources: {}, mic: ['keep'], desk: ['keep'], music: 'keep', rest: 'keep', minutes: 10, chat: '', clips: 'keep', rewards: 'keep',
})
const form = ref<Mode>(blank())
// Typed as text, so an empty or out-of-range value stays for the browser to point at.
const db = reactive({ mic: '0', desk: '0' })
const minutes = ref('10')
const sends = ref(false)
// Each scene's choices are kept while the dialog is open: looking at another scene and coming back loses nothing.
const chosen = ref<Record<string, Record<string, Change>>>({})
const open = ref<Record<string, boolean>>({})

const playlists = ref<string[]>([])
const musicOptions = computed(() => [
  { value: 'keep', label: t('modes.shown.keep') },
  { value: 'stop', label: t('modes.stop') },
  ...playlists.value.map((name) => ({ value: name, label: name })),
])

const items = computed(() => scenes.value.find((s) => s.name === form.value.scene)?.items ?? [])
const choice = (name: string): Change => chosen.value[form.value.scene]?.[name] ?? 'keep'
// A folded group opens when something in it is set.
const unfolded = (group: string) =>
  open.value[group] ?? (group !== '攝影機組' || !!items.value.find((i) => i.source === group)?.children?.some((c) => choice(c.source) !== 'keep'))
const rows = computed(() => {
  const names = new Set(items.value.flatMap((i) => [i.source, ...(i.children ?? []).map((c) => c.source)]))
  const row = (name: string, more: { gone?: boolean; child?: boolean; count?: number } = {}) => ({ key: `${form.value.scene}/${name}`, name, ...more })
  return [
    // Saved sources the scene no longer has come first, so they are seen and can be set back to 不改.
    ...Object.keys(chosen.value[form.value.scene] ?? {}).filter((n) => !names.has(n)).map((n) => row(n, { gone: true })),
    ...items.value.flatMap((i) =>
      i.kind === 'group'
        ? [row(i.source, { count: i.children?.length ?? 0 }), ...(unfolded(i.source) ? (i.children ?? []).map((c) => row(c.source, { child: true })) : [])]
        : [row(i.source)],
    ),
  ]
})

function nameInput() {
  return document.getElementById('mode-name') as HTMLInputElement | null
}
function checkName() {
  const name = form.value.name.trim()
  const taken = modes.list.some((m) => m.name === name && m !== editing.value)
  nameInput()?.setCustomValidity(!name ? t('modes.needName') : taken ? t('modes.sameName') : '')
  return !!name && !taken
}

/** `from`: a saved mode to edit, what is on air now, or nothing (every choice is 不改). */
function start(from?: Mode | 'obs') {
  const saved = typeof from === 'object' ? from : undefined
  const next = saved ? { ...saved, mic: [...saved.mic], desk: [...saved.desk] } as Mode : blank()
  const set: Record<string, Change> = Object.fromEntries(Object.entries(next.sources).map(([n, shown]) => [n, shown ? 'on' : 'off']))
  if (from === 'obs') {
    next.scene = live.value.obsState?.scene ?? next.scene
    next.mic = ['on', 0]
    next.desk = ['on', -12]
    for (const i of scenes.value.find((s) => s.name === next.scene)?.items ?? []) {
      for (const o of [i, ...(i.children ?? [])]) set[o.source] = o.enabled ? 'on' : 'off'
    }
  }
  editing.value = saved
  form.value = next
  db.mic = String(next.mic[1] ?? 0)
  db.desk = String(next.desk[1] ?? 0)
  minutes.value = String(next.minutes)
  sends.value = !!next.chat
  chosen.value = { [next.scene]: set }
  open.value = from === 'obs' ? { 攝影機組: true } : {}
  deleting.value = false
  dialog.value?.open()
  void api(client.GET('/api/admin/music')).then((m) => (playlists.value = m.playlists.map((p) => p.name))).catch(() => {})
}
defineExpose({ open: start })
// The name field is new each time the form shows, so its message is set again. Checked against the model: the field
// may not hold it yet.
watch(() => [form.value.name, dialog.value?.isOpen, deleting.value], () => checkName(), { flush: 'post' })

function save() {
  if (!checkName()) return nameInput()?.reportValidity()
  // As the single-file prototype: saving says so and the cards keep what they showed.
  toast.add(successToast(t('modes.saved')))
  dialog.value?.close()
}

function remove() {
  const gone = editing.value!
  modes.list.splice(modes.list.findIndex((m) => m.name === gone.name), 1)
  dialog.value?.close()
  toast.add(successToast(t('modes.deleted', { name: gone.name })))
}
</script>

<style scoped>
.mode-dialog {
  width: min(40rem, calc(100vw - 2rem));
}

.two {
  grid-column: span 2;
}

/* The five icons share one third of the row: tighter buttons keep them on one line. */
.mode-dialog :deep(.icon-pick) {
  gap: 0.125rem;
}

.mode-dialog :deep(.icon-pick .p-togglebutton) {
  padding-inline: 0.5rem;
}

.src {
  max-height: 14rem;
  overflow: auto;
}

.src th[scope='row'] {
  font-weight: normal;
  text-align: start;
}

.src th[scope='row'] > * {
  margin-inline-end: 0.375rem;
}

.src .child th {
  padding-inline-start: 2.5rem;
}

.tag.warn {
  color: var(--p-yellow-400);
}

.muted {
  color: var(--p-text-muted-color);
}

.acts {
  display: grid;
  gap: 0.5rem;
  margin: 0;
  padding: 0;
  border: 0;
}

.act {
  display: grid;
  grid-template-columns: 9rem minmax(0, 10rem) minmax(0, 1fr);
  align-items: center;
  gap: 0.5rem;
}

.act .text {
  grid-column: 2 / -1;
}

.unit-row,
.check {
  display: flex;
  align-items: center;
  gap: 0.375rem;
}

.unit-row .p-inputtext {
  width: 5.5rem;
}

@media (max-width: 600px) {
  .two {
    grid-column: auto;
  }

  .act {
    grid-template-columns: minmax(0, 1fr);
  }

  .act .text {
    grid-column: auto;
  }
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-top: 1rem;
}

.delete {
  margin-inline-end: auto;
}
</style>
