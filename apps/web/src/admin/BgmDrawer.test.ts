// @vitest-environment jsdom
import { enableAutoUnmount, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { i18n } from '../i18n'
import BgmDrawer from './BgmDrawer.vue'
import { HOME_DRAWER } from './homeDrawer'
import { testRouter } from './testRouter'

const t = i18n.global.t
enableAutoUnmount(afterEach)

const rule = (id: string, scenes: string[], playlist: string | null, more = {}) => ({
  id, name: id, scenes, playlist, enabled: true, autoplay: true, shuffle: false, stop_on_leave: true, volume: 50, ...more,
})
const rows = (rules: unknown[], playing?: string, state = 'playing', onAir = true) =>
  mount(BgmDrawer, {
    props: {
      title: '背景音樂',
      live: { bgm: { payload: { state, onAir, rule: playing ? { id: playing, name: playing } : null } } } as never,
      playlists: [{ id: 'calm', name: '輕音樂', tracks: [], used_by: [] }],
      rules: rules as never,
    },
    global: {
      plugins: [testRouter(), i18n, OpenVue],
      provide: { [HOME_DRAWER as symbol]: { notice: ref(), busy: ref(false), run: vi.fn(), notify: vi.fn(), failed: vi.fn() } },
      stubs: { AppDrawer: { template: '<div><slot name="now" /></div>' }, MusicPlayer: true },
    },
  })
    .findAll('.rules li')
    .map((li) => li.text().replace(/\s+/g, ' '))

it('lists which scenes play what, and which one is playing', () => {
  const rules = [
    rule('a', ['開場', '休息'], 'calm'),
    rule('b', ['遊戲'], 'calm', { autoplay: false }),
    rule('c', ['雜談'], null),
    rule('d', ['結尾'], 'calm'),
    rule('off', ['舊的'], 'calm', { enabled: false }),
    rule('new', [], 'calm'),
  ]
  expect(rows(rules, 'd')).toEqual([
    `開場、休息 → 輕音樂${t('music.rules.autoplay')}`,
    '遊戲 → 輕音樂',
    `雜談 → ${t('music.rules.silent')}`,
    `結尾 → 輕音樂${t('music.rules.playing')}`,
  ])
})

it('keeps the one playing among the first rows', () => {
  const many = Array.from({ length: 14 }, (_, i) => rule(`r${i}`, [`場景 ${i}`], 'calm'))
  const shown = rows(many, 'r13')
  expect(shown).toHaveLength(10)
  expect(shown.at(-1)).toContain('場景 13')
})

it.each([['paused', true], ['playing', false]])('marks none as playing while its music is not heard (%s, overlay on air: %s)', (state, onAir) => {
  expect(rows([rule('a', ['開場'], 'calm')], 'a', state, onAir)).toEqual([`開場 → 輕音樂${t('music.rules.autoplay')}`])
})
