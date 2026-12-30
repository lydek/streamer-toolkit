<template>
  <!-- The card is a template: its look and what it says are changed in the editor. Below, only when it shows. -->
  <FullPage tile="checkin" overlay="checkin" :status="t('cardStyle.summary')">
    <TemplatePicker overlay="checkin" />

    <section class="content" :aria-label="t('cardStyle.preview')">
      <div class="split">
        <div class="form">
          <div class="card rows">
            <FormRow :label="t('cardStyle.repeatHeading')" label-id="ce-rep">
              <SelectButton v-model="cardContent.repeat" :options="REPEAT" option-label="label" option-value="value" :allow-empty="false" aria-labelledby="ce-rep" />
            </FormRow>
          </div>
          <div class="buttons">
            <Button :label="t('cardStyle.save')" @click="toast.add(successToast(t('cardStyle.saved')))" />
            <Button :label="t('cardStyle.test')" icon="pi pi-play" severity="secondary" @click="toast.add(infoToast(t('cardStyle.tested')))" />
          </div>
        </div>
        <CardPreview class="preview" />
      </div>
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import SelectButton from 'openvue/selectbutton'
import { useToast } from 'openvue/usetoast'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { api, client } from '../../../src/admin/api'
import TemplatePicker from '../templates/TemplatePicker.vue'
import { infoToast, successToast } from '../../../src/admin/toasts'
import { cardContent } from '../template-editor/store'
import CardPreview from './CardPreview.vue'

const { t } = useI18n()
const toast = useToast()
const REPEAT = computed(() => [
  { value: 'show', label: t('cardStyle.repeatShow') },
  { value: 'hide', label: t('cardStyle.repeatHide') },
])

// The card's slots are a check-in rule; the preview follows them.
api(client.GET('/api/admin/checkin/settings'))
  .then((s) => (cardContent.slots = s.card_slots))
  .catch(() => {})
</script>

<style scoped>
.content {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  margin-top: 1.5rem;
  container-type: inline-size;
}

.form {
  display: grid;
  gap: 0.75rem;
  min-width: 0;
}

.split {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  align-items: start;
}

/* Side by side as the old prototype, once the page itself is wide enough. */
@container view (min-width: 64.02rem) {
  .split {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

.rows {
  min-width: 0;
  padding: 0.5rem 1rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: var(--p-content-border-radius);
  background: var(--p-content-background);
}


.preview {
  max-width: 36rem;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

/* The old file's rows stack by the window's width. */
@media (max-width: 900px) {
  .rows :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
