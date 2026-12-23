<template>
  <!-- The credits overlay's backgrounds: one is picked at random for each play; none plays on a plain color. -->
  <div class="backgrounds">
    <ul v-if="list?.length" class="thumbs">
      <li v-for="b in list" :key="b.name">
        <img :src="b.url" alt="" />
        <DeleteButton :label="t('credits.removeBackground')" :disabled="deleting.has(b.name)" @delete="remove(b)" />
      </li>
    </ul>
    <p v-else-if="list" class="none">{{ t('credits.noBackgrounds') }}</p>
    <FilePick ref="pick" :label="t('credits.addBackgrounds')" icon="pi pi-image" :hint="t('credits.backgroundHint', { mb: mb(limits.credits.backgroundMaxBytes) })" :accept="IMAGE_ACCEPT" multiple @pick="add" />
    <p v-for="(f, i) in failed" :key="i" role="alert" class="failed">{{ f }}</p>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { IMAGE_ACCEPT } from './cardStyle'
import DeleteButton from './DeleteButton.vue'
import FilePick from './FilePick.vue'
import { keepFocus } from './page'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'

type Background = Schemas['CreditsBackground']

const { t } = useI18n()
/** Undefined until loaded. */
const list = shallowRef<Background[]>()
const failed = ref<string[]>([])
const pick = ref<InstanceType<typeof FilePick>>()
const reason = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code) : String(e))

async function load() {
  try {
    list.value = await api(client.GET('/api/admin/credits/backgrounds'))
  } catch (e) {
    failed.value = [reason(e)]
  }
}

/** Imports each file as-is (the Host checks its extension and content); each refused one says why. */
async function add(files: File[]) {
  failed.value = []
  for (const file of files) {
    try {
      if (file.size > limits.credits.backgroundMaxBytes) throw new ApiError('credits.image_too_large')
      const added = await api(
        client.POST('/api/admin/credits/backgrounds', {
          params: { query: { name: file.name } },
          // The body is the file itself, not JSON.
          body: file as unknown as string,
          bodySerializer: (b: unknown) => b as BodyInit,
          headers: { 'Content-Type': 'application/octet-stream' },
        }),
      )
      list.value = [...(list.value ?? []), added]
    } catch (e) {
      failed.value = [...failed.value, t('credits.importFailed', { file: file.name, reason: reason(e) })]
    }
  }
}

// Asked again while it is on its way, it would fail as already gone.
const deleting = reactive(new Set<string>())
async function remove(b: Background) {
  deleting.add(b.name)
  failed.value = []
  try {
    await api(client.DELETE('/api/admin/credits/backgrounds/{name}', { params: { path: { name: b.name } } }))
    list.value = list.value?.filter((x) => x.name !== b.name)
    await keepFocus(() => pick.value?.element())
  } catch (e) {
    failed.value = [reason(e)]
  } finally {
    deleting.delete(b.name)
  }
}

void load()
</script>

<style scoped>
.backgrounds {
  display: grid;
  gap: 0.75rem;
  margin-top: 0.75rem;
}

.thumbs {
  display: flex;
  flex-wrap: wrap;
  gap: 0.75rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.thumbs li {
  position: relative;
}

.thumbs img {
  display: block;
  width: 10rem;
  aspect-ratio: 16 / 9;
  border-radius: 0.5rem;
  object-fit: cover;
}

.thumbs .delete {
  position: absolute;
  inset-block-start: 0.25rem;
  inset-inline-end: 0.25rem;
}

.thumbs :deep(.p-button-text) {
  border-radius: 50%;
  background: var(--p-content-background);
}

.none,
.failed {
  margin: 0;
}

.none {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.failed {
  color: var(--p-red-400);
}
</style>
