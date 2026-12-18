<template>
  <!-- Ctrl+K: type part of a page's name, Enter opens it (prototype). -->
  <dialog ref="dlg" class="palette" :aria-label="t('nav.search')" @close="onClose" @click="onBackdrop">
    <input
      ref="input"
      v-model="query"
      type="search"
      role="combobox"
      class="palette-input"
      :placeholder="t('nav.search')"
      :aria-label="t('nav.search')"
      aria-controls="palette-list"
      aria-autocomplete="list"
      :aria-expanded="true"
      :aria-activedescendant="found.length ? `palette-${active}` : undefined"
      autocomplete="off"
      @keydown="onKey"
    />
    <ul v-if="found.length" id="palette-list" ref="list" class="palette-list" role="listbox" :aria-label="t('nav.search')">
      <li
        v-for="(e, i) in found"
        :id="`palette-${i}`"
        :key="e.path"
        role="option"
        :aria-selected="i === active"
        :class="{ active: i === active }"
        @click="open(e)"
        @mousemove="active = i"
      >
        <i :class="e.icon" aria-hidden="true"></i><span class="name">{{ e.label }}</span><span v-if="e.crumb" class="crumb">{{ e.crumb }}</span>
      </li>
    </ul>
    <p v-else class="palette-none" role="status">{{ t('shownList.none') }}</p>
  </dialog>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { GROUPS, isGrey } from '../../../src/admin/tabs'

const props = defineProps<{ hidden: Set<string> }>()
const { t } = useI18n()
const router = useRouter()

const dlg = ref<HTMLDialogElement>()
const input = ref<HTMLInputElement>()
const list = ref<HTMLElement>()
const query = ref('')
const active = ref(0)
let opener: Element | null = null

interface Entry {
  path: string
  label: string
  icon: string
  crumb: string
  text: string
}
const entries = computed<Entry[]>(() => {
  const all = GROUPS.flatMap((g) =>
    g.pages
      .filter((p) => !isGrey(p) && !props.hidden.has(p.path))
      .map((p) => {
        const cat = g.categories?.find((c) => c.pages.includes(p))
        const label = t(p.label)
        const crumb = [t(`nav.groups.${g.id}`), cat ? t(`nav.categories.${cat.id}`) : ''].filter(Boolean).join(' › ')
        return { path: p.path, label, icon: p.icon ?? p.soon?.icon ?? g.icon, crumb: p.path === '/' ? '' : crumb, text: `${label} ${crumb}`.toLowerCase() }
      }),
  )
  return [...all, { path: '/settings', label: t('settings.title'), icon: 'pi pi-cog', crumb: '', text: t('settings.title').toLowerCase() }]
})
// Every word typed must appear in the page's name or where it sits; names first.
const found = computed(() => {
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean)
  const hits = entries.value.filter((e) => words.every((w) => e.text.includes(w)))
  return words.length ? [...hits.filter((e) => e.label.toLowerCase().includes(words[0])), ...hits.filter((e) => !e.label.toLowerCase().includes(words[0]))] : hits
})
watch(found, () => (active.value = 0))

function openPalette() {
  if (dlg.value?.open) return
  opener = document.activeElement
  query.value = ''
  active.value = 0
  dlg.value?.showModal()
  void nextTick(() => input.value?.focus())
}
function toggle() {
  if (dlg.value?.open) dlg.value.close()
  else openPalette()
}
function onClose() {
  if (opener instanceof HTMLElement && document.contains(opener)) opener.focus()
}
// A click on the backdrop (the dialog element itself) closes.
function onBackdrop(e: MouseEvent) {
  if (e.target === dlg.value) dlg.value?.close()
}
function open(e: Entry) {
  dlg.value?.close()
  void router.push(e.path)
}
function onKey(e: KeyboardEvent) {
  const n = found.value.length
  // One Esc closes; the search field would take the first one to clear its text.
  if (e.key === 'Escape') {
    e.preventDefault()
    dlg.value?.close()
  } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault()
    if (!n) return
    active.value = (active.value + (e.key === 'ArrowDown' ? 1 : -1) + n) % n
    void nextTick(() => document.getElementById(`palette-${active.value}`)?.scrollIntoView({ block: 'nearest' }))
  } else if (e.key === 'Enter' && n) {
    e.preventDefault()
    open(found.value[active.value])
  }
}

defineExpose({ open: openPalette, toggle })
</script>

<style scoped>
.palette {
  box-sizing: border-box;
  width: min(32rem, calc(100vw - 2rem));
  margin: 12vh auto 0;
  padding: 0.5rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 10px;
  background: var(--p-surface-900);
  color: var(--p-text-color);
  box-shadow: 0 1rem 3rem rgb(0 0 0 / calc(0.5 * var(--tk-shadow-scale, 1)));
}

.palette::backdrop {
  background: rgb(0 0 0 / 0.45);
}

.palette-input {
  box-sizing: border-box;
  width: 100%;
  padding: 0.625rem 0.75rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 6px;
  background: var(--p-surface-950);
  color: inherit;
  font: inherit;
}

.palette-input:focus-visible {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 1px;
}

.palette-list {
  max-height: min(24rem, 60vh);
  margin: 0.5rem 0 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.palette-list li {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  padding: 0.5rem 0.625rem;
  border-radius: 6px;
  cursor: pointer;
}

.palette-list li.active {
  background: var(--p-surface-800);
}

.palette-list i {
  flex: none;
  width: 1.125rem;
  color: var(--p-text-muted-color);
  text-align: center;
}

.crumb {
  margin-left: auto;
  padding-left: 1rem;
  overflow: hidden;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.palette-none {
  margin: 0.75rem 0.5rem 0.25rem;
  color: var(--p-text-muted-color);
}
</style>
