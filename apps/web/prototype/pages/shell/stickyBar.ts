import { type Ref, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { canPinTop } from '../../../src/admin/pinTop'

/** Whether a page's top block stays pinned (a window wide and tall enough), so a bar under it may pin as well. */
export function usePinTop() {
  const on = ref(canPinTop())
  const update = () => (on.value = canPinTop())
  onMounted(() => window.addEventListener('resize', update))
  onBeforeUnmount(() => window.removeEventListener('resize', update))
  return on
}

/** A pinned bar's height as --list-bar-h on what holds it, for the column names that pin under the bar. */
export function holdBar(bar: Ref<HTMLElement | undefined>, pinned: Ref<boolean>) {
  let holder: HTMLElement | null = null
  const observer = typeof ResizeObserver === 'undefined' ? undefined : new ResizeObserver(() => set())
  // The CSS decides at last: a narrow content area, or an open filter form, leaves the bar in the flow.
  const sticks = (el: HTMLElement | undefined): el is HTMLElement => pinned.value && !!el && getComputedStyle(el).position === 'sticky'
  const set = () => holder?.style.setProperty('--list-bar-h', sticks(bar.value) ? `${bar.value.offsetHeight}px` : '0px')
  watch(
    [bar, pinned],
    ([el]) => {
      observer?.disconnect()
      holder?.style.removeProperty('--list-bar-h')
      holder = el?.parentElement ?? null
      if (el) observer?.observe(el)
      set()
    },
    { flush: 'post', immediate: true },
  )
  onBeforeUnmount(() => {
    observer?.disconnect()
    holder?.style.removeProperty('--list-bar-h')
  })
}
