<template>
  <!-- The one copy button: an icon only, a tick for a moment once it has copied. -->
  <Button
    v-bind="$attrs"
    type="button"
    :icon="done ? 'pi pi-check' : 'pi pi-copy'"
    text
    rounded
    size="small"
    :aria-label="t('copy.label', { name: spaced })"
    :title="t('copy.label', { name: spaced })"
    @click="copy"
  />
  <span class="sr-only" role="status">{{ done ? t('copy.done', { name: spaced }) : '' }}</span>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, onBeforeUnmount, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorToast } from './toasts'

defineOptions({ inheritAttrs: false })
const props = defineProps<{ text: string; name: string }>()
const { t } = useI18n()
const toast = useToast()
// A space before a name that starts in Latin letters.
const spaced = computed(() => (/^[!-~]/.test(props.name) ? ` ${props.name}` : props.name))
const done = ref(false)
let timer: number | undefined
async function copy() {
  try {
    await navigator.clipboard.writeText(props.text)
  } catch {
    toast.add(errorToast(t('chat.copyFailed')))
    return
  }
  done.value = true
  window.clearTimeout(timer)
  timer = window.setTimeout(() => (done.value = false), 1500)
}
onBeforeUnmount(() => window.clearTimeout(timer))
</script>
