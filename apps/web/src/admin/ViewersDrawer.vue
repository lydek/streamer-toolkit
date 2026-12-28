<template>
  <AppDrawer id="viewers" :title="title" full-page="/viewers">
    <template #now>
      <LoadFailed v-if="viewers.state === 'failed'" :message="t('viewers.newFailed')" @retry="onRetry" />
      <p v-else-if="viewers.state === 'loading'">{{ t('app.loading') }}</p>
      <ShownList v-else-if="viewers.state === 'ready'" :items="viewers.items" :label="t('viewers.search')" :text="(v) => `${v.display_name} ${v.login}`">
        <template #head>
          <h4>{{ t('viewers.newToday') }}</h4>
        </template>
        <template #default="{ items }">
          <p v-if="!viewers.items.length" class="muted">{{ t('viewers.noneNew') }}</p>
          <ul v-else class="new-viewers">
            <li v-for="v in items" :key="v.twitch_user_id">
              <ViewerAvatar class="avatar" :name="v.display_name" :url="v.avatar_url ?? undefined" />
              <span class="who">{{ v.display_name }} <span v-if="v.first_chat" class="muted">{{ t('chat.firstChat') }}</span></span>
              <time class="muted" :datetime="v.first_seen_at">{{ formatClock(v.first_seen_at) }}</time>
            </li>
          </ul>
        </template>
      </ShownList>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { formatClock } from '../format'
import AppDrawer from './AppDrawer.vue'
import type { useHomeData } from './homeData'
import LoadFailed from './LoadFailed.vue'
import ShownList from './ShownList.vue'
import ViewerAvatar from './ViewerAvatar.vue'

/** `viewers`: who was first seen today, the latest first. */
defineProps<{ title: string; viewers: ReturnType<typeof useHomeData>['newViewers']['value']; onRetry: () => unknown }>()
const { t } = useI18n()
</script>

<style scoped>
h4 {
  margin: 0;
}

.new-viewers {
  display: grid;
  gap: 0.375rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.new-viewers li {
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
