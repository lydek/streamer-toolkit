<template>
  <AppDrawer id="viewers" :title="title" full-page="/viewers">
    <template #now>
      <InputText v-model="search" type="search" :placeholder="t('appBar.drawer.searchViewers')" :aria-label="t('appBar.drawer.searchViewers')" />
      <h4>{{ t('appBar.drawer.newViewers') }}</h4>
      <p v-if="!shown.length" class="muted">{{ t('appBar.drawer.noViewers') }}</p>
      <ul v-else class="list">
        <li v-for="v in shown" :key="v.name">
          <ViewerAvatar class="avatar" :name="v.name" />
          <span class="who">{{ v.name }} <span v-if="v.first" class="muted">{{ t('appBar.drawer.firstChat') }}</span></span>
          <span class="muted">{{ v.at }}</span>
        </li>
      </ul>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import InputText from 'openvue/inputtext'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import ViewerAvatar from '../../../src/admin/ViewerAvatar.vue'
import { NEW_VIEWERS } from './demo'

defineProps<{ title: string }>()
const { t } = useI18n()
const search = ref('')
const shown = computed(() => NEW_VIEWERS.filter((v) => v.name.includes(search.value.trim())))
</script>

<style scoped>
h4 {
  margin: 0.75rem 0 0.375rem;
}

.list {
  display: grid;
  gap: 0.375rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.list li {
  display: flex;
  align-items: center;
  gap: 0.625rem;
}

.avatar {
  --avatar-size: 1.75rem;
}

.who {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}
</style>
