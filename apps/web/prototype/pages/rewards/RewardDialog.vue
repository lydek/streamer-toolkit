<template>
  <!-- 新增／編輯獎勵 (prototype dlg-reward): a toolkit reward's settings on Twitch, and deleting it. Twitch's limits are
       checked here first (and again by the Host), so a refusal is explained before anything is sent. -->
  <AppDialog ref="dialog" class="sheet reward-dialog" aria-labelledby="rwd-title" @close="onClose">
    <template v-if="!deleting">
      <h2 id="rwd-title">{{ t(editing ? 'rewards.dialog.editTitle' : 'rewards.dialog.addTitle') }}</h2>
      <form id="rwd-form" class="form-grid" @submit.prevent="save">
        <div class="field span2">
          <label for="rwd-name">{{ t('rewards.dialog.name') }}</label>
          <InputText id="rwd-name" v-model="form.title" v-filled="titleProblem" :maxlength="limits.rewards.titleMax" required :invalid="!!titleProblem" aria-describedby="rwd-name-problem" />
          <span v-if="titleProblem" id="rwd-name-problem" class="hint">{{ titleProblem }}</span>
        </div>
        <div class="field span2">
          <label for="rwd-prompt">{{ t('rewards.dialog.prompt') }}</label>
          <InputText id="rwd-prompt" v-model="form.prompt" :maxlength="limits.rewards.promptMax" />
        </div>
        <div class="field">
          <label for="rwd-cost">{{ t('rewards.cost') }}</label>
          <InputNumber v-model="form.cost" v-bind="{ required: true }" input-id="rwd-cost" :min="1" :max="limits.rewards.countMax" :max-fraction-digits="0" :use-grouping="false" />
        </div>
        <div class="field">
          <label for="rwd-color">{{ t('rewards.dialog.color') }}</label>
          <input id="rwd-color" v-model="form.color" type="color" class="color" />
        </div>
        <div class="checks span2" role="group" aria-labelledby="rwd-options">
          <span id="rwd-options" class="sr-only">{{ t('rewards.dialog.options') }}</span>
          <label><Checkbox v-model="form.input" binary />{{ t('rewards.dialog.input') }}</label>
          <label><Checkbox v-model="form.skipQueue" binary />{{ t('rewards.dialog.skipQueue') }}</label>
        </div>
        <div class="field">
          <label for="rwd-cooldown">{{ t('rewards.cooldown') }}</label>
          <Select v-model="form.cooldown" input-id="rwd-cooldown" :aria-label="t('rewards.cooldown')" :options="cooldowns" option-label="label" option-value="value" append-to="self" />
        </div>
        <div class="field">
          <label for="rwd-max">{{ t('rewards.dialog.maxPerStream') }}</label>
          <InputNumber v-model="form.maxPerStream" input-id="rwd-max" :min="1" :max="limits.rewards.countMax" :max-fraction-digits="0" :use-grouping="false" :placeholder="t('rewards.dialog.noLimit')" />
        </div>
        <div class="field">
          <label for="rwd-maxu">{{ t('rewards.dialog.maxPerUser') }}</label>
          <InputNumber v-model="form.maxPerUser" input-id="rwd-maxu" :min="1" :max="limits.rewards.countMax" :max-fraction-digits="0" :use-grouping="false" :placeholder="t('rewards.dialog.noLimit')" />
        </div>
      </form>
      <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
      <div class="buttons sheet-actions">
        <Button
          v-if="editing"
          :label="t('rewards.dialog.delete')"
          icon="pi pi-trash"
          severity="danger"
          text
          class="delete"
          :disabled="busy"
          @click="ask(true)"
        />
        <Button :label="t('features.cancel')" text @click="dialog?.close()" />
        <Button
          :label="t('rewards.dialog.save')"
          type="submit"
          form="rwd-form"
          :disabled="busy"
        />
      </div>
    </template>
    <template v-else>
      <h2 id="rwd-title">{{ t('rewards.dialog.deleteTitle', { name: editing?.title }) }}</h2>
      <p>{{ t('rewards.dialog.deleteText') }}</p>
      <ul v-if="uses.length">
        <li v-for="u in uses" :key="u">{{ u }}</li>
      </ul>
      <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
      <div class="buttons sheet-actions">
        <Button :label="t('features.cancel')" text autofocus @click="ask(false)" />
        <Button :label="t('rewards.dialog.delete')" severity="danger" :disabled="busy" @click="remove" />
      </div>
    </template>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import limits from '../../../src/api/limits.json'
import { rewardDeleted } from '../../../src/admin/pendingCounts'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { vFilled } from '../../../src/admin/validity'

type Reward = Schemas['ChannelReward']
const COOLDOWNS = [0, 60, 300, 600]

const emit = defineEmits<{ saved: [] }>()
const { t } = useI18n()
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const editing = ref<Reward>()
const others = ref<string[]>([])
const uses = ref<string[]>([])
const deleting = ref(false)
// The dialog stays open while its content swaps, so `autofocus` does not fire again: the confirmation opens on 取消, going back lands on 刪除.
function ask(on: boolean) {
  deleting.value = on
  void nextTick(() => document.querySelector<HTMLElement>(on ? '.reward-dialog [autofocus]' : '.reward-dialog .delete')?.focus())
}
const busy = ref(false)
const failed = ref('')
const form = reactive({
  title: '',
  prompt: '',
  cost: null as number | null,
  color: '#9146FF',
  input: false,
  skipQueue: false,
  cooldown: 0,
  maxPerStream: null as number | null,
  maxPerUser: null as number | null,
})

const minutes = (s: number) => (s % 60 ? t('rewards.seconds', { n: s }) : t('rewards.minutes', { n: s / 60 }))
// A reward's own cooldown stays a choice even when it is not one of the usual ones.
const cooldowns = computed(() =>
  [...new Set([...COOLDOWNS, form.cooldown])]
    .sort((a, b) => a - b)
    .map((value) => ({ value, label: value ? minutes(value) : t('rewards.dialog.noCooldown') })),
)
// Twitch refuses a second reward with the same title, ignoring case.
const titleProblem = computed(() =>
  others.value.includes(form.title.trim().toLowerCase()) ? t('rewards.dialog.titleTaken') : '',
)

/** `reward`: edit it; none: add one. `titles`: every reward's title on the channel; `used`: what uses it. */
function open(reward: Reward | undefined, titles: string[], used: string[] = []) {
  editing.value = reward
  others.value = titles.filter((x) => x !== reward?.title).map((x) => x.trim().toLowerCase())
  uses.value = used
  Object.assign(form, {
    title: reward?.title ?? '',
    prompt: reward?.prompt ?? '',
    cost: reward?.cost ?? null,
    color: reward?.background_color || '#9146FF',
    input: reward?.is_user_input_required ?? false,
    skipQueue: reward?.skip_queue ?? false,
    cooldown: reward?.cooldown_seconds ?? 0,
    maxPerStream: reward?.max_per_stream ?? null,
    maxPerUser: reward?.max_per_user_per_stream ?? null,
  })
  deleting.value = false
  failed.value = ''
  dialog.value!.open()
}
defineExpose({ open })

function onClose() {
  deleting.value = false
}

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

async function run(action: () => Promise<unknown>, done: string) {
  busy.value = true
  failed.value = ''
  const same = dialog.value!.session()
  try {
    await action()
    toast.add(successToast(done))
    if (same()) dialog.value?.close()
    emit('saved')
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
}

function save() {
  if (titleProblem.value || !form.cost) return
  const body = {
    title: form.title.trim(),
    prompt: form.prompt.trim(),
    cost: form.cost,
    background_color: form.color,
    is_user_input_required: form.input,
    skip_queue: form.skipQueue,
    cooldown_seconds: form.cooldown,
    max_per_stream: form.maxPerStream ?? 0,
    max_per_user_per_stream: form.maxPerUser ?? 0,
  }
  const reward = editing.value
  return run(
    () =>
      api(
        reward
          ? client.PATCH('/api/admin/rewards/{id}', { params: { path: { id: reward.id } }, body })
          : client.POST('/api/admin/rewards', { body }),
      ),
    t(reward ? 'rewards.dialog.updated' : 'rewards.dialog.added'),
  )
}

function remove() {
  const reward = editing.value!
  return run(
    async () => {
      await api(client.DELETE('/api/admin/rewards/{id}', { params: { path: { id: reward.id } } }))
      rewardDeleted()
    },
    t('rewards.dialog.deleted', { name: reward.title }),
  )
}
</script>

<style scoped>
.reward-dialog {
  width: min(38rem, calc(100vw - 2rem));
}

.checks {
  display: grid;
  gap: 0.5rem;
}

.checks label {
  display: inline-flex;
  gap: 0.5rem;
  align-items: center;
}

.color {
  width: 100%;
  height: 2.5rem;
  padding: 0.125rem;
  border: 1px solid var(--p-surface-600);
  border-radius: 6px;
  background: none;
}

.delete {
  margin-inline-end: auto;
}

.failed {
  color: var(--p-red-400);
}
</style>
