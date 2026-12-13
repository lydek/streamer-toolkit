<template>
  <!-- 聊天過濾: rules that delete, time out or ban, and what they caught. Drawn ahead of its backend (dev mode only). -->
  <FullPage>
    <div class="chat-filter">
      <div class="split">
        <FormPanel :heading="t('chatFilter.rules')">
          <FormRow v-for="r in RULES" :key="r" class="rule-row" :label="t(`chatFilter.rule.${r}.name`)" :input-id="`cf-${r}`">
            <div class="rule">
              <span class="action">
                <Select
                  v-model="rules[r].action"
                  :input-id="`cf-${r}`" :aria-label="t(`chatFilter.rule.${r}.name`)"
                  :options="ACTIONS"
                  :option-label="(a: string) => t(`chatFilter.actions.${a}`)"
                />
                <template v-if="rules[r].action === 'timeout'">
                  <InputNumber
                    v-model="rules[r].duration"
                    :min="1"
                    :max-fraction-digits="0"
                    :use-grouping="false"
                    input-class="num-input"
                    :aria-label="t('chatFilter.duration', { name: t(`chatFilter.rule.${r}.name`) })"
                  />
                  <Select
                    v-model="rules[r].unit"
                    :options="UNITS"
                    :option-label="(u: string) => t(`chatFilter.units.${u}`)"
                    :aria-label="t('chatFilter.unit', { name: t(`chatFilter.rule.${r}.name`) })"
                  />
                </template>
              </span>
              <ToggleSwitch disabled :aria-label="t('chatFilter.enabled', { name: t(`chatFilter.rule.${r}.name`) })" />
            </div>
            <template #hint>
              <i18n-t :keypath="`chatFilter.rule.${r}.hint`" tag="span" scope="global" class="limits">
                <template v-for="(_, k) in rules[r].limits" :key="k" #[k]>
                  <InputNumber
                    v-model="rules[r].limits[k]"
                    :min="1"
                    :max-fraction-digits="0"
                    :use-grouping="false"
                    input-class="num-input"
                    :aria-label="t(`chatFilter.limits.${r}.${k}`)"
                  />
                </template>
              </i18n-t>
            </template>
          </FormRow>
          <FormRow :label="t('chatFilter.exempt')" label-id="cf-exempt">
            <span class="with-button">
              <span>{{ t('chatFilter.exemptWho') }}</span>
              <Button :label="t('chatFilter.change')" text size="small" disabled />
            </span>
          </FormRow>
          <FormRow :label="t('chatFilter.automod')" label-id="cf-automod">
            <span class="with-button">
              <span>{{ t('chatFilter.automodWhere') }}</span>
              <Button :label="t('chatFilter.open')" text size="small" disabled />
            </span>
          </FormRow>
        </FormPanel>

        <div class="side">
          <section class="tbl-wrap" aria-labelledby="cf-terms">
            <div class="tbl-top">
              <h3 id="cf-terms" class="tbl-head">{{ t('chatFilter.terms') }}</h3>
              <Button :label="t('chatFilter.add')" icon="pi pi-plus" severity="secondary" disabled />
            </div>
            <p v-if="preview" class="chips">
              <Tag v-for="w in preview.terms" :key="w" :value="w" severity="secondary" />
              <span class="muted">{{ t('chatFilter.moreTerms', { n: preview.moreTerms }) }}</span>
            </p>
            <p v-else class="empty-cell">{{ t('chatFilter.noTerms') }}</p>
          </section>
          <section class="tbl-wrap" aria-labelledby="cf-urls">
            <h3 id="cf-urls" class="tbl-head">{{ t('chatFilter.urls') }}</h3>
            <p v-if="preview" class="chips">
              <Tag v-for="u in preview.allowedUrls" :key="u" :value="u" severity="secondary" />
            </p>
            <p v-else class="empty-cell">{{ t('chatFilter.noUrls') }}</p>
            <div class="tbl-foot">
              <InputText :placeholder="t('chatFilter.urlHint')" :aria-label="t('chatFilter.addUrl')" />
              <Button :label="t('chatFilter.addUrlButton')" severity="secondary" disabled />
            </div>
          </section>
          <p class="note">{{ t('chatFilter.urlNote') }}</p>
        </div>
      </div>

      <section class="tbl-wrap" aria-labelledby="cf-recent">
        <h3 id="cf-recent" class="tbl-head">{{ t('chatFilter.recent') }}</h3>
        <table v-if="preview" class="table">
          <thead>
            <tr>
              <th scope="col">{{ t('chatFilter.time') }}</th>
              <th scope="col">{{ t('chatFilter.viewer') }}</th>
              <th scope="col">{{ t('chatFilter.message') }}</th>
              <th scope="col">{{ t('chatFilter.ruleColumn') }}</th>
              <th scope="col">{{ t('chatFilter.actionColumn') }}</th>
              <th scope="col"><span class="sr-only">{{ t('chatFilter.revoke') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="r in preview.recent" :key="r.at + r.viewer">
              <td :data-label="t('chatFilter.time')" class="muted">{{ r.at }}</td>
              <td :data-label="t('chatFilter.viewer')">{{ r.viewer }}</td>
              <td :data-label="t('chatFilter.message')">{{ r.message }}</td>
              <td :data-label="t('chatFilter.ruleColumn')">{{ t(`chatFilter.rule.${r.rule}.name`) }}</td>
              <td :data-label="t('chatFilter.actionColumn')">
                {{
                  r.action === 'timeout'
                    ? t('chatFilter.timeoutFor', { action: t('chatFilter.actions.timeout'), n: r.duration, unit: t(`chatFilter.units.${r.unit}`) })
                    : t(`chatFilter.actions.${r.action}`)
                }}
              </td>
              <td class="end"><Button :label="t('chatFilter.revoke')" text size="small" disabled /></td>
            </tr>
          </tbody>
        </table>
        <div v-else class="empty"><i class="pi pi-shield" aria-hidden="true"></i><b>{{ t('chatFilter.noRecent') }}</b></div>
      </section>
      <p class="note">{{ t('chatFilter.scopes') }}</p>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import Tag from 'openvue/tag'
import ToggleSwitch from 'openvue/toggleswitch'
import { reactive, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'

const RULES = ['terms', 'links', 'repeats', 'emotes', 'caps', 'chars'] as const
const ACTIONS = ['delete', 'timeout', 'ban']
const UNITS = ['s', 'm', 'h', 'd']

const { t } = useI18n()
const preview = shallowRef<typeof import('./preview/chat')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/chat').then((m) => (preview.value = m))
// The prototype's defaults: repeats and repeated characters are timed out, the rest deleted.
const rule = (action: string, duration: number, unit: string, limits: Record<string, number> = {}) => ({ action, duration, unit, limits })
const rules = reactive({
  terms: rule('delete', 10, 'm'),
  links: rule('delete', 10, 'm'),
  repeats: rule('timeout', 1, 'm', { seconds: 30, times: 3 }),
  emotes: rule('delete', 10, 'm', { count: 15 }),
  caps: rule('delete', 10, 'm', { count: 10 }),
  chars: rule('timeout', 30, 's', { count: 12 }),
})
</script>

<style scoped>
.chat-filter {
  display: grid;
  gap: 1rem;
  max-width: 90rem;
}

.chips {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
  margin: 0;
  padding: 0.75rem;
}

.chat-filter .muted {
  color: var(--p-text-muted-color);
}

.chat-filter .end {
  text-align: end;
}

.chat-filter .tbl-wrap {
  margin-top: 0;
}

.split {
  display: grid;
  grid-template-columns: minmax(0, 1.4fr) minmax(min(20rem, 100%), 1fr);
  gap: 1rem;
  align-items: start;
}

.side {
  display: grid;
  gap: 1rem;
  min-width: 0;
}

.rule,
.with-button {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem 1rem;
}

.with-button {
  justify-content: flex-start;
}

.action,
.limits {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
}

.chat-filter :deep(.num-input) {
  width: 4rem;
}

.note {
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  /* The scope names are long words with no spaces. */
  overflow-wrap: anywhere;
}

@container view (max-width: 56rem) {
  .split {
    grid-template-columns: minmax(0, 1fr);
  }
}

/* A narrow panel (FormRow puts the label over the field): each rule's switch sits beside its name, the action on the
   line below, so the switch never wraps onto a line of its own. */
@container (max-width: 34rem) {
  /* .form-row too, to outrank FormRow's own one-column rule. */
  .form-row.rule-row {
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .rule-row :deep(.field),
  .rule {
    display: contents;
  }

  .rule > .p-toggleswitch {
    grid-area: 1 / 2;
  }

  .action,
  .rule-row :deep(.hint) {
    grid-column: 1 / -1;
  }
}
</style>
