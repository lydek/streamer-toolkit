<!-- A list that could not be read: why, and a way to ask again. Shown in place of the list, never beside an "empty" notice. -->
<template>
  <p ref="root" role="alert" class="load-failed">
    <span>{{ message }}</span>
    <Button v-if="retryable" :label="t('loadFailed.retry')" :icon="asking ? 'pi pi-spinner pi-spin' : 'pi pi-refresh'" text size="small" @click="ask" />
  </p>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { onBeforeUnmount, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { keepFocus } from './page'

/** `retryable` is false when asking again would give the same answer, e.g. a filter the Host refused. `onRetry` is a prop,
 * not an emit, for the promise it returns. */
const props = withDefaults(defineProps<{ message: string; retryable?: boolean; onRetry?: () => unknown }>(), { retryable: true })
const { t } = useI18n()

const asking = ref(false)
/** One at a time: a second answer, read before an edit made meanwhile, would undo that edit. */
async function ask() {
  if (asking.value) return
  asking.value = true
  try {
    await props.onRetry?.()
  } finally {
    asking.value = false
  }
}

const root = ref<HTMLElement>()
// The pressed button goes with the notice: its focus moves to the heading of the part it was in, else to that part.
onBeforeUnmount(() => {
  const notice = root.value
  if (!notice?.contains(document.activeElement)) return
  const part = notice.parentElement?.closest<HTMLElement>('section, dialog, main, [role="group"], [role="dialog"], [role="tabpanel"]')
  const above = [...(part?.querySelectorAll<HTMLElement>('h1, h2, h3, h4') ?? [])].filter(
    (h) => h.compareDocumentPosition(notice) & Node.DOCUMENT_POSITION_FOLLOWING,
  )
  const target = above.at(-1) ?? part
  void keepFocus(() => {
    if (target && target.tabIndex < 0) target.tabIndex = -1
    return target
  })
})
</script>

<style scoped>
.load-failed {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.75rem;
  margin: 0;
}
</style>
