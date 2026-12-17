// @vitest-environment jsdom
import { enableAutoUnmount, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it } from 'vitest'
import { type Component, defineComponent, nextTick, ref } from 'vue'
import { i18n } from '../i18n'
import SearchedList from './SearchedList.vue'

enableAutoUnmount(afterEach)
const t = i18n.global.t
const names = (n: number) => Array.from({ length: n }, (_, i) => `列${String(i).padStart(2, '0')}`)

function list(n: number) {
  const items = ref(names(n))
  const found = ref<{ reveal: () => void }>()
  const wrapper = mount(
    defineComponent({
      components: { SearchedList: SearchedList as unknown as Component },
      setup: () => ({ items, found, text: (s: string) => s }),
      template: `
        <SearchedList ref="found" v-slot="{ items: rows }" skip :items="items" label="搜尋列" :text="text">
          <ul><li v-for="r in rows" :key="r">{{ r }}</li></ul>
        </SearchedList>`,
    }),
    { attachTo: document.body, global: { plugins: [i18n, OpenVue] } },
  )
  return { wrapper, items, found, rows: () => wrapper.findAll('li').map((li) => li.text()) }
}

it('draws a list of fifteen whole, with no search box and no skip link', () => {
  const { wrapper, rows } = list(15)
  expect(rows()).toEqual(names(15))
  expect(wrapper.find('input').exists()).toBe(false)
  expect(wrapper.find('a').exists()).toBe(false)
})

it('draws a longer list whole too, and searches it', async () => {
  const { wrapper, rows } = list(40)
  expect(rows()).toEqual(names(40))
  const box = wrapper.get('input[type="search"]')
  await box.setValue('列39')
  expect(rows()).toEqual(['列39'])
  await box.setValue('沒有這列')
  expect(rows()).toEqual([])
  expect(wrapper.get('[role="status"]').text()).toBe(t('shownList.none'))
})

it('clears the search on reveal', async () => {
  const { wrapper, found, rows } = list(20)
  await wrapper.get('input').setValue('列03')
  found.value!.reveal()
  await nextTick()
  expect(rows()).toEqual(names(20))
})

it('moves the focus past the rows from the skip link', async () => {
  const { wrapper } = list(20)
  const link = wrapper.get('a')
  expect(link.text()).toBe(t('shownList.skip'))
  await link.trigger('click')
  const end = document.activeElement
  expect(end?.textContent).toBe(t('shownList.end'))
  expect(end!.compareDocumentPosition(wrapper.get('ul').element) & Node.DOCUMENT_POSITION_PRECEDING).toBeTruthy()
})
