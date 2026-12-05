<template>
  <!-- 點歌規則: who can request, how often, how titles are matched, and what the chat bot replies
       (docs/modules/songs.md). Each change is saved at once and applies to requests from then on. -->
  <FullPage :status="t('songRules.summary')">
    <p v-if="!form">{{ t(loadFailed ? 'home.loadFailed' : 'app.loading') }}</p>
    <div v-else class="song-rules">
      <FormPanel>
        <FormRow :label="t('songRules.fuzzy')" label-id="sr-fuzzy" end>
          <ToggleSwitch v-model="form.rules.fuzzy" aria-labelledby="sr-fuzzy" @update:model-value="save" />
        </FormRow>
        <FormRow :label="t('songRules.perViewer')" input-id="sr-per-viewer">
          <span class="unit-field">
            <InputNumber
              v-model="form.rules.per_viewer"
              input-id="sr-per-viewer"
              :min="1"
              :max="20"
              :use-grouping="false"
              :allow-empty="false"
              @blur="save"
              @keydown.enter="save"
            />
            <span>{{ t('songRules.songs') }}</span>
          </span>
        </FormRow>
        <FormRow :label="t('songRules.sameSong')" input-id="sr-same">
          <span class="unit-field">
            <InputNumber
              v-model="form.rules.same_song_days"
              input-id="sr-same"
              :min="0"
              :max="365"
              :use-grouping="false"
              :allow-empty="false"
              @blur="save"
              @keydown.enter="save"
            />
            <span>{{ t('songRules.sameSongUnit') }}</span>
          </span>
        </FormRow>
        <FormRow :label="t('songRules.blocked')" input-id="sr-blocked" top>
          <div class="blocked">
            <ul v-if="form.rules.blocked.length" class="names">
              <li v-for="name in form.rules.blocked" :key="name">
                {{ name }}
                <Button icon="pi pi-times" text size="small" :aria-label="t('songRules.unblock', { name })" @click="unblock(name)" />
              </li>
            </ul>
            <form class="add-name" @submit.prevent="block">
              <InputText id="sr-blocked" v-model="name" :maxlength="25" :placeholder="t('songRules.blockPlaceholder')" autocomplete="off" />
              <Button :label="t('songRules.block')" icon="pi pi-plus" type="submit" severity="secondary" :disabled="!name.trim()" />
            </form>
          </div>
        </FormRow>
        <FormRow v-if="categories.length" :label="t('songRules.open')" label-id="sr-open">
          <div class="chips" role="group" aria-labelledby="sr-open">
            <Button
              v-for="c in categories"
              :key="c.id"
              :label="c.name"
              :icon="c.requestable ? 'pi pi-check' : undefined"
              size="small"
              :severity="c.requestable ? undefined : 'secondary'"
              :outlined="!c.requestable"
              :aria-pressed="c.requestable"
              :data-category="c.id"
              @click="toggleCategory(c)"
            />
          </div>
        </FormRow>
        <FormRow :label="t('songRules.randomCooldown')" input-id="sr-random">
          <span class="unit-field">
            <InputNumber input-id="sr-random" :model-value="7" disabled :use-grouping="false" />
            <span>{{ t('songRules.days') }}</span>
          </span>
        </FormRow>
        <FormRow :label="t('songRules.favorOld')" label-id="sr-old" end>
          <ToggleSwitch disabled aria-labelledby="sr-old" />
        </FormRow>
        <FormRow :label="t('songRules.hint')" label-id="sr-hint" end>
          <ToggleSwitch disabled aria-labelledby="sr-hint" />
          <template #hint>{{ t('songRules.hintPreview') }}</template>
        </FormRow>
      </FormPanel>

      <FormPanel :heading="t('songRules.replies')">
        <FormRow v-for="key in REPLIES" :key="key" :label="t(`songRules.reply.${key}`)" :input-id="`sr-reply-${key}`">
          <InputText
            :id="`sr-reply-${key}`"
            v-model="form.replies[key]"
            :maxlength="500"
            class="reply"
            autocomplete="off"
            @blur="save"
            @keydown.enter="save"
          />
        </FormRow>
        <template #foot>
          <p class="muted">{{ t('songRules.variables') }}</p>
        </template>
      </FormPanel>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'primevue/button'
import InputNumber from 'primevue/inputnumber'
import InputText from 'primevue/inputtext'
import ToggleSwitch from 'primevue/toggleswitch'
import { useToast } from 'primevue/usetoast'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'
import { errorToast } from './toasts'

type Body = Schemas['SongRulesBody']
type Category = Schemas['CategoryView']
const REPLIES = ['queued', 'review', 'not_found', 'several', 'not_open', 'already_queued', 'full', 'too_many', 'cooldown', 'blocked'] as const

const { t } = useI18n()
const toast = useToast()
const form = ref<Body>()
const loadFailed = ref(false)
const categories = shallowRef<Category[]>([])
const name = ref('')
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

async function load() {
  form.value = await api(client.GET('/api/admin/song-rules'))
}

// Saves run one at a time, each with the whole form as it is then.
let queue: Promise<unknown> = Promise.resolve()
function save() {
  queue = queue.then(async () => {
    if (!form.value) return
    try {
      const saved = await api(client.PUT('/api/admin/song-rules', { body: form.value }))
      // The Host trims and dedupes the names; the rest comes back as sent.
      form.value.rules.blocked = saved.rules.blocked
    } catch (e) {
      toast.add(errorToast(message(e)))
      await load().catch(() => {})
    }
  })
  return queue
}

function block() {
  const typed = name.value.trim()
  if (!typed || !form.value) return
  form.value.rules.blocked = [...form.value.rules.blocked, typed]
  name.value = ''
  void save()
}

function unblock(n: string) {
  if (!form.value) return
  form.value.rules.blocked = form.value.rules.blocked.filter((b) => b !== n)
  void save()
}

async function toggleCategory(c: Category) {
  try {
    await api(client.PUT('/api/admin/song-list/categories/{id}', { params: { path: { id: c.id } }, body: { name: c.name, requestable: !c.requestable } }))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
  categories.value = (await api(client.GET('/api/admin/song-list')).catch(() => ({ categories: categories.value }))).categories
}

load().catch((e: unknown) => {
  loadFailed.value = true
  toast.add(errorToast(message(e)))
})
api(client.GET('/api/admin/song-list')).then(
  (list) => (categories.value = list.categories),
  () => {},
)
</script>

<style scoped>
.song-rules {
  display: grid;
  gap: 1rem;
  max-width: 60rem;
}

.unit-field {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
}

.unit-field :deep(.p-inputnumber-input) {
  width: 5rem;
}

.blocked {
  display: grid;
  gap: 0.5rem;
}

.names {
  display: flex;
  flex-wrap: wrap;
  gap: 0.25rem 0.5rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.names li {
  display: inline-flex;
  align-items: center;
  padding-inline-start: 0.625rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 999px;
}

.add-name {
  display: flex;
  flex-direction: row;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.add-name .p-inputtext {
  flex: 1 1 12rem;
  min-width: 0;
}

.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
}

.reply {
  width: 100%;
}

.muted {
  margin: 0;
  color: var(--p-text-muted-color);
}
</style>
