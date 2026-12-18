<template>
  <main>
    <div class="card">
      <span class="badge" aria-hidden="true"><i class="pi pi-exclamation-triangle"></i></span>
      <h1>{{ t('port.heading') }}</h1>
      <p>{{ t('port.explain') }}</p>
      <form @submit.prevent="retry">
        <div class="field">
          <label for="port">{{ t('port.label') }}</label>
          <input id="port" v-model.number="port" type="number" :min="PORT_MIN" :max="PORT_MAX" required />
        </div>
        <button type="submit" :disabled="busy">{{ t('port.retry') }}</button>
      </form>
      <p v-if="error" class="error" role="alert">{{ error }}</p>
    </div>
  </main>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { PORT_MAX, PORT_MIN } from '../ports'

const { t } = useI18n()

const port = ref(47811)
const busy = ref(false)
const error = ref('')

async function retry() {
  busy.value = true
  error.value = ''
  try {
    await invoke('retry_with_port', { port: port.value })
  } catch (code) {
    // Error codes come from the `retry_with_port` command.
    error.value = errorMessage(String(code))
  } finally {
    busy.value = false
  }
}
</script>

<!-- This page runs without the Host or OpenVue, so it carries the prototype's default colours itself. -->
<style>
:root {
  color-scheme: dark;
  font-family: 'Segoe UI', 'Microsoft JhengHei', sans-serif;
}

body {
  margin: 0;
  background: #070815;
  color: #fff;
  line-height: 1.5;
}
</style>

<style scoped>
main {
  display: grid;
  justify-items: center;
  padding: 8vh 1.25rem 1.5rem;
}

.card {
  display: grid;
  gap: 1.125rem;
  box-sizing: border-box;
  width: min(30rem, 100%);
  padding: 1.5rem;
  border-radius: 6px;
  background: #1c1e2c;
}

.badge {
  display: grid;
  place-items: center;
  width: 2.75rem;
  height: 2.75rem;
  border-radius: 6px;
  background: #3b3629;
  color: #facc15;
  font-size: 1.25rem;
}

h1 {
  margin: 0;
  font-size: 1.375rem;
}

p {
  margin: 0;
}

form {
  display: grid;
  gap: 1.125rem;
  justify-items: start;
}

.field {
  display: grid;
  gap: 0.25rem;
}

label {
  color: #cfd3e7;
  font-size: 0.875rem;
}

input {
  box-sizing: border-box;
  width: 10rem;
  max-width: 100%;
  padding: 0.5rem 0.75rem;
  border: 1px solid #6e7183;
  border-radius: 6px;
  background: #070815;
  color: inherit;
  font: inherit;
}

input:focus-visible {
  outline: 2px solid #d8b7ff;
  outline-offset: 1px;
}

button {
  padding: 0.5rem 0.875rem;
  border: 0;
  border-radius: 6px;
  background: #d8b7ff;
  color: #1a1030;
  font: inherit;
  font-weight: 600;
  cursor: pointer;
}

button:focus-visible {
  outline: 2px solid #fff;
  outline-offset: 2px;
}

button:disabled {
  opacity: 0.6;
  cursor: default;
}

.error {
  color: #f87171;
}
</style>
