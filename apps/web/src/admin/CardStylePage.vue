<template>
  <FullPage tile="checkin" overlay="checkin" :status="t('cardStyle.summary')">
    <LoadFailed v-if="failed" :message="failed" @retry="load" />
    <p v-else-if="!form">{{ t('app.loading') }}</p>
    <form v-else class="split" @submit.prevent="save">
      <FormPanel class="style-panel">
        <ul v-if="uploadError" role="alert" class="plain upload-alert">
          <li>{{ uploadError }}</li>
        </ul>
        <FormRow :label="t('cardStyle.preset')" label-id="cs-preset-label">
          <SelectButton
            :model-value="form.preset"
            :options="presetOptions"
            option-label="label"
            option-value="value"
            :allow-empty="false"
            aria-labelledby="cs-preset-label"
            @update:model-value="(v: string | null) => v && pickPreset(v)"
          />
        </FormRow>

        <FormRow :label="t('cardStyle.backgroundImage')">
          <div class="row">
            <FilePick
              input-id="cs-bg-image"
              :label="t('cardStyle.image')"
              :hint="t('cardStyle.imageHint', { mb: mb(limits.checkin.cardImageMaxBytes) })"
              icon="pi pi-image"
              :accept="IMAGE_ACCEPT"
              @pick="upload($event, 'background_image')"
            />
            <template v-if="form.background_image">
              <img class="thumb" :src="`/checkin/${form.background_image}`" alt="" />
              <Button :label="t('cardStyle.removeImage')" text size="small" @click="removeImage('background_image')" />
            </template>
            <span v-else class="muted">{{ t('cardStyle.solidColor') }}</span>
          </div>
        </FormRow>

        <FormRow :label="t('cardStyle.backgroundColor')" input-id="cs-bg-color">
          <input id="cs-bg-color" v-model="form.background_color" class="color-pick" type="color" />
        </FormRow>

        <FormRow :label="t('cardStyle.stampImage')">
          <div class="row">
            <FilePick
              input-id="cs-stamp-image"
              :label="t('cardStyle.image')"
              :hint="t('cardStyle.imageHint', { mb: mb(limits.checkin.cardImageMaxBytes) })"
              icon="pi pi-image"
              :accept="IMAGE_ACCEPT"
              @pick="upload($event, 'stamp_image')"
            />
            <template v-if="form.stamp_image">
              <img class="thumb" :src="`/checkin/${form.stamp_image}`" alt="" />
              <Button :label="t('cardStyle.removeImage')" text size="small" @click="removeImage('stamp_image')" />
            </template>
            <span v-else class="muted">{{ t('cardStyle.defaultStamp') }}</span>
          </div>
        </FormRow>

        <FormRow :label="t('cardStyle.stampColor')" input-id="cs-stamp-color">
          <input id="cs-stamp-color" v-model="form.stamp_color" class="color-pick" type="color" />
        </FormRow>

        <!-- The per-rows that fill every row of the card's slots (打卡規則), and the one saved. -->
        <FormRow :label="t('cardStyle.perRow')" label-id="cs-per-row-label">
          <Select
            v-model="form.per_row"
            input-id="cs-per-row"
            :options="rowOptions"
            option-label="label"
            option-value="value"
            aria-labelledby="cs-per-row-label"
          />
        </FormRow>

        <FormRow :label="t('cardStyle.title')" input-id="cs-title" top>
          <VarInput id="cs-title" v-model="form.title" :chips="CARD_FIELDS" hash :maxlength="limits.checkin.cardTextMax" />
        </FormRow>

        <FormRow :label="t('cardStyle.description')" input-id="cs-description" top>
          <VarInput id="cs-description" v-model="form.description" :chips="CARD_FIELDS" hash :maxlength="limits.checkin.cardTextMax" />
        </FormRow>

        <FormRow :label="t('cardStyle.animation')" input-id="cs-animation">
          <Select
            v-model="form.animation"
            input-id="cs-animation" :aria-label="t('cardStyle.animation')"
            :options="ANIMATIONS"
            :option-label="(a: string) => t(`cardStyle.animations.${a}`)"
          />
        </FormRow>

        <FormRow :label="t('cardStyle.repeatHeading')" label-id="cs-repeat-label">
          <SelectButton
            v-model="form.show_repeat"
            :options="repeatOptions"
            option-label="label"
            option-value="value"
            :allow-empty="false"
            aria-labelledby="cs-repeat-label"
          />
        </FormRow>

        <template #foot>
          <section class="pack-sec" aria-labelledby="cs-packs-heading">
            <div class="pack-head">
              <h2 id="cs-packs-heading">{{ t('cardStyle.packs.heading') }}</h2>
              <span class="muted">{{ t('cardStyle.packs.sandboxNote') }}</span>
              <div class="pack-actions">
                <Button :label="t('cardStyle.packs.help')" icon="pi pi-book" text @click="help!.open()" />
                <Button :label="t('cardStyle.packs.sample')" icon="pi pi-download" severity="secondary" @click="sample" />
                <FilePick
                  ref="packPick"
                  input-id="cs-pack"
                  :label="t('cardStyle.packs.upload')"
                  :hint="t('cardStyle.packs.uploadHint', { mb: mb(limits.checkin.cardPackMaxBytes) })"
                  accept=".zip,application/zip"
                  :disabled="busy"
                  @pick="uploadPack"
                />
              </div>
            </div>
            <ul v-if="packs.length" class="plain pack-list">
              <li v-for="p in packs" :key="p.id">
                <span class="pack-name">{{ p.name }}</span>
                <Tag v-if="form.preset === `pack:${p.id}`" :value="t('cardStyle.packs.inUse')" severity="success" />
                <DeleteButton class="pack-del" :label="t('cardStyle.packs.delete', { name: p.name })" :disabled="deleting.has(p.id)" @delete="deletePack(p)" />
              </li>
            </ul>
          </section>
        </template>
      </FormPanel>

      <div class="preview-col">
        <CardPreview :style="form" :slots="slots" />
        <div class="actions">
          <Button type="submit" :label="t('cardStyle.save')" :disabled="busy || !dirty" />
          <Button :label="t('cardStyle.test')" icon="pi pi-play" severity="secondary" :disabled="busy" @click="test" />
        </div>
      </div>
    </form>
    <CardPackHelp ref="help" @sample="sample" />
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Select from 'openvue/select'
import SelectButton from 'openvue/selectbutton'
import Tag from 'openvue/tag'
import { useToast } from 'openvue/usetoast'
import { computed, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import CardPreview from './CardPreview.vue'
import CardPackHelp from './CardPackHelp.vue'
import { CARD_FIELDS, downloadSamplePack, importCardImage, IMAGE_ACCEPT, PRESET_COLORS, uploadCardPack } from './cardStyle'
import DeleteButton from './DeleteButton.vue'
import { onDrawerSubmit } from './drawer'
import { perRowChoices } from './perRow'
import FilePick from './FilePick.vue'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'
import LoadFailed from './LoadFailed.vue'
import { keepFocus } from './page'
import { errorToast, successToast } from './toasts'
import VarInput from './VarInput.vue'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'

type Style = Schemas['CardStyleBody']
type Preset = keyof typeof PRESET_COLORS
const PRESETS: Preset[] = ['simple', 'journal']
const ANIMATIONS = ['slide', 'fade', 'pop', 'none']

const { t } = useI18n()
const toast = useToast()
const form = ref<Style>()
const failed = ref('')
const uploadError = ref('')
const busy = ref(false)
const slots = ref(10)
const packs = ref<Schemas['CardPack'][]>([])
const help = ref<InstanceType<typeof CardPackHelp>>()
// The built-in presets, then each installed pack.
const presetOptions = computed(() => [
  ...PRESETS.map((p) => ({ value: p as string, label: t(`cardStyle.presets.${p}`) })),
  ...packs.value.map((p) => ({ value: `pack:${p.id}`, label: p.name })),
])
const repeatOptions = computed(() => [
  { value: true, label: t('cardStyle.repeatShow') },
  { value: false, label: t('cardStyle.repeatHide') },
])
// The style as saved, to know whether the form has changes.
const saved = ref('')
const savedPerRow = computed(() => (saved.value ? (JSON.parse(saved.value) as Style).per_row : undefined))
const rowOptions = computed(() =>
  perRowChoices(slots.value, limits.checkin.cardPerRowMax, savedPerRow.value).map((n) => ({
    value: n,
    label: t('cardStyle.perRowOption', { n, rows: Math.ceil(slots.value / n) }, Math.ceil(slots.value / n)),
  })),
)
const dirty = computed(() => !!form.value && JSON.stringify(form.value) !== saved.value)
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

async function load() {
  try {
    const [style, settings, installed] = await Promise.all([
      api(client.GET('/api/admin/checkin/card-style')),
      api(client.GET('/api/admin/checkin/settings')),
      api(client.GET('/api/admin/checkin/packs')),
    ])
    slots.value = settings.card_slots
    packs.value = installed
    saved.value = JSON.stringify(style)
    form.value = style
    failed.value = ''
  } catch (e) {
    failed.value = message(e)
  }
}

/** A preset brings its own colors, unless the colors were changed from the other preset's. */
function pickPreset(preset: string) {
  if (!form.value) return
  const before = PRESET_COLORS[form.value.preset as Preset]
  const after = PRESET_COLORS[preset as Preset]
  const untouched =
    before && form.value.background_color === before.background && form.value.stamp_color === before.stamp
  form.value.preset = preset
  if (untouched && after) {
    form.value.background_color = after.background
    form.value.stamp_color = after.stamp
  }
}

/** The sample of the built-in style picked, or of the simple one while a pack is. */
async function sample() {
  try {
    const saved = await downloadSamplePack(form.value?.preset === 'journal' ? 'journal' : 'simple')
    if (saved) toast.add(successToast(t('cardStyle.packs.sampleSaved', { file: saved })))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

/** Installs a pack; a refused zip says which file (and where in index.html). */
async function uploadPack(files: File[]) {
  const file = files[0]
  if (!file) return
  uploadError.value = ''
  try {
    const pack = await uploadCardPack(file)
    packs.value = [...packs.value, pack].sort((a, b) => a.name.localeCompare(b.name))
    toast.add(successToast(t('cardStyle.packs.installed', { name: pack.name })))
  } catch (err) {
    uploadError.value = t('cardStyle.uploadFailed', { file: file.name, reason: message(err) })
  }
}

const packPick = ref<InstanceType<typeof FilePick>>()
// Asked again while it is on its way, it would fail as already gone.
const deleting = reactive(new Set<string>())
async function deletePack(p: Schemas['CardPack']) {
  deleting.add(p.id)
  try {
    await api(client.DELETE('/api/admin/checkin/packs/{id}', { params: { path: { id: p.id } } }))
    packs.value = packs.value.filter((x) => x.id !== p.id)
    // The style falls back to the simple one on screen; pick it here too so saving stays valid.
    if (form.value?.preset === `pack:${p.id}`) pickPreset('simple')
    await keepFocus(() => packPick.value?.element())
  } catch (err) {
    toast.add(errorToast(message(err)))
  } finally {
    deleting.delete(p.id)
  }
}

type ImageField = 'background_image' | 'stamp_image'
// Only the picture chosen last goes on the card: an earlier one can take longer to copy in, or be removed meanwhile.
const picks = { background_image: 0, stamp_image: 0 }
async function upload(files: File[], field: ImageField) {
  const file = files[0]
  if (!file || !form.value) return
  const mine = ++picks[field]
  uploadError.value = ''
  try {
    const { name } = await importCardImage(file)
    // Read now: a save meanwhile put another form in its place.
    if (mine === picks[field] && form.value) form.value[field] = name
  } catch (err) {
    if (mine !== picks[field]) return
    uploadError.value = t('cardStyle.uploadFailed', { file: file.name, reason: message(err) })
  }
}

function removeImage(field: ImageField) {
  picks[field]++
  if (form.value) form.value[field] = null
}

// One save at a time: whoever asks meanwhile gets the one on its way.
let saving: Promise<boolean> | undefined
const save = () => (saving ??= put().finally(() => (saving = undefined)))
/** Leaving the page saves it too, with what was changed while that was on its way; a failed save keeps the page. */
async function saveAll() {
  do {
    if (!(await save())) return false
  } while (dirty.value)
  return true
}
async function put(): Promise<boolean> {
  if (!form.value || !dirty.value) return true
  busy.value = true
  const sent = JSON.stringify(form.value)
  try {
    const style = await api(client.PUT('/api/admin/checkin/card-style', { body: form.value }))
    saved.value = JSON.stringify(style)
    // What was changed while it was saving stays, still to be saved.
    if (JSON.stringify(form.value) === sent) form.value = style
    toast.add(successToast(t('cardStyle.saved')))
    return true
  } catch (e) {
    toast.add(errorToast(message(e)))
    return false
  } finally {
    busy.value = false
  }
}
onDrawerSubmit(saveAll)

/** 在 OBS 試播 shows the saved style, so unsaved changes are saved first. */
async function test() {
  if (!(await saveAll())) return
  try {
    await api(client.POST('/api/admin/checkin/card-style/test'))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

void load()
</script>

<style scoped>
/* As the prototype's editor: the form takes the room, the preview keeps to a column that stays in view with its
   buttons while the form scrolls. */
.split {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(20rem, 30rem);
  gap: 1.5rem;
  align-items: start;
  max-width: none;
}

.preview-col {
  position: sticky;
  top: calc(var(--appbar-h, 0px) + 0.75rem);
}

@container view (max-width: 60rem) {
  .split {
    grid-template-columns: minmax(0, 1fr);
  }

  .preview-col {
    position: static;
  }
}

.style-panel {
  max-width: none;
  width: 100%;
}

.upload-alert {
  padding: 0.5rem 0;
  color: var(--p-red-400);
}

.row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
}

.color-pick {
  width: 4.5rem;
  height: 2.25rem;
  padding: 0.125rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
  background: var(--p-surface-950);
  cursor: pointer;
}

.thumb {
  width: 2.5rem;
  height: 2.5rem;
  object-fit: cover;
  border-radius: 4px;
}

.muted,
.hint {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.pack-sec {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
  width: 100%;
}

.pack-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
}

.pack-head h2 {
  margin: 0;
  font-size: 1rem;
}

.pack-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  align-items: center;
  gap: 0.25rem 0.5rem;
  margin-left: auto;
}

.plain {
  list-style: none;
  margin: 0;
  padding: 0;
}

.pack-list li {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.375rem 0;
  border-top: 1px solid var(--p-surface-800);
}

.pack-name {
  font-weight: 600;
}

.pack-del {
  margin-left: auto;
}

.preview-col {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
  min-width: 0;
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}
</style>
