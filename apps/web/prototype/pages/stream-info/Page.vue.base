<template>
  <!-- 直播資訊: the title, category, tags and language viewers see on Twitch, read from it and written back. -->
  <FullPage :status="categoryName ? t('streamInfo.status', { category: categoryName }) : undefined">
    <div class="stream-info">
      <p v-if="loadFailed" role="alert">{{ loadFailed }}</p>
      <FormPanel :heading="t('streamInfo.now')" data-fields>
        <template #aside>
          <span v-if="synced" class="synced"><span class="dot" aria-hidden="true"></span>{{ t('streamInfo.synced') }}</span>
        </template>
        <FormRow :label="t('streamInfo.title')" input-id="si-title">
          <InputText id="si-title" v-model="title" v-filled aria-describedby="si-title-hint" class="wide" :maxlength="limits.streamInfo.titleMax" :disabled="!loaded" />
          <template #hint><span id="si-title-hint">{{ [...title].length }} / {{ limits.streamInfo.titleMax }}</span></template>
        </FormRow>
        <FormRow :label="t('streamInfo.category')" input-id="si-category">
          <AutoComplete
            v-model="category"
            input-id="si-category"
            class="long"
            :suggestions="categories"
            option-label="name"
            :disabled="!loaded"
            :placeholder="t('streamInfo.categoryHint')"
            @complete="search($event.query)"
          />
        </FormRow>
        <FormRow :label="t('streamInfo.tags')" input-id="si-tags" top>
          <div class="tags">
            <span v-for="tag in tags" :key="tag" class="tag" tabindex="-1">
              {{ tag }}
              <button type="button" :aria-label="t('streamInfo.removeTag', { tag })" @click="secondPress($event) || removeTag($event, tag)">×</button>
            </span>
            <InputText
              id="si-tags"
              aria-describedby="si-tags-hint"
              v-model="newTag"
              :placeholder="t('streamInfo.addTag')"
              :maxlength="limits.streamInfo.tagMax"
              :disabled="!loaded || tags.length >= limits.streamInfo.tagsMax"
              @keydown.enter.prevent="addTag"
            />
          </div>
          <template #hint><span id="si-tags-hint">{{ t('streamInfo.tagsHint', { max: limits.streamInfo.tagsMax, tagMax: limits.streamInfo.tagMax }) }}</span></template>
        </FormRow>
        <FormRow :label="t('streamInfo.language')" input-id="si-language">
          <Select
            v-model="language"
            input-id="si-language" :aria-label="t('streamInfo.language')"
            :options="languages"
            option-label="label"
            option-value="value"
            :disabled="!loaded"
          />
        </FormRow>
        <template #foot>
          <Button :label="t('streamInfo.update')" :disabled="!loaded || busy" @click="filled($event) && save()" />
        </template>
      </FormPanel>

      <section class="tbl-wrap" aria-labelledby="si-templates">
        <h3 id="si-templates" class="tbl-head">{{ t('streamInfo.templates.heading') }}</h3>
        <div class="empty"><i class="pi pi-bookmark" aria-hidden="true"></i><b>{{ t('streamInfo.templates.empty') }}</b></div>
        <div class="tbl-foot"><span class="note">{{ t('streamInfo.scope') }}</span></div>
      </section>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import AutoComplete from 'openvue/autocomplete'
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import limits from '../api/limits.json'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'
import { keepFocus, nextRow, secondPress } from './page'
import { servicesDown } from './status'
import { errorToast, successToast } from './toasts'
import { useReloadOnTwitchReady } from './useReloadOnTwitchReady'
import { filled, vFilled } from './validity'

const LANGUAGES = ['zh', 'en', 'ja', 'ko']

const { t, te } = useI18n()
const toast = useToast()
const loaded = ref(false)
const busy = ref(false)
const title = ref('')
// While typing, the box holds the text; only a category picked from the list is saved.
const category = ref<Schemas['Category'] | string | null>(null)
const categories = ref<Schemas['Category'][]>([])
const categoryName = computed(() => (typeof category.value === 'string' ? category.value : category.value?.name) || undefined)
const tags = ref<string[]>([])
const newTag = ref('')
const language = ref('zh')
// The channel's own language stays a choice even when it is not one of the usual ones.
const languages = computed(() =>
  [...new Set([...LANGUAGES, language.value])].map((value) => ({
    value,
    label: te(`streamInfo.languages.${value}`) ? t(`streamInfo.languages.${value}`) : value,
  })),
)

// What the form holds, to tell whether it still matches what Twitch last gave or took.
const form = computed(() => {
  const picked = category.value
  return JSON.stringify([
    // Trimmed as `save` sends it.
    title.value.trim(),
    typeof picked === 'string' ? picked && ['typed', picked] : (picked?.id ?? ''),
    tags.value,
    newTag.value.trim(),
    language.value,
  ])
})
const onTwitch = ref('')
const synced = computed(() => !servicesDown.twitch && form.value === onTwitch.value)

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

function addTag() {
  const tag = newTag.value.trim()
  if (tag && !tags.value.includes(tag) && tags.value.length < limits.streamInfo.tagsMax) tags.value = [...tags.value, tag]
  newTag.value = ''
}

/** The × pressed goes with its tag: focus moves to the next tag, not its ×, else to the box. */
async function removeTag(e: Event, tag: string) {
  const next = nextRow('.tags .tag', (e.currentTarget as HTMLElement).closest('.tag'))
  tags.value = tags.value.filter((x) => x !== tag)
  await keepFocus(() => next() ?? document.getElementById('si-tags'))
}

// Answers can come back out of order; only the latest search fills the list.
let searchSeq = 0
async function search(query: string) {
  const seq = ++searchSeq
  try {
    const found = await api(client.GET('/api/admin/stream-info/categories', { params: { query: { query } } }))
    if (seq === searchSeq) categories.value = found
  } catch {
    if (seq === searchSeq) categories.value = []
  }
}

async function save() {
  // A tag typed but not yet added with Enter is still meant to be saved.
  addTag()
  const picked = category.value
  if (typeof picked === 'string' && picked.trim()) {
    toast.add(errorToast(t('streamInfo.pickCategory')))
    return
  }
  busy.value = true
  const sent = form.value
  try {
    await api(
      client.PUT('/api/admin/stream-info', {
        body: {
          title: title.value.trim(),
          category_id: typeof picked === 'object' && picked ? picked.id : '',
          tags: tags.value,
          language: language.value,
        },
      }),
    )
    infoWritten()
    onTwitch.value = sent
    toast.add(successToast(t('streamInfo.updated')))
  } catch (e) {
    toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
}

const { failed: loadFailed, invalidate: infoWritten } = useReloadOnTwitchReady(
  () => api(client.GET('/api/admin/stream-info')),
  (info) => {
    // A reread never replaces what has been typed but not saved.
    if (loaded.value && form.value !== onTwitch.value) return
    title.value = info.title
    category.value = info.category ?? null
    tags.value = info.tags
    language.value = info.language || 'zh'
    onTwitch.value = form.value
    loaded.value = true
  },
)
</script>

<style scoped>
.stream-info {
  display: grid;
  gap: 1rem;
  max-width: 60rem;
}

.synced {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  color: var(--p-surface-400);
  font-size: 0.875rem;
}

.dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  background: var(--p-green-400);
}

.long {
  width: 20rem;
  max-width: 100%;
}

.tags {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
}

.tags > .p-inputtext {
  min-width: 0;
  max-width: 100%;
}

/* The note names a Twitch scope, one long word. */
.tbl-foot .note {
  min-width: 0;
  overflow-wrap: anywhere;
}

.tag {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0.125rem 0.25rem 0.125rem 0.625rem;
  border-radius: 999px;
  background: var(--p-surface-800);
}

.tag button {
  border: 0;
  background: none;
  color: inherit;
  cursor: pointer;
}
</style>
