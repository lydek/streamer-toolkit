// @vitest-environment jsdom
import { enableAutoUnmount, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it } from 'vitest'
import { COMMAND_VARS } from './botVars'
import { i18n } from '../i18n'
import VarHelp from './VarHelp.vue'

enableAutoUnmount(afterEach)

it('explains every variable a command can use, under both its names', () => {
  const w = mount(VarHelp, { props: { id: 'h' }, global: { plugins: [i18n, OpenVue] } })
  expect(w.findAll('dt')).toHaveLength(COMMAND_VARS.length)
  expect(w.findAll('dt code').map((c) => c.text()).slice(0, 2)).toEqual(['{觀眾}', '{user}'])
  expect(w.get('.var-help-open').attributes('popovertarget')).toBe('h')
})
