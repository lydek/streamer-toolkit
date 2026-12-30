<template>
  <!-- 樣式包: what is imported, and importing another. The import is faked: each pick finds the next sample, the last one broken. -->
  <AppDialog ref="el" class="sheet packs" aria-labelledby="tpl-packs-title">
    <div class="stack">
      <h2 id="tpl-packs-title">{{ t('templateEditor.packs.title') }}</h2>
      <ul v-if="imported.length" class="list">
        <li v-for="p in imported.map(packOf)" :key="p.id">
          <span class="what"><b>{{ p.name }}</b><small>{{ contents(p) }}</small></span>
          <Button icon="pi pi-trash" text severity="secondary" :aria-label="t('templateEditor.packs.remove', { name: p.name })" :title="t('templateEditor.packs.removeTip')" @click="remove(p)" />
        </li>
      </ul>
      <p v-else class="muted">{{ t('templateEditor.packs.none') }}</p>

      <Button ref="pickEl" :label="t('templateEditor.packs.pick')" icon="pi pi-folder-open" severity="secondary" @click="pick" />
      <p v-if="found" class="found" role="status">
        <i class="pi pi-file" aria-hidden="true"></i>
        <span class="what"><b>{{ found.name }}.zip</b><small>{{ contents(found) }}</small></span>
      </p>
      <div v-else-if="picked === BROKEN" class="banner error" role="alert">
        <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
        <span>{{ t('templateEditor.packs.refused') }}<br /><code>avatar.html</code> {{ t('templateEditor.packs.noSlot', { slot: '<slot>' }) }}<br /><code>stamps.html:4</code> {{ t('templateEditor.packs.script') }}</span>
      </div>
      <div class="sheet-actions">
        <Button :label="t('templateEditor.packs.close')" text autofocus @click="el?.close()" />
        <Button :label="t('templateEditor.packs.import')" :disabled="!found" @click="add" />
      </div>
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { successToast } from '../../../src/admin/toasts'
import { type Pack, imported, packOf } from './packs'
import { SAMPLE_PACKS } from './samplePacks'

const { t } = useI18n()
const toast = useToast()
const el = ref<InstanceType<typeof AppDialog>>()
const pickEl = ref<{ $el: HTMLElement }>()
defineExpose({
  open() {
    picked.value = ''
    el.value?.open()
  },
})

const BROKEN = 'broken'
const PICKS = [...SAMPLE_PACKS.map((p) => p.id), BROKEN]
let next = 0
const picked = ref('')
const found = computed(() => (picked.value && picked.value !== BROKEN ? packOf(picked.value) : undefined))
const pick = () => (picked.value = PICKS[next++ % PICKS.length]!)

const contents = (p: Pack) =>
  [...p.looks.map((l) => t(`templateEditor.parts.${l.for}`) + t('templateEditor.packs.named', { name: l.name })), ...p.effects.map((e) => t('templateEditor.packs.effect') + t('templateEditor.packs.named', { name: e.name }))].join('、')

function add() {
  const { id, name } = found.value!
  if (!imported.includes(id)) imported.push(id)
  // Nothing is left to import, so its button goes off: the focus moves on to the next pick.
  pickEl.value?.$el.focus()
  picked.value = ''
  toast.add(successToast(t('templateEditor.packs.imported', { name })))
}
function remove({ id, name }: Pack) {
  imported.splice(imported.indexOf(id), 1)
  toast.add(successToast(t('templateEditor.packs.removed', { name })))
}
</script>

<style scoped>
.packs {
  width: min(30rem, 100%);
}

.list {
  display: grid;
  gap: 0.5rem;
  width: 100%;
  margin: 0;
  padding: 0;
  list-style: none;
}

.list li,
.found {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  margin: 0;
}

.what {
  display: grid;
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

small,
.muted {
  margin: 0;
  color: var(--p-text-muted-color);
}

.sheet-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
}
</style>
