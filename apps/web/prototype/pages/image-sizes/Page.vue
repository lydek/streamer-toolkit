<template>
  <FullPage tile="image-sizes">
    <FormPanel class="setup-panel">
      <FormRow :label="t('imageSizes.kind')" label-id="is-kind">
        <SelectButton
          v-model="kind"
          :options="KINDS"
          :option-label="(k: ImageKind) => t(`imageSizes.kindsShort.${k}`)"
          :allow-empty="false"
          aria-labelledby="is-kind"
          aria-describedby="is-kind-hint"
        >
          <template #option="{ option }">
            <i :class="KIND_ICONS[option as ImageKind]" aria-hidden="true"></i>
            <span>{{ t(`imageSizes.kindsShort.${option}`) }}</span>
          </template>
        </SelectButton>
        <template #hint><span id="is-kind-hint">{{ t(bgMode === 'color' ? `imageSizes.rulesColor.${kind}` : `imageSizes.rules.${kind}`) }}</span></template>
      </FormRow>

      <FormRow :label="t('imageSizes.picture')">
        <div class="drop">
          <FilePick
            :drop-text="file && file !== SAMPLE ? file.name : t('imageSizes.dropAll', { mb: mb(limits.imageSizes.maxBytes) })"
            :label="t('imageSizes.pick')"
            icon="pi pi-upload"
            :accept="IMAGE_SIZES_ACCEPT"
            @pick="(files) => choose(files[0])"
          />
        </div>
      </FormRow>

      <FormRow :label="t('imageSizes.fit')" label-id="is-fit">
        <SelectButton
          v-model="fit"
          :options="FITS"
          :option-label="(f: Fit) => t(`imageSizes.fits.${f}`)"
          :allow-empty="false"
          aria-labelledby="is-fit"
        />
      </FormRow>

      <FormRow v-if="fit === 'manual' && source" :label="t('imageSizes.cropFields')" top>
        <div class="crop-wrap">
          <ImageCropper v-model="crop" :src="source.url" :width="source.width" :height="source.height" :ratio="ratio" @commit="run" />
          <!-- The same rectangle as numbers, in the picture's pixels; 等比例 keeps its width ÷ height. -->
          <fieldset class="crop-fields">
            <legend class="sr-only">{{ t('imageSizes.cropFields') }}</legend>
            <span v-for="f in FIELDS" :key="f" class="crop-field">
              <label :for="`crop-${f}`">{{ f === 'w' ? t('imageSizes.cropW') : f === 'h' ? t('imageSizes.cropH') : f.toUpperCase() }}</label>
              <InputNumber
                :key="keys[`crop-${f}`] ?? 0"
                :input-id="`crop-${f}`"
                :model-value="crop[f]"
                :min="0"
                :max-fraction-digits="0"
                :use-grouping="false"
                input-class="crop-input"
                @update:model-value="(v: number | null) => setField(f, v)"
              />
            </span>
            <Button
              :label="t('imageSizes.cropLock')"
              :icon="ratio ? 'pi pi-lock' : 'pi pi-lock-open'"
              :aria-pressed="!!ratio"
              size="small"
              severity="secondary"
              @click="ratio = ratio ? undefined : crop.w / crop.h"
            />
            <Button :label="t('imageSizes.cropReset')" size="small" text @click="resetCrop" />
          </fieldset>
        </div>
        <template #hint>{{ t('imageSizes.fitHint') }}</template>
      </FormRow>

      <!-- Padding: transparent, or a color the broadcaster picks (pad and a picked rectangle use it). -->
      <FormRow :label="t('imageSizes.bg')" label-id="is-bg">
        <div class="bg-row">
          <SelectButton
            v-model="bgMode"
            :options="BG_MODES"
            :option-label="(m: 'none' | 'color') => t(`imageSizes.bgs.${m}`)"
            :allow-empty="false"
            aria-labelledby="is-bg"
            @update:model-value="run"
          />
          <input
            v-if="bgMode === 'color'"
            v-model="bgColor"
            type="color"
            class="bg-color"
            :aria-label="t('imageSizes.bgColor')"
            @change="run"
          />
        </div>
      </FormRow>
    </FormPanel>

    <section class="results-section" aria-labelledby="out-h">
      <div class="sec-head">
        <h2 id="out-h">{{ t('imageSizes.resultsHeading') }}</h2>
        <span class="muted">{{ t('imageSizes.resultsHint') }}</span>
        <Button class="push" :label="t('imageSizes.download')" icon="pi pi-download" :disabled="!sized || busy" @click="download" />
      </div>

      <!-- The last results stay while new ones are made, so the page keeps its height and scroll position. -->
      <p v-if="failed" role="alert">{{ failed }}</p>
      <p v-else-if="busy && !sized">{{ t('app.loading') }}</p>
      <!-- One card a size. Before a picture is picked they show the sample artwork. -->
      <div v-if="cards.length && !failed" class="results" :class="{ updating: busy }" :aria-busy="busy">
        <article v-for="img in cards" :key="img.px" class="size-card" :data-size="img.px">
          <div class="card-top">
            <h3>{{ img.px }} × {{ img.px }}</h3>
            <span v-if="img.bytes === undefined" class="pill sample">{{ t('imageSizes.sample') }}</span>
            <span v-else class="pill kb" :class="img.too_large ? 'bad' : 'ok'">
              <i class="pi" :class="img.too_large ? 'pi-times' : 'pi-check'" aria-hidden="true"></i>
              {{ t('imageSizes.kb', { kb: (img.bytes / KiB).toFixed(1) }) }}
            </span>
          </div>
          <div class="preview"><img :src="img.data_url || undefined" :width="img.px" :height="img.px" :alt="t('imageSizes.alt', { px: img.px })" /></div>
          <!-- As Twitch's dark and light chat show it: a badge before a name, a points icon before the balance. -->
          <div v-for="bg in BACKGROUNDS" :key="bg" class="chat" :class="bg" role="group" :aria-label="t(bg === 'dark' ? 'imageSizes.chatDark' : 'imageSizes.chatLight')">
            <img :src="img.data_url || undefined" alt="" width="18" height="18" />
            <span v-if="kind === 'points'" class="balance">∞</span>
            <template v-else><b>{{ t('imageSizes.mockName') }}</b>{{ t('imageSizes.mockLine') }}</template>
          </div>
          <Button
            v-if="img.bytes !== undefined"
            :label="t('imageSizes.downloadShort')"
            icon="pi pi-download"
            severity="secondary"
            :aria-label="t('imageSizes.downloadOne', { px: img.px })"
            @click="downloadOne(img)"
          />
        </article>
        <p v-if="sized?.images.some((i) => i.too_large)" class="over">{{ t('imageSizes.tooLarge') }}</p>
      </div>
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import SelectButton from 'openvue/selectbutton'
import { computed, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { KiB } from '../../../src/admin/units'
import limits from '../../../src/api/limits.json'
import { mb } from '../../../src/errorLimits'
import { useRoute } from 'vue-router'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas } from '../../../src/admin/api'
import FilePick from '../../../src/admin/FilePick.vue'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import ImageCropper from '../../../src/admin/ImageCropper.vue'
import {
  type Crop,
  type Fit,
  IMAGE_SIZES_ACCEPT,
  IMAGE_SIZES_MAX_BYTES,
  type ImageKind,
  centeredCrop,
  makeSizes,
  sampleImage,
  setCropField,
  zipName,
} from '../../../src/admin/imageSizes'
import { saveFile } from '../../../src/admin/save'
import { zipOf } from './zip'
import { useRedraw } from '../shell/redraw'

const pngBytes = (dataUrl: string) => Uint8Array.from(atob(dataUrl.slice(dataUrl.indexOf(',') + 1)), (c) => c.charCodeAt(0))

const KINDS: ImageKind[] = ['badge', 'points']
const KIND_ICONS: Record<ImageKind, string> = { badge: 'pi pi-star', points: 'pi pi-circle' }
// The prototype opens with a sample picture already sized, as the single-file prototype did.
const SAMPLE = new File(['<svg xmlns="http://www.w3.org/2000/svg" width="512" height="400"><circle cx="256" cy="200" r="190" fill="#9146ff"/></svg>'], 'sample.png', { type: 'image/svg+xml' })
const FITS: Fit[] = ['pad', 'crop', 'manual']
const BACKGROUNDS = ['dark', 'light']
// The Host's sizes (crates/host/src/image_sizes.rs), needed here only for the sample cards.
const SIZES: Record<ImageKind, number[]> = { badge: [72, 36, 18], points: [112, 56, 28] }

const { t } = useI18n()
const { keys, redraw } = useRedraw()
const route = useRoute()
/** `?kind=badge|points` (the home drawer's two entries) opens that kind; anything else opens the badge. */
const kindAsked = () => (KINDS.find((k) => k === route.query.kind) ?? 'badge')
const kind = ref<ImageKind>(kindAsked())
watch(() => route.query.kind, () => (kind.value = kindAsked()))
const fit = ref<Fit>('pad')
const file = shallowRef<File>()
const sized = shallowRef<Schemas['SizedImages']>()
const busy = ref(false)
const failed = ref('')
// What the cards show: the sample until a picture is picked, then the Host's answer for it.
interface Card {
  px: number
  data_url: string
  bytes?: number
  too_large?: boolean
}
const cards = computed<Card[]>(() => (file.value ? (sized.value?.images ?? []) : SIZES[kind.value].map((px) => ({ px, data_url: sampleImage(px) }))))
// The picture as shown under the frame, with its own size; the frame starts centered and as large as it fits.
const source = shallowRef<{ url: string; width: number; height: number }>()
const crop = ref<Crop>({ x: 0, y: 0, w: 1, h: 1 })
const BG_MODES: ('none' | 'color')[] = ['none', 'color']
const bgMode = ref<'none' | 'color'>('none')
const bgColor = ref('#1f2937')
const background = () => (bgMode.value === 'color' ? bgColor.value : null)
// Width ÷ height while 等比例 is on.
const ratio = ref<number>()
const FIELDS = ['x', 'y', 'w', 'h'] as const

function setField(field: keyof Crop, value: number | null) {
  if (value === null || !source.value) return
  crop.value = setCropField(crop.value, field, value, source.value.width, source.value.height, ratio.value)
  if (crop.value[field] !== value) void redraw(`crop-${field}`)
  void run()
}

function resetCrop() {
  if (!source.value) return
  crop.value = centeredCrop(source.value.width, source.value.height)
  ratio.value = undefined
  void run()
}

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code) : String(e))
// Each request's number; only the latest one's answer (result, error, busy) shows.
let request = 0

async function run() {
  const picked = file.value
  if (!picked) return
  const mine = ++request
  // A picked square needs the picture's size first (the frame starts from it); until then nothing shows.
  if (fit.value === 'manual' && !source.value) {
    sized.value = undefined
    busy.value = false
    return
  }
  busy.value = true
  failed.value = ''
  try {
    const result = await makeSizes(picked, kind.value, fit.value, crop.value, background())
    if (mine === request) sized.value = result
  } catch (e) {
    if (mine !== request) return
    sized.value = undefined
    failed.value = message(e)
  } finally {
    if (mine === request) busy.value = false
  }
}

function choose(f: File | undefined) {
  if (!f) return
  file.value = f
  source.value = undefined
  // The last picture's sizes go at once, and an answer still on its way for it is dropped.
  sized.value = undefined
  failed.value = ''
  void run()
  // Too large: the Host would refuse it, so it is not read here either (run says why, except for a picked square).
  if (f.size > IMAGE_SIZES_MAX_BYTES) {
    if (fit.value === 'manual') failed.value = message(new ApiError('image_sizes.too_large'))
    return
  }
  // The frame needs the picture's own size; a picked square waits for it. A data: URL, since the admin window's
  // CSP allows no blob: images.
  const unreadable = () => {
    if (file.value === f && fit.value === 'manual') failed.value = message(new ApiError('image_sizes.failed'))
  }
  const reader = new FileReader()
  reader.onerror = unreadable
  reader.onload = () => {
    const url = String(reader.result)
    const img = new Image()
    img.onerror = unreadable
    img.onload = () => {
      if (file.value !== f) return
      source.value = { url, width: img.naturalWidth, height: img.naturalHeight }
      crop.value = centeredCrop(img.naturalWidth, img.naturalHeight)
      ratio.value = undefined
      if (fit.value === 'manual') void run()
    }
    img.src = url
  }
  reader.readAsDataURL(f)
}

watch([kind, fit], () => void run())
choose(SAMPLE)

// The same save dialog as the ZIP; the PNG is already in the data URL, so it is decoded here instead of fetched.
async function downloadOne(img: { px: number; data_url: string }) {
  try {
    await saveFile(`${kind.value}-${img.px}px.png`, { description: 'PNG', mime: 'image/png', extension: '.png' }, async () => {
      const bytes = Uint8Array.from(atob(img.data_url.slice(img.data_url.indexOf(',') + 1)), (c) => c.charCodeAt(0))
      return new Blob([bytes], { type: 'image/png' })
    })
  } catch (e) {
    failed.value = message(e)
  }
}

async function download() {
  const picked = file.value
  if (!picked) return
  try {
    // No Host to zip them: the sizes on screen go into a zip made here.
    await saveFile(zipName(picked.name, kind.value), { description: 'ZIP', mime: 'application/zip', extension: '.zip' }, async () =>
      zipOf(cards.value.map((c) => ({ name: `${kind.value}-${c.px}px.png`, bytes: pngBytes(c.data_url) }))),
    )
  } catch (e) {
    failed.value = message(e)
  }
}
</script>

<style scoped>
.setup-panel {
  width: 100%;
}

.drop {
  max-width: 36rem;
}

.bg-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
}

.bg-color {
  width: 2.5rem;
  height: 2rem;
  padding: 0.125rem;
  border: 1px solid var(--p-surface-600);
  border-radius: 6px;
  background: none;
}

.crop-wrap {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.crop-fields {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  margin: 0;
  padding: 0;
  border: 0;
}

.crop-field {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
}

.crop-field :deep(.crop-input) {
  width: 5.5rem;
}

.results-section {
  margin-top: 1.5rem;
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.sec-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
}

.sec-head h2 {
  margin: 0;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.push {
  margin-left: auto;
}

.results {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(14rem, 100%), 1fr));
  gap: 1rem;
}

.results.updating {
  opacity: 0.6;
}

.size-card {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
  padding: 1rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.card-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
}

.card-top h3 {
  margin: 0;
  font-size: 1rem;
}

.pill {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0 0.5rem;
  border-radius: 999px;
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
}

.pill.sample {
  background: var(--p-surface-800);
  color: var(--p-text-muted-color);
}

.pill.ok {
  background: color-mix(in srgb, var(--p-green-400) 14%, var(--p-surface-900));
  color: var(--p-green-300);
}

.pill.bad {
  background: color-mix(in srgb, var(--p-red-400) 14%, var(--p-surface-900));
  color: var(--p-red-300);
}

/* A checkerboard, so transparent parts show. */
.preview {
  display: grid;
  place-items: center;
  height: 8.5rem;
  border-radius: 4px;
  background: repeating-conic-gradient(var(--p-surface-800) 0 25%, var(--p-surface-900) 0 50%) 0 0 / 0.75rem 0.75rem;
}

/* Twitch's own chat colours, the same in every theme. */
.chat {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.375rem 0.625rem;
  border-radius: 4px;
  font-size: 0.8125rem;
}

.chat.dark {
  background: #18181b;
  color: #efeff1;
  box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08);
}

.chat.dark b {
  color: #7dd3fc;
}

.chat.light {
  background: #fff;
  color: #0e0e10;
  box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.12);
}

.chat.light b {
  color: #0369a1;
}

.balance {
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.over {
  grid-column: 1 / -1;
  margin: 0;
  color: var(--p-red-400);
  font-weight: 600;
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

@media (max-width: 600px) {
  .results {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
