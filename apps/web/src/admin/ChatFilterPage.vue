<template>
  <!-- 聊天過濾: rules that delete messages (docs/modules/chat-filter.md). Timeouts, bans, the record of what was done,
       who is exempt and the AutoMod link are drawn but not built yet. -->
  <FullPage>
    <p v-if="loadFailed" role="alert">{{ loadFailed }}</p>
    <div v-else-if="s" class="chat-filter">
      <div class="split">
        <FormPanel :heading="t('chatFilter.rules')">
          <div v-for="r in RULES" :key="r" class="cf-row" :data-rule="r">
            <div class="cf-name">
              <label :for="`cf-${r}`">{{ t(`chatFilter.rule.${r}.name`) }}</label>
              <i18n-t :keypath="r === 'terms' ? 'chatFilter.termsCount' : `chatFilter.rule.${r}.hint`" tag="small" scope="global" class="limits">
                <template #n>{{ s.blocked_terms.length }}</template>
                <template v-for="limit in LIMITS[r]" :key="limit.key" #[limit.key]>
                  <InputNumber
                    :model-value="valueOf(r, limit.key)"
                    :min="limit.min"
                    :max="limit.max"
                    :max-fraction-digits="0"
                    :use-grouping="false"
                    :allow-empty="false"
                    input-class="num-input"
                    :aria-label="t(`chatFilter.limits.${r}.${limit.key}`)"
                    @update:model-value="setValue(r, limit.key, $event)"
                    @blur="save"
                    @keydown.enter="save"
                  />
                </template>
              </i18n-t>
            </div>
            <span class="action">
              <Select model-value="delete" :options="ACTIONS" :option-label="(a: string) => t(`chatFilter.actions.${a}`)" :aria-label="t('chatFilter.actionFor', { name: t(`chatFilter.rule.${r}.name`) })" disabled />
            </span>
            <ToggleSwitch v-model="s[r].enabled" :input-id="`cf-${r}`" :aria-label="t('chatFilter.enabled', { name: t(`chatFilter.rule.${r}.name`) })" @update:model-value="save" />
          </div>
          <div class="cf-row">
            <div class="cf-name">
              <span>{{ t('chatFilter.exempt') }}</span>
              <small>{{ t('chatFilter.exemptWho') }}</small>
            </div>
            <Button class="end" :label="t('chatFilter.change')" text size="small" disabled />
          </div>
          <div class="cf-row">
            <div class="cf-name">
              <span>{{ t('chatFilter.automod') }}</span>
              <small>{{ t('chatFilter.automodWhere') }}</small>
            </div>
            <Button class="end" :label="t('chatFilter.open')" icon="pi pi-external-link" text size="small" disabled />
          </div>
        </FormPanel>

        <div class="side">
          <section v-for="list in lists" :key="list.id" class="tbl-wrap" :aria-labelledby="`cf-${list.id}`">
            <h3 :id="`cf-${list.id}`" class="tbl-head">{{ t(`chatFilter.${list.id}`) }}</h3>
            <p v-if="s[list.field].length" class="chips">
              <span v-for="(item, i) in s[list.field]" :key="item" class="chip">
                {{ item }}
                <button type="button" :aria-label="t('chatFilter.removeItem', { item })" @click="remove(list, i, $event)">×</button>
              </span>
            </p>
            <p v-else class="empty-cell">{{ t(list.empty) }}</p>
            <form class="cf-add" @submit.prevent="add(list)">
              <InputText v-model="list.typed" :placeholder="t(list.hint)" :aria-label="t(list.label)" autocomplete="off" />
              <Button type="submit" :label="t('chatFilter.addUrlButton')" icon="pi pi-plus" severity="secondary" />
            </form>
            <p v-if="list.note" class="note below">{{ t(list.note) }}</p>
          </section>
        </div>
      </div>

      <section class="tbl-wrap unbuilt" aria-labelledby="cf-recent" aria-disabled="true">
        <h3 id="cf-recent" class="tbl-head">{{ t('chatFilter.recent') }}</h3>
        <div class="empty"><i class="pi pi-shield" aria-hidden="true"></i><b>{{ t('chatFilter.noRecent') }}</b></div>
      </section>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { nextTick, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { api, ApiError, client, type Schemas } from './api'
import { errorMessage } from '../i18n'
import FormPanel from './FormPanel.vue'
import FullPage from './FullPage.vue'
import { errorToast, infoToast, successToast } from './toasts'

type Settings = Schemas['ChatFilterSettings']

const RULES = ['terms', 'links', 'repeats', 'emotes', 'caps', 'chars'] as const
type Rule = (typeof RULES)[number]
const ACTIONS = ['delete', 'timeout', 'ban']
// The Host's own bounds (modules/chat_filter `check`).
const LIMITS: Record<Rule, { key: string; min: number; max: number }[]> = {
  terms: [],
  links: [],
  repeats: [
    { key: 'seconds', min: 1, max: 3600 },
    { key: 'times', min: 2, max: 100 },
  ],
  emotes: [{ key: 'count', min: 1, max: 500 }],
  caps: [{ key: 'count', min: 5, max: 500 }],
  chars: [{ key: 'count', min: 3, max: 500 }],
}

const { t } = useI18n()
const toast = useToast()
const s = ref<Settings>()
const loadFailed = ref('')
/** What the Host holds, to leave an untouched field alone. */
let kept = ''

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

function keep(next: Settings) {
  s.value = next
  kept = JSON.stringify(next)
}
const load = async () => keep(await api(client.GET('/api/admin/chat-filter')))

/** Writes go one at a time, so an older answer never lands on a newer change. */
let writing: Promise<unknown> = Promise.resolve()

/** Saves the draft with `change` on top; a refusal says why and shows what is saved again. */
function put(change: (now: Settings) => Partial<Settings> = () => ({})): Promise<boolean> {
  const done = writing.then(async () => {
    const changed = change(s.value!)
    const sent = JSON.stringify(s.value)
    const fields = Object.keys(changed) as (keyof Settings)[]
    if (!fields.length && sent === kept) return true
    try {
      const next = await api(client.PUT('/api/admin/chat-filter', { body: { ...(JSON.parse(sent) as Settings), ...changed } }))
      if (JSON.stringify(s.value) === sent) keep(next)
      else {
        // Edited while this was on its way: the draft stays, and its own write follows.
        Object.assign(s.value!, Object.fromEntries(fields.map((f) => [f, next[f]])))
        kept = JSON.stringify(next)
      }
      return true
    } catch (e) {
      toast.add(errorToast(message(e)))
      await load().catch(() => {})
      return false
    }
  })
  writing = done
  return done
}

async function save() {
  // A number field settles its value just after it says it was left.
  await nextTick()
  if (s.value) await put()
}

const valueOf = (r: Rule, key: string) => (s.value![r] as unknown as Record<string, number>)[key]
function setValue(r: Rule, key: string, value: number | null) {
  if (value !== null) (s.value![r] as unknown as Record<string, number>)[key] = value
}

// 封鎖字詞 and 允許的網址: removable tags with a box under them.
const lists = reactive([
  { id: 'terms', field: 'blocked_terms' as const, typed: '', empty: 'chatFilter.noTerms', hint: 'chatFilter.termHint', label: 'chatFilter.addTerm', note: '', added: 'chatFilter.termAdded', removed: 'chatFilter.termRemoved' },
  { id: 'urls', field: 'allowed_urls' as const, typed: '', empty: 'chatFilter.noUrls', hint: 'chatFilter.urlHint', label: 'chatFilter.addUrl', note: 'chatFilter.urlNote', added: 'chatFilter.urlAdded', removed: 'chatFilter.urlRemoved' },
])
type List = (typeof lists)[number]

async function add(to: List) {
  const item = to.typed.trim()
  if (!item || !s.value) return
  let before = 0
  const append = (now: Settings) => {
    before = now[to.field].length
    return { [to.field]: [...now[to.field], item] }
  }
  if (!(await put(append))) return
  if (to.typed.trim() === item) to.typed = ''
  // The Host keeps one of each.
  const added = s.value[to.field].length > before
  toast.add(added ? successToast(t(to.added, { item: s.value[to.field].at(-1) })) : infoToast(t('chatFilter.listed', { item })))
}

// Focus goes to the tag that took its place, else to the card's input.
async function remove(from: List, i: number, event: Event) {
  const card = (event.target as HTMLElement).closest('section')!
  const item = s.value![from.field][i]
  if (!(await put((now) => ({ [from.field]: now[from.field].filter((x) => x !== item) })))) return
  toast.add(infoToast(t(from.removed, { item })))
  await nextTick()
  ;(card.querySelectorAll<HTMLElement>('.chip button')[i] ?? card.querySelector('input'))?.focus()
}

load().catch((e: unknown) => (loadFailed.value = message(e)))
</script>

<style scoped>
.chat-filter {
  display: grid;
  gap: 1rem;
  max-width: 90rem;
}

.chat-filter small,
.note {
  color: var(--p-text-muted-color);
}

.chat-filter .tbl-wrap {
  margin-top: 0;
}

.unbuilt {
  opacity: 0.55;
}

.split {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(18rem, 24rem);
  gap: 1rem;
  align-items: start;
}

@container view (max-width: 64rem) {
  .split {
    grid-template-columns: minmax(0, 1fr);
  }
}

.side {
  display: grid;
  gap: 1rem;
  min-width: 0;
}

/* Name over its explanation on the left, the action and switch on the right. */
.cf-row {
  display: grid;
  grid-template-columns: minmax(12rem, 1fr) auto auto;
  align-items: center;
  gap: 0.5rem 1rem;
  padding: 0.75rem 0;
  border-bottom: 1px solid var(--p-content-border-color);
}

.cf-name {
  display: grid;
  gap: 0.25rem;
  min-width: 0;
}

.cf-name label,
.cf-name > span {
  font-weight: 600;
}

.cf-row > .end {
  grid-column: 2 / -1;
  justify-self: end;
  align-self: end;
}

.action > .p-select {
  width: 11rem;
}

/* Narrow: the switch stays beside the name, the action goes under both. */
@container view (max-width: 45rem) {
  .cf-row > .action {
    grid-row: 2;
    grid-column: 1 / -1;
  }

  .cf-row > :deep(.p-toggleswitch) {
    grid-row: 1;
    grid-column: 3;
  }
}

.limits {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
}

.chat-filter :deep(.num-input) {
  width: 4rem;
}

.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
  max-width: none;
  margin: 0;
  padding: 0.75rem 1.25rem 0;
}

.cf-add {
  display: flex;
  flex-direction: row;
  gap: 0.5rem;
  padding: 0.75rem 1.25rem 1rem;
}

.cf-add .p-inputtext {
  flex: 1;
  min-width: 0;
}

.note {
  margin: 0;
  font-size: 0.875rem;
}

.note.below {
  padding: 0 1.25rem 1rem;
}

.chip {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0.125rem 0.375rem 0.125rem 0.625rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.875rem;
  overflow-wrap: anywhere;
}

.chip button {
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
</style>
