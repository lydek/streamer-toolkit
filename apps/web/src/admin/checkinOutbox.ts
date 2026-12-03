import { type Ref, onScopeDispose, computed, shallowRef, watch } from 'vue'
import type { Incoming } from '../overlay/chat/chat'
import { type Schemas, api, client } from './api'

/*
 * The check-in outbox (backlog while paused, redemptions that kept failing), shared by 設定 › 功能 › 打卡, the check-in
 * drawer (both through CheckinOutbox.vue) and the home page's 待處理. The Host pushes it as `checkin.outbox`; the app
 * bar hands each one over (`acceptOutbox`), so nobody asks again.
 */
const outbox = shallowRef<Schemas['CheckinOutbox']>()
const shown = computed(() => outbox.value)
let reading: Promise<Schemas['CheckinOutbox']> | undefined
let reads = 0

/**
 * Reads the outbox now. Readers share the read in flight; `fresh` starts a new one (after a retry or skip, the read in
 * flight may predate it), and only the latest read is shown.
 */
export function loadOutbox(fresh = false): Promise<Schemas['CheckinOutbox']> {
  if (reading && !fresh) return reading
  const mine = ++reads
  const read: Promise<Schemas['CheckinOutbox']> = api(client.GET('/api/admin/checkin/outbox'))
    .then((o) => {
      if (mine === reads) outbox.value = o
      return o
    })
    .finally(() => {
      if (reading === read) reading = undefined
    })
  reading = read
  return read
}

/** Takes `checkin.outbox` from the admin socket (its snapshot after every reconnect too); a read in flight loses to it. */
export function acceptOutbox(msg: Incoming) {
  const pushed = msg.type === 'snapshot' ? msg.payload['checkin.outbox']?.at(-1)?.payload : msg.type === 'checkin.outbox' ? msg.payload : undefined
  if (!pushed) return
  reads++
  outbox.value = pushed
}

/** The shared outbox while `wanted` is true (e.g. while the check-in module is on): read once, then pushed. */
export function useCheckinOutbox(wanted: () => boolean = () => true): { outbox: Readonly<Ref<Schemas['CheckinOutbox'] | undefined>> } {
  const stop = watch(
    wanted,
    (want) => {
      if (want && !outbox.value) void loadOutbox().catch(() => {})
    },
    { immediate: true },
  )
  onScopeDispose(stop)
  return { outbox: shown }
}
