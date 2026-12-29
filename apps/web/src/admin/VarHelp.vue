<template>
  <!-- What the variables of a command's reply give. A popover: it lies over the dialog and moves nothing. -->
  <Button type="button" class="var-help-open" icon="pi pi-question-circle" size="small" text :label="t('bot.commands.help.title')" v-bind="{ popovertarget: id }" />
  <div :id="id" v-bind="{ popover: 'auto' }" class="var-help" role="dialog" :aria-labelledby="`${id}-title`">
    <header>
      <h2 :id="`${id}-title`">{{ t('bot.commands.help.title') }}</h2>
      <Button type="button" icon="pi pi-times" severity="secondary" text :aria-label="t('bot.commands.help.close')" v-bind="{ popovertarget: id, popovertargetaction: 'hide' }" />
    </header>
    <dl>
      <div v-for="v in COMMAND_VARS" :key="v">
        <!-- The Chinese name the chips insert, and the English one that works as well. -->
        <dt><code>{{ token(v) }}</code><code class="en">{{ token(v).replace(VAR_NAMES[v], v) }}</code></dt>
        <dd>{{ t(`bot.commands.help.vars.${v}`, { max: limits.chat.messageMax }) }}</dd>
      </div>
    </dl>
    <p>{{ t('bot.commands.help.lines', { max: limits.chat.messageMax }) }}</p>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useI18n } from 'vue-i18n'
import { COMMAND_VARS, VAR_NAMES, token } from './botVars'
import limits from '../api/limits.json'

defineProps<{ id: string }>()
const { t } = useI18n()
</script>

<style scoped>
.var-help {
  width: min(36rem, calc(100vw - 2rem));
  max-height: 80dvh;
  overflow-y: auto;
  padding: 1rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: var(--p-content-border-radius);
  background: var(--p-content-background);
  color: var(--p-text-color);
  box-shadow: 0 0.5rem 2rem rgb(0 0 0 / 0.5);
  /* Copyable: an example is there to be copied. */
  user-select: text;
}

header {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

h2 {
  margin: 0;
  font-size: 1.125rem;
}

dl {
  margin: 0.5rem 0;
}

dl > div {
  display: grid;
  grid-template-columns: minmax(0, 11rem) minmax(0, 1fr);
  gap: 0.25rem 1rem;
  padding: 0.5rem 0;
  border-top: 1px solid var(--p-content-border-color);
}

dt {
  display: grid;
  align-content: start;
  overflow-wrap: anywhere;
}

dd,
p {
  white-space: pre-line;
}

dd {
  margin: 0;
}

.en,
p {
  color: var(--p-text-muted-color);
}

@media (max-width: 480px) {
  dl > div {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
