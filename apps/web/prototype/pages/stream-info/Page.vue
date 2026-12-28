<template>
  <!-- 直播資訊: the title, category, tags and language viewers see on Twitch, read from it and written back. -->
  <FullPage>
    <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="reload" />
    <!-- What is on Twitch now and the templates per mode are not set at once: one at a time, the tab naming each. -->
    <Tabs v-model:value="section" class="page-sections">
      <TabList>
        <Tab value="now">{{ t('streamInfo.now') }}</Tab>
        <Tab value="templates">{{ t('streamInfo.templates.heading') }}</Tab>
      </TabList>
      <TabPanels>
    <TabPanel value="now">
    <div class="stream-info">
      <FormPanel data-fields>
        <template v-if="synced" #head>
          <div class="panel-state"><span class="synced"><span class="dot" aria-hidden="true"></span>{{ t('streamInfo.synced') }}</span></div>
        </template>
        <FormRow :label="t('streamInfo.title')" input-id="si-title">
          <InputText id="si-title" v-model="title" v-filled aria-describedby="si-title-hint" class="long" :maxlength="limits.streamInfo.titleMax" :disabled="!loaded" />
          <template #hint><span id="si-title-hint">{{ [...title].length }} / {{ limits.streamInfo.titleMax }}</span></template>
        </FormRow>
        <FormRow :label="t('streamInfo.category')" input-id="si-category">
          <!-- Where the category's box art goes. -->
          <span class="cat-pick">
          <span class="cat-art" aria-hidden="true"></span>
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
          </span>
        </FormRow>
        <FormRow :label="t('streamInfo.tags')" input-id="si-tags">
          <div class="tags">
            <span v-for="tag in tags" :key="tag" class="tag" tabindex="-1">
              {{ tag }}
              <button type="button" :aria-label="t('streamInfo.removeTag', { tag })" @click="secondPress($event) || removeTag($event, tag)">×</button>
            </span>
            <InputText
              id="si-tags"
              :aria-label="t('streamInfo.addTagLabel')"
              :aria-describedby="tags.length >= limits.streamInfo.tagsMax ? 'si-tags-hint' : undefined"
              v-model="newTag"
              :placeholder="t('streamInfo.addTag', { max: limits.streamInfo.tagsMax })"
              :maxlength="limits.streamInfo.tagMax"
              :disabled="!loaded || tags.length >= limits.streamInfo.tagsMax"
              @keydown.enter.prevent="addTag"
            />
          </div>
          <!-- The box greys out at the limit: the hint says why, only then (the placeholder already names the limit). -->
          <template v-if="tags.length >= limits.streamInfo.tagsMax" #hint><span id="si-tags-hint">{{ t('streamInfo.tagsHint', { max: limits.streamInfo.tagsMax, tagMax: limits.streamInfo.tagMax }) }}</span></template>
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
          <Button ref="updateButton" :label="t('streamInfo.update')" :disabled="!loaded || busy" @click="filled($event) && save()" />
        </template>
      </FormPanel>
    </div>
    </TabPanel>
    <TabPanel value="templates">
    <div class="stream-info">
      <section class="tbl-wrap" aria-labelledby="si-templates">
        <h3 id="si-templates" class="sr-only">{{ t('streamInfo.templates.heading') }}</h3>
        <table class="table fixed-cols">
          <thead>
            <tr>
              <th scope="col" class="w-mode">{{ t('streamInfo.templates.mode') }}</th>
              <th scope="col">{{ t('streamInfo.title') }}</th>
              <th scope="col" class="w-cat">{{ t('streamInfo.category') }}</th>
              <th scope="col" class="num w-apply">{{ t('streamInfo.templates.apply') }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="m in modes" :key="m.name">
              <th scope="row" :data-label="t('streamInfo.templates.mode')"><i :class="m.icon" aria-hidden="true"></i> {{ m.name }}</th>
              <td :data-label="t('streamInfo.title')" class="note">{{ m.title || t('streamInfo.templates.keep') }}</td>
              <td :data-label="t('streamInfo.category')" :class="{ keep: !m.category }">{{ m.category || t('streamInfo.templates.keep') }}</td>
              <td :data-label="t('streamInfo.templates.apply')" class="num">
                <ToggleSwitch v-model="m.on" :aria-label="t('streamInfo.templates.applyFor', { mode: m.name })" />
              </td>
            </tr>
          </tbody>
        </table>
        <div class="tbl-foot"><span class="note">{{ t('streamInfo.scope') }}</span></div>
      </section>
    </div>
    </TabPanel>
      </TabPanels>
    </Tabs>
  </FullPage>
</template>

<script setup lang="ts">
import AutoComplete from 'openvue/autocomplete'
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import Tab from 'openvue/tab'
import TabList from 'openvue/tablist'
import TabPanel from 'openvue/tabpanel'
import TabPanels from 'openvue/tabpanels'
import Tabs from 'openvue/tabs'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import limits from '../../../src/api/limits.json'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import { servicesDown } from '../../../src/admin/status'
import { keepFocus, nextRow, secondPress } from '../../../src/admin/page'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { useReloadOnTwitchReady } from '../../../src/admin/useReloadOnTwitchReady'
import { filled, vFilled } from '../../../src/admin/validity'
import { grow, line, name } from '../../many'

const LANGUAGES = ['zh', 'en', 'ja', 'ko']

// Per-mode templates have no contract yet: the old prototype's demo rows, memory only.
const modes = reactive(grow([
  { name: '唱歌', icon: 'pi pi-microphone', title: '【唱歌】週二點歌夜 🎤 !點歌 開放中', category: 'Music', on: true },
  { name: '聊天', icon: 'pi pi-comments', title: '【雜談】今天聊什麼', category: 'Just Chatting', on: true },
  { name: '休息', icon: 'pi pi-moon', title: '', category: '', on: false },
], 8, (i) => ({ name: name(i), icon: 'pi pi-comments', title: line(i), category: 'Just Chatting', on: true })))

const { t, te } = useI18n()
const section = ref<string | number>('now')
const toast = useToast()
const loaded = ref(false)
const updateButton = ref<{ $el: HTMLElement }>()
const busy = ref(false)
const title = ref('')
// While typing, the box holds the text; only a category picked from the list is saved.
const category = ref<Schemas['Category'] | string | null>(null)
const categories = ref<Schemas['Category'][]>([])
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

/** Adds the typed tag; false (and says why) when Twitch would not take it, so the box keeps it to be corrected. */
function addTag() {
  const tag = newTag.value.trim()
  if (/\s/.test(tag)) {
    toast.add(errorToast(t('streamInfo.tagSpace')))
    return false
  }
  if (tag && !tags.value.includes(tag) && tags.value.length < limits.streamInfo.tagsMax) tags.value = [...tags.value, tag]
  newTag.value = ''
  return true
}

/** The × pressed goes with its tag: focus moves to the next tag, not its ×, else to the box. */
async function removeTag(e: Event, tag: string) {
  const next = nextRow('.tags .tag', (e.currentTarget as HTMLElement).closest('.tag'))
  tags.value = tags.value.filter((x) => x !== tag)
  await keepFocus(() => next() ?? document.getElementById('si-tags'))
}

/** Moves focus to `target` when the control that had it is gone or disabled. */
async function refocus(target: () => HTMLElement | null | undefined) {
  await nextTick()
  const a = document.activeElement as HTMLButtonElement | null
  if (!a || a === document.body || a.disabled || !a.isConnected) target()?.focus()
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
  if (!addTag()) return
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
  // The button was disabled while saving, which drops the focus.
  await refocus(() => updateButton.value?.$el)
}

const { failed: loadFailed, invalidate: infoWritten, reload } = useReloadOnTwitchReady(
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
.cat-pick {
  display: flex;
  align-items: center;
  gap: 0.625rem;
}

.cat-art {
  flex: none;
  width: 2.25rem;
  height: 3rem;
  border-radius: 4px;
  background: linear-gradient(160deg, #3a2f5a, #5a2f45);
}

.w-mode {
  width: 9rem;
}

.w-cat {
  width: 12rem;
}

.w-apply {
  width: 8rem;
}

.stream-info {
  display: grid;
  gap: 1rem;
}

.panel-state {
  display: flex;
  justify-content: flex-end;
  padding: 0.75rem 1rem 0;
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

.cat-pick .long {
  min-width: 0;
}

.long :deep(.p-autocomplete-input) {
  width: 100%;
}

.table .num {
  text-align: right;
}

.tags {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
}

/* The box takes its own line under the tags, as the old prototype's. */
.tags > .p-inputtext {
  flex: 0 1 100%;
  min-width: 0;
  max-width: min(20rem, 100%);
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
  padding: 0.125rem 0.375rem 0.125rem 0.625rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.875rem;
}

.tag button {
  min-width: 1.5rem;
  min-height: 1.5rem;
  margin: -0.125rem -0.25rem -0.125rem 0;
  padding: 0;
  border: 0;
  background: none;
  color: var(--p-surface-400);
  font: inherit;
  cursor: pointer;
}

@media (pointer: coarse) {
  .tag button {
    min-width: 2.75rem;
    min-height: 2.75rem;
  }
}

.keep {
  color: var(--p-text-muted-color);
}

/* As the old prototype: the panel's notes sit beside its heading on phones, and the rows stack at 900px. */
@media (max-width: 600px) {
  .stream-info :deep(.panel-top) {
    justify-content: flex-start;
    gap: 0.875rem;
  }
}

@media (max-width: 900px) {
  .stream-info :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }

  /* Its place beside the label would make a second column again. */
  .stream-info :deep(.form-row:not(.end) .hint) {
    grid-column: 1;
  }
}

@container view (max-width: 45rem) {
  th[data-label]::before {
    content: attr(data-label);
    display: block;
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
    font-weight: 400;
  }
}
</style>
