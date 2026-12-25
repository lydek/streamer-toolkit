<template>
  <!-- 接管 (prototype dlg-takeover): a toolkit copy of a reward made in the Twitch dashboard, under a new title (Twitch
       refuses two with the same one), with what used the original moved to it. -->
  <AppDialog ref="dialog" class="sheet takeover-dialog" aria-labelledby="tk-title">
    <h2 id="tk-title">{{ t('rewards.takeover.title', { name: original?.title }) }}</h2>
    <p>{{ t('rewards.takeover.text') }}</p>
    <form id="tk-form" @submit.prevent="takeOver">
      <label for="tk-name" class="label">{{ t('rewards.takeover.name') }}</label>
      <InputText id="tk-name" v-model="title" v-filled="taken ? t('rewards.takeover.sameName') : ''" :maxlength="limits.rewards.titleMax" :invalid="!!problem" aria-describedby="tk-help" @input="edited = true" />
      <p id="tk-help" class="help">{{ problem || t('rewards.takeover.help') }}</p>
    </form>
    <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
    <div class="buttons sheet-actions">
      <Button :label="t('features.cancel')" text autofocus @click="dialog?.close()" />
      <Button :label="t('rewards.takeover.ok')" type="submit" form="tk-form" :disabled="busy" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import limits from '../../../src/api/limits.json'
import { successToast, warnToast, errorToast } from '../../../src/admin/toasts'
import { vFilled } from '../../../src/admin/validity'
import { formatList } from '../../../src/format'

const emit = defineEmits<{ done: [] }>()
const { t } = useI18n()
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const original = ref<Schemas['ChannelReward']>()
const titles = ref<string[]>([])
const title = ref('')
const busy = ref(false)
const failed = ref('')

// The box opens with the original's title to build on; it is flagged only once it is typed in (the button waits).
const edited = ref(false)
// Twitch refuses a second reward with the same title (the original's included), ignoring case.
const taken = computed(() => titles.value.includes(title.value.trim().toLowerCase()))
const problem = computed(() => (edited.value && taken.value ? t('rewards.takeover.sameName') : ''))

/** `all`: every reward's title on the channel, the original's included. */
function open(reward: Schemas['ChannelReward'], all: string[]) {
  original.value = reward
  titles.value = all.map((x) => x.trim().toLowerCase())
  title.value = reward.title
  edited.value = false
  failed.value = ''
  dialog.value!.open()
}
defineExpose({ open })

async function takeOver() {
  const reward = original.value
  if (!reward || taken.value) return
  busy.value = true
  failed.value = ''
  const same = dialog.value!.session()
  // The dialog may be open for another reward by the time this one answers.
  const newName = title.value.trim()
  try {
    const done = await api(
      client.POST('/api/admin/rewards/{id}/takeover', { params: { path: { id: reward.id } }, body: { title: newName } }),
    )
    const name = reward.title
    if (done.not_moved.length) {
      const uses = formatList(done.not_moved.map((u) => t(`rewards.takeover.uses.${u}`)))
      toast.add(warnToast(t('rewards.takeover.partly', { name, uses })))
    } else {
      toast.add(successToast(t('rewards.takeover.done', { name })))
    }
    if (done.pause_failed) toast.add(warnToast(t('rewards.takeover.notPaused', { name: newName })))
    if (same()) dialog.value?.close()
    emit('done')
  } catch (e) {
    const why = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
    if (same()) failed.value = why
    else toast.add(errorToast(why))
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.takeover-dialog {
  width: min(32rem, calc(100vw - 2rem));
}

form {
  display: grid;
  gap: 0.375rem;
}

.help {
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.failed {
  color: var(--p-red-400);
}
</style>
