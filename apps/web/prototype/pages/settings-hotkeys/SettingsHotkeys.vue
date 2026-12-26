<template>
  <!-- 設定 › 快速鍵: global shortcuts that work in other windows too. Drawn ahead of its backend. -->
  <FormPanel :heading="t('hotkeys.list')">
    <template #aside>
      <Button ref="addButton" :label="t('hotkeys.add')" icon="pi pi-plus" @click="found?.reveal(), add()" />
    </template>
    <FormRow :label="profiles.list.length > 1 ? `${t('hotkeys.global')} · ${profiles.active}` : t('hotkeys.global')" label-id="hk-global" end>
      <ToggleSwitch v-model="hotkeysOn" :aria-label="t('hotkeys.toggle')" />
      <template #hint>{{ t('hotkeys.globalHint') }}</template>
    </FormRow>
    <ShownList skip ref="found" v-slot="{ items }" :items="hotkeys" :label="t('shownList.search.hotkeys')" :text="(k) => hotkeyLabel(t, k)">
    <ul class="keys" :class="{ off: !hotkeysOn }" :aria-label="t('hotkeys.list')">
      <li v-for="(k, i) in items" :key="k.combo">
        <span class="what">
          {{ hotkeyLabel(t, k) }}
          <button v-if="featureOff(k)" type="button" class="tag-pill link" :aria-label="t('hotkeys.featureOffLabel', { name: hotkeyLabel(t, k) })" @click="goFeature(k)">
            {{ t('hotkeys.featureOff') }}
          </button>
          <span v-else-if="k.taken" class="tag-pill">{{ t('hotkeys.takenElsewhere') }}</span>
          <small v-if="k.failed">
            {{ t('hotkeys.lastFailed') }}
            <RouterLink to="/settings/connections#obs">{{ t('hotkeys.toConnections') }}</RouterLink>
          </small>
        </span>
        <KeyCombo :combo="k.combo" />
        <span class="acts">
          <Button class="change" :label="t('hotkeys.change')" text size="small" :data-hk-edit="hotkeys.indexOf(k)" :aria-label="t('hotkeys.changeLabel', { name: hotkeyLabel(t, k) })" @click="change(k)" />
          <DeleteButton
            :class="{ gone: k.action === 'unlock' }"
            :disabled="k.action === 'unlock'"
            :aria-hidden="k.action === 'unlock' || undefined"
            :label="t('hotkeys.deleteLabel', { name: hotkeyLabel(t, k) })"
            @delete="remove(k, i)"
          />
        </span>
      </li>
    </ul>
    </ShownList>
  </FormPanel>
  <HotkeyDialog v-model:visible="visible" :entry="editing" @saved="focusRow" />
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { nextTick, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from '../../../src/admin/ShownList.vue'
import { useRouter } from 'vue-router'
import DeleteButton from '../../../src/admin/DeleteButton.vue'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import { profiles } from '../shell/profiles'
import { FEATURES, useModules } from '../../../src/admin/features'
import { infoToast, successToast } from '../../../src/admin/toasts'
import HotkeyDialog from './HotkeyDialog.vue'
import KeyCombo from './KeyCombo.vue'
import { ACTIONS, type Hotkey, hotkeyLabel, hotkeys, hotkeysOn, moduleOf } from './hotkeys'

// What the app's settings page passes; the demo shortcuts here need none of it.
defineProps<{ shown?: boolean; loadText?: string; scenes?: string[] }>()
const { t } = useI18n()
const found = useTemplateRef<{ reveal: (match?: (k: Hotkey) => boolean) => void }>('found')
const toast = useToast()
const router = useRouter()
const { modules } = useModules()
const visible = ref(false)
const editing = ref<Hotkey>()
const addButton = ref<{ $el: HTMLElement }>()

const off = (module: string) => modules.value?.find((m) => m.id === module)?.enabled === false
const featureOff = (k: Hotkey) => off(moduleOf(k) ?? '')
const goFeature = (k: Hotkey) => router.push({ path: '/settings/features', hash: `#feat-${FEATURES.find((f) => f.module === moduleOf(k))?.id}` })

function change(k: Hotkey) {
  editing.value = k
  visible.value = true
}
function add() {
  if (Object.values(ACTIONS).every((a) => off(a.module))) {
    toast.add(infoToast(t('hotkeys.noFeature')))
    return
  }
  editing.value = undefined
  visible.value = true
}
const editButtons = () => document.querySelectorAll<HTMLElement>('[data-hk-edit]')
async function focusRow(saved: Hotkey) {
  found.value?.reveal((k) => k === saved)
  await nextTick()
  ;[...editButtons()].find((b) => b.dataset.hkEdit === String(hotkeys.indexOf(saved)))?.focus()
}
async function remove(k: Hotkey, i: number) {
  const name = hotkeyLabel(t, k)
  hotkeys.splice(hotkeys.indexOf(k), 1)
  toast.add(successToast(t('hotkeys.deleted', { name })))
  await nextTick()
  ;(editButtons()[i] ?? addButton.value?.$el)?.focus()
}
</script>

<style scoped>
.keys {
  margin: 0;
  padding: 0;
  list-style: none;
}

.keys.off {
  opacity: 0.5;
}

.keys li {
  display: grid;
  /* The keys column has one width for every row, so the combinations start at the same edge. The last one grows while a
     row asks before it is deleted. */
  grid-template-columns: minmax(8rem, 1fr) 13rem minmax(7rem, auto);
  align-items: center;
  gap: 0.25rem 1rem;
  padding: 0.5rem 0;
  border-top: 1px solid var(--p-surface-800);
}

.what {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.5rem;
}

.what small {
  flex-basis: 100%;
  color: var(--p-red-400);
}

.link {
  min-height: 0;
  border: 0;
  font: inherit;
  font-size: 0.75em;
  text-decoration: underline;
  cursor: pointer;
}

.acts {
  display: inline-flex;
  align-items: center;
  /* The trash can's own height: the question's buttons are lower. */
  min-height: 2.4375rem;
}

/* Room for the question. Not `> :first-child`: after :has() that restyles every chat line whenever one comes in. */
.acts:has([role='group']) > .change {
  display: none;
}

/* Delete stands apart from the button before it, so a near miss does not land on it. */
.acts > :last-child {
  margin-inline-start: 12px;
}

.gone {
  visibility: hidden;
}

@container (max-width: 33rem) {
  .keys li {
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .what {
    grid-column: 1 / -1;
  }
}

/* A narrow window: name, keys and buttons under one another; on a phone the buttons sit beside the keys. */
@media (max-width: 900px) {
  .keys li {
    grid-template-columns: minmax(0, 1fr);
    justify-items: start;
  }

  .what {
    grid-column: 1 / -1;
  }
}

@media (max-width: 600px) {
  .keys li {
    grid-template-columns: minmax(0, 1fr) auto;
  }
}
</style>
