<template>
  <section class="stack" aria-labelledby="checkin-import">
    <h2 id="checkin-import">{{ t('checkin.import.heading') }}</h2>
    <FilePick
      ref="pick"
      input-id="checkin-import-file"
      :drop-text="t('checkin.import.drop')"
      :label="t('checkin.import.file')"
      icon="pi pi-file"
      accept=".json,application/json"
      :disabled="busy"
      @pick="choose"
    />
    <p v-if="error" role="alert">{{ error }}</p>
    <template v-if="preview">
      <p role="status">
        {{ t('checkin.import.summary', { added: preview.added, updated: preview.updated, skipped: preview.skipped.length }) }}
      </p>
      <ul v-if="preview.skipped.length" class="skipped">
        <li v-for="(s, i) in preview.skipped" :key="i">{{ t('app.labelled', { label: s.key, value: t(`checkin.import.reasons.${s.reason}`) }) }}</li>
      </ul>
      <Button :label="t('checkin.import.confirm')" icon="pi pi-upload" :disabled="busy" @click="apply" />
    </template>
  </section>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { onBeforeUnmount, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FilePick from './FilePick.vue'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { errorToast, successToast } from './toasts'
import { keepFocus } from './page'
import limits from '../api/limits.json'

// The file is only read here; its content is posted for a preview, then again to import it.
const { t } = useI18n()
const toast = useToast()
// A prop, not an emit: the dialog can be closed while the import runs, and Vue drops the emits of an unmounted component.
// `shown`: whether it is still open.
const props = defineProps<{ onImported: (shown: boolean) => unknown }>()
let shown = true
onBeforeUnmount(() => (shown = false))
const pick = ref<InstanceType<typeof FilePick>>()
const preview = shallowRef<Schemas['ImportSummary']>()
const error = ref('')
const busy = ref(false)
// The OpenAPI body is a free-form object; the Host checks every entry.
let content: Record<string, never> | undefined

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code) : String(e))

/** Shows why the file was refused (FilePick already cleared the choice, so the same file can be chosen again). */
function refuse(text: string) {
  error.value = text
  content = undefined
}

// Only the file chosen last is read and previewed: an earlier one's answer may come back after it.
let picks = 0
async function choose(files: File[]) {
  const mine = ++picks
  preview.value = undefined
  error.value = ''
  content = undefined
  const file = files[0]
  if (!file) return
  if (file.size > limits.checkin.importMaxBytes) return refuse(errorMessage('checkin.import_too_large'))
  let read: Record<string, never>
  try {
    read = JSON.parse(await file.text())
  } catch {
    if (mine === picks) refuse(t('errors.checkin.import_invalid'))
    return
  }
  if (mine !== picks) return
  content = read
  try {
    const summary = await api(client.POST('/api/admin/checkin/import/preview', { body: read }))
    if (mine === picks) preview.value = summary
  } catch (e) {
    if (mine === picks) refuse(message(e))
  }
}

async function apply() {
  if (!content) return
  busy.value = true
  try {
    const result = await api(client.POST('/api/admin/checkin/import', { body: content }))
    toast.add(successToast(t('checkin.import.done', { added: result.added, updated: result.updated })))
    preview.value = undefined
    content = undefined
    props.onImported(shown)
    // The confirm button is gone with the preview.
    void keepFocus(() => pick.value?.element())
  } catch (e) {
    if (shown) error.value = message(e)
    else toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.skipped {
  margin: 0;
  overflow-wrap: anywhere;
}

h2 {
  margin-bottom: 0;
}
</style>
