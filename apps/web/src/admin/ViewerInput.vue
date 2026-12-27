<template>
  <!-- A viewer's name, picked from the viewers seen so far (the latest first) or typed as it is. Names are Twitch text:
       text interpolation only. `append-to="self"`: the list also opens above a modal dialog. -->
  <AutoComplete
    ref="box"
    v-model="model"
    v-filled
    :input-id="inputId"
    :placeholder="placeholder"
    :suggestions="names"
    append-to="self"
    complete-on-focus
    :show-empty-message="false"
    fluid
    :pt="{ pcInputText: { root: { maxlength: TYPED_MAX } } }"
    @complete="suggest($event.query)"
    @option-select="onPick"
    @focus="left = false"
    @blur="left = true"
    @show="listed = true"
    @hide="listed = false"
    @keydown.esc.capture="onEsc"
  >
    <template #option="{ option }">
      <span class="viewer">
        <span>{{ found.get(option)?.display_name ?? option }}</span>
        <span v-if="found.get(option) && found.get(option)!.display_name.toLowerCase() !== found.get(option)!.login" class="login">{{ found.get(option)!.login }}</span>
      </span>
    </template>
  </AutoComplete>
</template>

<script setup lang="ts">
import AutoComplete from 'openvue/autocomplete'
import { computed, nextTick, ref, shallowRef, useTemplateRef, watch } from 'vue'
import limits from '../api/limits.json'
import { type Schemas, api, client } from './api'
import { vFilled } from './validity'

/** `fill`: what picking a viewer writes, the account (which outlives a new display name) or the display name.
 * `without`: accounts and names left out, such as those already on the list. */
const props = withDefaults(defineProps<{ fill?: 'login' | 'display_name'; without?: string[]; inputId?: string; placeholder?: string }>(), { fill: 'login', without: () => [] })
const emit = defineEmits<{ pick: [] }>()
const model = defineModel<string>({ required: true })

/** An account with an @ before it. */
const TYPED_MAX = limits.twitch.loginMax + 1
const SHOWN = 8
/** The most the Host lists at once. */
const READ_MAX = 200
/** What picking writes, and whose it is. */
const found = shallowRef(new Map<string, Schemas['ViewerListItem']>())
// Computed, as OpenVue takes every new array for an answer.
const names = computed(() => [...found.value.keys()])
const box = useTemplateRef<unknown>('box')
/** Whether the list is open. */
const listed = ref(false)
let latest = 0
/** The field was left: an answer still on its way would open the list over what the viewer went on to. */
const left = ref(false)

const searched = (text: string) => text.trim().replace(/^@/, '')
// OpenVue asks 300 ms after the last key and the answer takes longer. Until then the list keeps only what still matches,
// so a quick ↓ and Enter never pick somebody else.
watch(model, (text) => {
  latest++
  // Emptied by the form around it (a name added with Enter), not by typing: the search still waiting is for that name.
  const input = (box.value as { $el?: HTMLElement } | null)?.$el?.querySelector('input')
  if (!text && input?.value) dropSearch()
  const typed = searched(text ?? '').toLowerCase()
  const still = [...found.value].filter(([, v]) => v.login.toLowerCase().includes(typed) || v.display_name.toLowerCase().includes(typed))
  if (still.length === found.value.size) return
  found.value = new Map(still)
  // Not in OpenVue's types; an empty list would stay open as an empty box.
  if (!still.length) (box.value as { hide?: () => void } | null)?.hide?.()
})

/** OpenVue takes every Esc, also with no list to close: that one is left to the dialog around it. */
function onEsc(event: KeyboardEvent) {
  if (!listed.value) event.stopPropagation()
}

/** Drops the search OpenVue still has waiting. */
function dropSearch() {
  // Not in OpenVue's types.
  clearTimeout((box.value as { searchTimeout?: number } | null)?.searchTimeout)
}

/** A search still waiting, or its answer, would open the list again after the pick. */
function onPick() {
  dropSearch()
  latest++
  void nextTick(() => emit('pick'))
}

/** Lists the viewers matching `query`; only the latest query's answer is shown. Without an answer there is nothing to
 * pick, and typing still works. */
async function suggest(query: string) {
  const n = ++latest
  const out = new Set(props.without.map((name) => name.toLowerCase()))
  const search = searched(query)
  const items = await api(client.GET('/api/admin/viewers', { params: { query: { search, limit: Math.min(SHOWN + out.size, READ_MAX) } } })).then(
    (list) => list.items,
    () => [],
  )
  if (n !== latest || left.value) return
  found.value = new Map(
    items
      .filter((v) => !out.has(v.login.toLowerCase()) && !out.has(v.display_name.toLowerCase()))
      .slice(0, SHOWN)
      .map((v) => [v[props.fill], v]),
  )
}
</script>

<style scoped>
.viewer {
  display: flex;
  flex-wrap: wrap;
  gap: 0 0.5rem;
}

.login {
  color: var(--p-text-muted-color);
}
</style>
