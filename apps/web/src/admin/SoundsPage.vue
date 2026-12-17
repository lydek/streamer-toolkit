<template>
  <FullPage tile="sound" overlay="sound" :status="library ? t('sound.count', { n: library.sounds.length }) : undefined">
    <!-- Applied on top of every sound's own volume and the reward videos'. Dragging changes only the number shown;
         letting go saves it. -->
    <div class="master">
      <label for="sound-master">{{ t('sound.master') }}</label>
      <input
        id="sound-master"
        v-model.number="master.value.value"
        type="range"
        min="0"
        max="100"
        :disabled="!library"
        @change="master.commit()"
      />
      <output for="sound-master">{{ master.value.value }}%</output>
    </div>
    <ShownList ref="list" :items="library?.sounds ?? []" :label="t('sound.search')" :text="(s) => s.label" :keep="(s) => s.id === editing">
    <template #head>
      <span class="formats">{{ t('sound.formats') }}</span>
    </template>
    <template #action>
      <span class="buttons">
        <Button :label="t('sound.combo.new')" icon="pi pi-clone" severity="secondary" :disabled="!files.length || editing !== undefined" @click="editing = ''" />
        <FilePick ref="pick" input-id="sound-file" :label="t('sound.file')" icon="pi pi-plus" accept=".mp3,.wav,.ogg,audio/mpeg,audio/wav,audio/ogg" :disabled="busy" @pick="choose" />
      </span>
    </template>
    <template #default="{ items }">
    <p v-if="importError" role="alert" class="import-error">{{ importError }}</p>

    <div v-if="editing === ''" class="card">
      <ComboEditor :files="files" @saved="saved" @cancel="editing = undefined" />
    </div>

    <LoadFailed v-if="failed" :message="failed" @retry="load" />
    <p v-else-if="!library">{{ t('app.loading') }}</p>
    <div v-else-if="library.sounds.length === 0 && editing !== ''" class="tbl-wrap">
      <div class="empty"><i class="pi pi-volume-up" aria-hidden="true"></i><b>{{ t('sound.empty') }}</b></div>
    </div>
    <ul v-else-if="library.sounds.length" class="sounds">
      <template v-for="s in items" :key="s.id">
        <li v-if="editing === s.id && isCombo(s)">
          <ComboEditor :files="files" :combo="s" @saved="saved" @cancel="editing = undefined" />
        </li>
        <ComboRow
          v-else-if="isCombo(s)"
          :data-sound="s.id"
          :combo="s"
          :used-by="s.used_by.map((slot) => slotLabel(slot, t, rewardTitles))"
          @edit="editing = s.id"
          @deleted="deleted"
          @error="report"
        />
        <SoundRow
          v-else
          :data-sound="s.id"
          :sound="s"
          :used-by="s.used_by.map((slot) => slotLabel(slot, t, rewardTitles))"
          @changed="load"
          @deleted="deleted"
          @error="report"
        />
      </template>
    </ul>
    </template>
    </ShownList>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import LoadFailed from './LoadFailed.vue'
import { ApiError, type Schemas, api, client } from './api'
import { useDrawerSetting } from './drawer'
import FullPage from './FullPage.vue'
import FilePick from './FilePick.vue'
import { errorToast, successToast } from './toasts'
import { keepFocus } from './page'
import { revealFocus } from './revealFocus'
import ShownList from './ShownList.vue'
import { importSound, measureUnmeasured, slotLabel } from './sounds'
import ComboEditor from './ComboEditor.vue'
import ComboRow from './ComboRow.vue'
import SoundRow from './SoundRow.vue'
import { type Combo, isCombo } from './combo'

const { t } = useI18n()
const toast = useToast()
const pick = ref<InstanceType<typeof FilePick>>()
const list = ref<{ reveal: (match: (s: { id: string }) => boolean) => void }>()
/** A new sound may be past the rows the list draws. */
function reveal(id: string) {
  list.value?.reveal((s) => s.id === id)
  void revealFocus(() => [...document.querySelectorAll<HTMLElement>('[data-sound]')].find((r) => r.dataset.sound === id))
}
const library = shallowRef<Schemas['SoundLibrary']>()
// Combos come in the same list as files; a combo plays files only (no nesting).
const files = computed(() => (library.value?.sounds ?? []).filter((s) => !isCombo(s)))
// '' is a new combo, an ID is that combo being edited.
const editing = ref<string>()
const failed = ref('')
const importError = ref('')
const busy = ref(false)
const rewards = ref<Schemas['Reward'][]>([])
const savedMaster = ref(100)
const master = useDrawerSetting(savedMaster, (volume) => api(client.PUT('/api/admin/sounds/volume', { body: { volume } })))
watch(library, (l) => l && (savedMaster.value = l.volume))
// Reward titles for each sound's "used by"; what a reward plays is set on 兌換時播放.
const rewardTitles = computed(() => new Map(rewards.value.map((r) => [r.id, r.title])))

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code) : String(e))

// Reads can come back out of order: only the latest one counts, or a row would take an older name again.
let reads = 0
async function load() {
  const mine = ++reads
  try {
    const next = await api(client.GET('/api/admin/sounds'))
    if (mine !== reads) return
    library.value = next
    failed.value = ''
  } catch (e) {
    if (mine !== reads) return
    failed.value = e instanceof ApiError ? errorMessage(e.code) : t('sound.loadFailed')
  }
}

async function choose(files: File[]) {
  importError.value = ''
  const file = files[0]
  if (!file) return
  busy.value = true
  try {
    const sound = await importSound(file)
    toast.add(successToast(t('sound.imported', { label: sound.label })))
    // Its length decides how long it holds the presentation queue; a failure is retried when the window opens.
    void measureUnmeasured().catch(() => {})
    await load()
    reveal(sound.id)
  } catch (e) {
    importError.value = message(e)
  } finally {
    busy.value = false
  }
}

async function saved(combo: Combo) {
  editing.value = undefined
  toast.add(successToast(t('sound.combo.saved', { label: combo.label })))
  await load()
  reveal(combo.id)
}

async function deleted(s: Schemas['Sound'] | Combo) {
  toast.add(successToast(t('sound.deleted', { label: s.label })))
  await load()
  // The deleted row took the focused button with it.
  await keepFocus(() => pick.value?.element())
}

const report = (e: unknown) => toast.add(errorToast(message(e)))

async function loadRewards() {
  // Without the list, a reward shows by its ID.
  rewards.value = await api(client.GET('/api/admin/checkin/rewards')).catch(() => [])
}

void load()
void loadRewards()
</script>

<style scoped>
.copy {
  align-self: flex-start;
}

.import-error {
  margin: 0 0 0.75rem;
}

.formats {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.buttons {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.card {
  margin-bottom: 1rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.master {
  display: grid;
  grid-template-columns: minmax(0, 8rem) minmax(0, 20rem) auto;
  align-items: center;
  gap: 0.5rem 1rem;
  margin-bottom: 1rem;
  padding: 1rem 1.25rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.master input {
  min-width: 0;
  /* The track looks the same; the box that takes a press is a touch target. */
  min-height: 24px;
  accent-color: var(--p-primary-color);
}

.master output {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
  text-align: right;
}

/* One card around all the sounds; the rows draw their own separators (SoundRow). */
.sounds {
  margin: 0;
  padding: 0;
  border-radius: 6px;
  background: var(--p-surface-900);
  list-style: none;
}

.sounds > li + li {
  border-top: 1px solid var(--p-surface-800);
}
</style>
