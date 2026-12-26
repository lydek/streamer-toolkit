<template>
  <!-- The look is a template (colors, stamps, animation live there); below it, only what the card says. -->
  <FullPage tile="checkin" overlay="checkin" :status="t('cardStyle.summary')">
    <TemplatePicker overlay="checkin" />

    <section class="content" aria-labelledby="cc-h">
      <h2 id="cc-h">{{ t('cardStyle.content') }}</h2>
      <div class="split">
        <div class="form">
          <div class="card rows">
            <FormRow :label="t('cardStyle.title')" input-id="ce-title" top>
              <VarInput id="ce-title" v-model="cardContent.title" :chips="FIELDS" hash :maxlength="limits.checkin.cardTextMax" />
            </FormRow>
            <FormRow :label="t('cardStyle.description')" input-id="ce-sub" top>
              <VarInput id="ce-sub" v-model="cardContent.sub" :chips="FIELDS" hash :maxlength="limits.checkin.cardTextMax" />
            </FormRow>
            <!-- The per-rows that fill every row of the card's slots (打卡規則), and the one saved. -->
            <FormRow :label="t('cardStyle.perRow')" label-id="ce-cols-label">
              <Select
                v-model="cardContent.cols"
                input-id="ce-cols"
                :options="rowOptions"
                option-label="label"
                option-value="value"
                aria-labelledby="ce-cols-label"
              />
            </FormRow>
            <FormRow :label="t('cardStyle.repeatHeading')" label-id="ce-rep">
              <SelectButton v-model="repeat" :options="REPEAT" option-label="label" option-value="value" :allow-empty="false" aria-labelledby="ce-rep" />
            </FormRow>
          </div>
          <div class="buttons">
            <Button :label="t('cardStyle.save')" @click="toast.add(successToast(t('cardStyle.contentSaved')))" />
            <Button :label="t('cardStyle.test')" icon="pi pi-play" severity="secondary" @click="toast.add(infoToast(t('cardStyle.tested')))" />
          </div>
        </div>
        <!-- The app's own preview: the check-in overlay in a sandbox, in the default template's colors. -->
        <CardPreview class="preview" :style="style" :slots="slots" />
      </div>
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Select from 'openvue/select'
import SelectButton from 'openvue/selectbutton'
import { useToast } from 'openvue/usetoast'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import CardPreview from '../../../src/admin/CardPreview.vue'
import { api, client } from '../../../src/admin/api'
import TemplatePicker from '../templates/TemplatePicker.vue'
import { infoToast, successToast } from '../../../src/admin/toasts'
import limits from '../../../src/api/limits.json'
import { cardContent } from '../template-editor/store'
import VarInput from '../../../src/admin/VarInput.vue'
import { perRowChoices } from '../../../src/admin/perRow'
import { cardStyleOf } from './previewStyle'

const { t } = useI18n()
const toast = useToast()
const FIELDS = ['觀眾', '章數', '次數', '格數']
const REPEAT = computed(() => [
  { value: 'show', label: t('cardStyle.repeatShow') },
  { value: 'hide', label: t('cardStyle.repeatHide') },
])
const repeat = ref('show')

// The card's slots are a check-in rule; the preview and the per-row choices follow them.
const slots = ref(10)
api(client.GET('/api/admin/checkin/settings'))
  .then((s) => (slots.value = s.card_slots))
  .catch(() => {})
// As it was on opening: another choice does not take it off the list.
const savedCols = cardContent.cols
const rowOptions = computed(() =>
  perRowChoices(slots.value, limits.checkin.cardPerRowMax, savedCols).map((n) => ({ value: n, label: t('cardStyle.perRowOption', { n, rows: Math.ceil(slots.value / n) }) })),
)
// The default template's colors and entrance, with the content typed here.
const style = computed(() => cardStyleOf(repeat.value === 'show'))
</script>

<style scoped>
.content {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  margin-top: 1.5rem;
  container-type: inline-size;
}

h2 {
  margin: 0;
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

/* The old file's text boxes stop at 20rem; the per-row choice too, so the column's fields end together. */
.rows :deep(.var-input),
.rows :deep(.p-select) {
  max-width: 20rem;
}

.preview :deep(.p-selectbutton) {
  justify-self: start;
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
