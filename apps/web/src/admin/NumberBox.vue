<template>
  <InputNumber :model-value="shown" @update:model-value="update" @blur="emit('blur')" />
</template>

<script setup lang="ts">
// OpenVue's InputNumber for a value that is always a number. OpenVue goes on showing what was typed until its own value
// changes; this one goes back to `modelValue` when the box is cleared, and when a typed number is refused or put back
// within limits. Everything not declared here falls through to it. A form field that may be empty uses InputNumber itself.
import InputNumber, { type InputNumberProps } from 'openvue/inputnumber'
import { nextTick, ref, watch } from 'vue'

// Its props are types only here: declared for real, every switch left out would be passed on as `false`.
interface Props extends /* @vue-ignore */ InputNumberProps {
  modelValue?: number
  /** Saves a typed number, which stays shown until this is done. */
  save?: (value: number) => unknown
}
const props = defineProps<Props>()
const emit = defineEmits<{ 'update:modelValue': [value: number]; blur: [] }>()

const shown = ref<InputNumberProps['modelValue']>(props.modelValue)
let saving = 0
watch(
  () => props.modelValue,
  (value) => {
    if (!saving) shown.value = value
  },
)

async function update(value: InputNumberProps['modelValue']) {
  // OpenVue says a number on Tab or Enter and again on leaving the box.
  if (value === shown.value) return
  const before = shown.value
  shown.value = value
  // Cleared, or more digits than a number holds (OpenVue gives those as text).
  if (typeof value !== 'number') {
    // Drawn first, or going back would be no change.
    await nextTick()
    if (shown.value === value) shown.value = before
    return
  }
  saving++
  try {
    emit('update:modelValue', value)
    await props.save?.(value)
  } finally {
    saving--
    await nextTick()
    if (!saving) shown.value = props.modelValue
  }
}
</script>
