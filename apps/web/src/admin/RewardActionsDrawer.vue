<template>
  <!-- A reward's drawer (#1097): the reward at the top, then every action bound to it, each with its own switch and a
       way to change it. A side sheet over the page; a bottom sheet on a phone. Drawn ahead of its backend (dev mode only). -->
  <AppDialog ref="dialog" class="reward-drawer" :aria-labelledby="titleId" @close="shown = undefined">
    <template v-if="reward">
      <header>
        <span class="swatch" :style="{ background: reward.background_color }" aria-hidden="true"></span>
        <div class="who">
          <h2 :id="titleId">{{ reward.title }}</h2>
          <span class="sub">{{ summary }}</span>
        </div>
        <Button icon="pi pi-times" text rounded :aria-label="t('drawer.close')" autofocus @click="dialog?.close()" />
      </header>

      <div class="state">
        <template v-if="reward.manageable">
          <label :for="`${titleId}-state`">{{ t('rewards.state.heading') }}</label>
          <Select
            :input-id="`${titleId}-state`"
            :aria-label="t('rewards.state.heading')"
            :disabled="saving.has(reward.id)"
            :model-value="state"
            :options="STATES"
            :option-label="(s: State) => t(`rewards.state.${s}`)"
            append-to="self"
            @update:model-value="setState(reward, $event)"
          />
          <Button :label="t('rewards.drawer.settings')" icon="pi pi-cog" text @click="emit('edit', reward)" />
        </template>
        <span v-else class="muted">{{ t('rewards.dashboardOnly') }}</span>
      </div>

      <section :aria-labelledby="`${titleId}-actions`">
        <h3 :id="`${titleId}-actions`" ref="actionsHeading" tabindex="-1">{{ t('rewards.drawer.actions', { count: bound.length }) }}</h3>
        <p v-if="!bound.length" class="muted empty-line">{{ t('rewards.drawer.none') }}</p>
        <ul v-else class="actions">
          <li v-for="b in bound" :key="b.id" :data-binding="b.id" :class="{ off: !b.enabled }">
            <div class="line">
              <i :class="KINDS[b.kind].icon" aria-hidden="true"></i>
              <div class="what">
                <b>{{ t(`rewards.drawer.kind.${b.kind}`) }}</b>
                <small>{{ label(b) }}</small>
              </div>
              <ToggleSwitch
                :model-value="b.enabled"
                :aria-label="`${t('rewards.drawer.toggle', { kind: t(`rewards.drawer.kind.${b.kind}`) })} ${label(b)}`"
                @update:model-value="store.set(b.id, { enabled: $event })"
              />
              <Button
                icon="pi pi-pencil"
                text
                :aria-label="`${t('rewards.drawer.edit', { kind: t(`rewards.drawer.kind.${b.kind}`) })} ${label(b)}`"
                :aria-expanded="editing === b.id"
                :aria-controls="`${titleId}-edit-${b.id}`"
                @click="editing = editing === b.id ? undefined : b.id"
              />
            </div>
            <div v-if="editing === b.id" :id="`${titleId}-edit-${b.id}`" class="edit">
              <template v-if="!FIXED.includes(b.kind)">
                <label :for="`${titleId}-v-${b.id}`">{{ t(`rewards.drawer.choose.${b.kind}`) }}</label>
                <Select
                  :input-id="`${titleId}-v-${b.id}`"
                  :aria-label="t(`rewards.drawer.choose.${b.kind}`)"
                  :model-value="b.value"
                  :options="catalog[b.kind]"
                  option-label="label"
                  option-value="value"
                  append-to="self"
                  @update:model-value="store.set(b.id, { value: $event })"
                />
              </template>
              <p v-else class="muted">{{ t(`rewards.drawer.fixed.${b.kind}`) }}</p>
              <div class="edit-actions">
                <RouterLink :to="KINDS[b.kind].page" @click="dialog?.close()">{{ t('rewards.drawer.more') }}<i class="pi pi-arrow-right" aria-hidden="true"></i></RouterLink>
                <Button :label="t('rewards.drawer.unbind')" icon="pi pi-link" severity="danger" text @click="unbind(b)" />
              </div>
            </div>
          </li>
        </ul>
        <div v-if="free.length" class="add">
          <Select
            ref="addSelect"
            v-model="addPick"
            :options="free"
            :option-label="(k: Kind) => t(`rewards.drawer.kind.${k}`)"
            :placeholder="t('rewards.drawer.add')"
            :aria-label="t('rewards.drawer.add')"
            append-to="self"
          />
        </div>
      </section>
    </template>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { computed, nextTick, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import AppDialog from './AppDialog.vue'
import type { Schemas } from './api'
import { type Binding, type Bindings, type Catalog, FIXED, KINDS, type Kind, freeKinds } from './rewardBindings'

type Reward = Schemas['ChannelReward']
type State = 'on' | 'paused' | 'off'
const STATES: State[] = ['on', 'paused', 'off']
const stateOf = (r: Reward): State => (!r.is_enabled ? 'off' : r.is_paused ? 'paused' : 'on')

// `saving`: the ids of the rewards whose state is being saved.
const props = defineProps<{ rewards: Reward[]; store: Bindings; catalog: Catalog; saving: Set<string> }>()
const emit = defineEmits<{ state: [reward: Reward, state: State]; edit: [reward: Reward] }>()

const { t, n } = useI18n()
const titleId = useId()
const dialog = ref<InstanceType<typeof AppDialog>>()
// The reward is read from the list each time, so a state change from the drawer shows at once.
const shown = ref<string>()
const reward = computed(() => props.rewards.find((r) => r.id === shown.value))
// A reward deleted from its own settings dialog: close the drawer rather than leave an empty sheet over the page.
watch(reward, (r) => {
  if (!r && dialog.value?.isOpen) dialog.value.close()
})
// What the state picker shows: what was picked while it saves, the reward's own state again once the save is over (a
// failed or ignored pick does not leave the new value showing).
const state = ref<State>()
watch(reward, (r) => (state.value = r && stateOf(r)), { immediate: true })
watch(
  () => !!shown.value && props.saving.has(shown.value),
  (on) => {
    if (!on) state.value = reward.value && stateOf(reward.value)
  },
)
function setState(r: Reward, s: State) {
  state.value = s
  emit('state', r, s)
}
const bound = computed(() => (shown.value ? props.store.of(shown.value) : []))
const free = computed(() => freeKinds(bound.value))
const editing = ref<string>()
const actionsHeading = ref<HTMLElement>()
// The picker for a new action goes back to its prompt once the action is added. After the render (`post`): Select only
// resets when it was given the pick first.
const addPick = ref<Kind | null>(null)
const addSelect = ref<InstanceType<typeof Select>>()
watch(
  addPick,
  (kind) => {
    if (!kind) return
    addPick.value = null
    void bind(kind)
  },
  { flush: 'post' },
)

const summary = computed(() => {
  const r = reward.value
  if (!r) return ''
  const seconds = r.cooldown_seconds
  const cooldown = !seconds ? t('rewards.drawer.noCooldown') : seconds % 60 ? t('rewards.seconds', { n: seconds }) : t('rewards.minutes', { n: seconds / 60 })
  return t('rewards.drawer.summary', { cost: n(r.cost), cooldown })
})

/** The line under an action's name: what it plays or does. */
function label(b: Binding) {
  if (FIXED.includes(b.kind)) return t(`rewards.drawer.short.${b.kind}`)
  return props.catalog[b.kind].find((c) => c.value === b.value)?.label ?? t('rewards.drawer.unset')
}

async function unbind(b: Binding) {
  props.store.remove(b.id)
  editing.value = undefined
  // The row with the focus is gone: keep the place at the list's heading.
  await nextTick()
  actionsHeading.value?.focus()
}

async function bind(kind: Kind | null) {
  if (!kind || !shown.value) return
  const added = props.store.add(shown.value, kind, props.catalog[kind][0]?.value)
  await nextTick()
  editing.value = added.id
}

/** `add`: open the list of actions to bind at once (from a reward that has none yet). */
async function open(id: string, add = false) {
  shown.value = id
  editing.value = undefined
  // Show the content first: the close button's autofocus only counts when it is in the dialog as it opens.
  await nextTick()
  dialog.value?.open()
  if (add) {
    await nextTick()
    addSelect.value?.show(true)
  }
}

defineExpose({ open })
</script>

<style scoped>
.reward-drawer {
  /* A side sheet: the full height at the right edge. */
  box-sizing: border-box;
  width: min(30rem, 100vw);
  height: 100dvh;
  max-height: 100dvh;
  margin: 0 0 0 auto;
  padding: 1rem 1.25rem;
  overflow-y: auto;
  border: 0;
  border-left: 1px solid var(--p-content-border-color);
  border-radius: 0;
  background: var(--p-content-background);
  color: var(--p-text-color);
}

.reward-drawer::backdrop {
  background: rgb(0 0 0 / 0.5);
}

@media (prefers-reduced-motion: no-preference) {
  .reward-drawer[open] {
    animation: drawer-in 0.18s ease-out;
  }
}

@keyframes drawer-in {
  from {
    transform: translateX(2rem);
    opacity: 0;
  }
}

/* A phone: a sheet from the bottom, as the dialogs. */
@media (max-width: 599.98px) {
  .reward-drawer[open] {
    width: 100%;
    height: auto;
    max-height: 90dvh;
    margin: auto 0 0;
    border-width: 1px 0 0;
    border-radius: 1rem 1rem 0 0;
  }
}

header {
  display: flex;
  gap: 0.75rem;
  align-items: center;
}

.who {
  display: grid;
  flex: 1;
  min-width: 0;
}

h2 {
  margin: 0;
  font-size: 1.125rem;
  overflow-wrap: anywhere;
}

h3 {
  margin: 1.25rem 0 0.5rem;
  font-size: 0.9375rem;
}

.swatch {
  flex: none;
  width: 2rem;
  height: 2rem;
  border-radius: 0.25rem;
}

.sub,
.muted,
small {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.state {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 0.75rem;
  align-items: center;
  margin-top: 1rem;
  padding-block: 0.75rem;
  border-block: 1px solid var(--p-content-border-color);
}

.state .p-button {
  margin-inline-start: auto;
}

.actions {
  display: grid;
  gap: 0.5rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.actions li {
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
  background: var(--p-surface-900);
}

.line {
  display: flex;
  gap: 0.75rem;
  align-items: center;
  padding: 0.5rem 0.5rem 0.5rem 0.75rem;
}

.line > i {
  flex: none;
  color: var(--p-primary-color);
}

.what {
  display: grid;
  flex: 1;
  min-width: 0;
}

.what small {
  overflow-wrap: anywhere;
}

/* An action that is switched off: its name and what it does are dimmed, the controls are not. */
.off .what {
  opacity: 0.55;
}

.edit {
  display: grid;
  gap: 0.375rem;
  padding: 0.75rem;
  border-top: 1px solid var(--p-content-border-color);
}

.edit p {
  margin: 0;
}

.edit-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 1rem;
  align-items: center;
  justify-content: space-between;
  margin-top: 0.5rem;
}

.edit-actions a {
  display: inline-flex;
  gap: 0.375rem;
  align-items: center;
}

.empty-line {
  margin: 0;
  padding: 1rem 0;
  text-align: center;
}

.add {
  display: grid;
  margin-top: 0.75rem;
}
</style>
