// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import { HOME_DRAWER } from './homeDrawer'
import type { LiveState } from './liveState'
import ShoutoutDrawer from './ShoutoutDrawer.vue'
import { setTwitchOverview } from './status'
import { testRouter } from './testRouter'
import { SCOPES } from './twitch'

const t = i18n.global.t
const notify = vi.fn()
const signIn = (scopes: string[]) =>
  setTwitchOverview({ client_id: 'cid', eventsub_connected: true, irc_connected: false, scopes, status: { state: 'signed_in', user_id: '1', login: 'kai', display_name: 'Kai' } } as never)

function open() {
  return mount(ShoutoutDrawer, {
    props: { title: '推薦頻道', live: { status: 'open', lastSeq: 1, clip: { state: 'estimated_playing', clip: null, sessionId: null } } as LiveState },
    global: {
      plugins: [testRouter(), i18n, OpenVue],
      provide: { [HOME_DRAWER as symbol]: { notice: ref(), busy: ref(false), run: (action: () => Promise<unknown>) => action(), notify, failed: vi.fn() } },
      stubs: { AppDrawer: { template: '<div><slot name="now" /></div>' } },
    },
  })
}

beforeEach(() => signIn([SCOPES.shoutouts]))
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  notify.mockReset()
  setTwitchOverview(undefined)
})

it('recommends a channel and says what came of it, a refused shoutout included', async () => {
  const answer = (shoutoutError: string | null, clip: unknown, clipError: string | null = null) =>
    Promise.resolve({ data: { shoutout: { shoutoutError, clip }, clipError, notRecorded: false }, response: new Response(null, { status: 200 }) })
  const post = vi.spyOn(client, 'POST')
  const w = open()
  expect(w.text()).toContain(t('shoutouts.state.estimated_playing'))
  const send = async () => {
    await w.get('input').setValue(' nightowl ')
    await w.get('form').trigger('submit')
    await flushPromises()
  }
  post.mockReturnValueOnce(answer(null, { id: 'c' }) as never)
  await send()
  expect(post).toHaveBeenLastCalledWith('/api/admin/shoutouts', { body: { channel: 'nightowl' } })
  expect(notify).toHaveBeenLastCalledWith(t('shoutouts.sentClip'), false)
  expect(w.get('input').element.value).toBe('')

  post.mockReturnValueOnce(answer('shoutout.cooldown', { id: 'c' }) as never)
  await send()
  expect(notify).toHaveBeenLastCalledWith(`${t('shoutouts.notSentReason', { reason: errorMessage('shoutout.cooldown') })} ${t('shoutouts.clipQueued')}`, true)
})

it('says that it only plays the clip without the shoutout permission', () => {
  signIn([])
  const w = open()
  expect(w.get('button[type="submit"]').text()).toBe(t('shoutouts.clipOnly'))
  expect(w.text()).toContain(t('shoutouts.noScope'))
})

it('keeps a channel typed while the last one is on its way', async () => {
  let done!: (answer: unknown) => void
  vi.spyOn(client, 'POST').mockReturnValueOnce(new Promise((resolve) => (done = resolve)) as never)
  const w = open()
  await w.get('input').setValue('first')
  await w.get('form').trigger('submit')
  await w.get('input').setValue('second')
  done({ data: { shoutout: { shoutoutError: null, clip: null }, clipError: null, notRecorded: false }, response: new Response(null, { status: 200 }) })
  await flushPromises()
  expect(notify).toHaveBeenLastCalledWith(t('shoutouts.sent'), false)
  expect(w.get('input').element.value).toBe('second')
})
