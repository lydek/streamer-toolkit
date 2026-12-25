// @vitest-environment jsdom
import { enableAutoUnmount, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeAll, expect, it, vi } from 'vitest'
import { type Component, defineComponent, nextTick, ref } from 'vue'
import { i18n } from '../i18n'
import ShownList from './ShownList.vue'

beforeAll(() => {
  // OpenVue's Select reads it.
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
})
enableAutoUnmount(afterEach)
const t = i18n.global.t
const names = (n: number) => Array.from({ length: n }, (_, i) => `歌${String(i).padStart(2, '0')}`)

// `more`, a queue: its first rows with a way to the rest. Without it a list is paged (below).
function list(n: number, more = true) {
  const items = ref(names(n))
  const kept = ref('')
  const shown = ref<{ reveal: (match: (item: string) => boolean) => void }>()
  const wrapper = mount(
    defineComponent({
      components: { ShownList: ShownList as unknown as Component },
      setup: () => ({ items, kept, shown, more, text: (s: string) => s }),
      template: `
        <ShownList ref="shown" v-slot="{ items: rows }" :more="more" :items="items" label="搜尋歌" :text="text" :keep="(s) => s === kept">
          <ul><li v-for="r in rows" :key="r">{{ r }}</li></ul>
        </ShownList>`,
    }),
    { global: { plugins: [i18n, OpenVue] } },
  )
  return { wrapper, items, kept, shown, rows: () => wrapper.findAll('li').map((li) => li.text()) }
}

it('draws a short list whole, with no button and no search box', () => {
  const { wrapper, rows } = list(10)
  expect(rows()).toEqual(names(10))
  expect(wrapper.find('button').exists()).toBe(false)
  expect(wrapper.find('input').exists()).toBe(false)
})

it('draws the first 10 of a longer list and opens the rest from a button that says how many there are', async () => {
  const { wrapper, rows } = list(15)
  expect(rows()).toEqual(names(10))
  expect(wrapper.find('input').exists()).toBe(false)
  const button = wrapper.get('button')
  expect(button.text()).toBe(t('shownList.all', { n: 15 }))
  expect(button.attributes('aria-expanded')).toBe('false')
  await button.trigger('click')
  expect(rows()).toEqual(names(15))
  expect(button.attributes('aria-expanded')).toBe('true')
  expect(button.text()).toBe(t('shownList.less'))
  await button.trigger('click')
  expect(rows()).toEqual(names(10))
})

it('adds a named search box above 15 items, which reaches the rows not drawn', async () => {
  const { wrapper, rows } = list(25)
  const box = wrapper.get('input[type="search"]')
  expect(box.attributes('aria-label')).toBe('搜尋歌')
  await box.setValue('歌24')
  expect(rows()).toEqual(['歌24'])
  expect(wrapper.find('button').exists()).toBe(false)
  await box.setValue('沒有這首')
  expect(rows()).toEqual([])
  expect(wrapper.get('[role="status"]').text()).toBe(t('shownList.none'))
  await box.setValue('歌1')
  expect(rows()).toEqual(names(25).filter((s) => s.includes('歌1')))
})

it('keeps the box while it holds text, also once deletions take the list under the threshold', async () => {
  const { wrapper, items } = list(16)
  await wrapper.get('input').setValue('歌')
  items.value = names(12)
  await nextTick()
  expect(wrapper.find('input').exists()).toBe(true)
})

it('always draws a kept item, in its place', async () => {
  const { wrapper, kept, rows } = list(25)
  kept.value = '歌20'
  await nextTick()
  expect(rows()).toEqual([...names(10), '歌20'])
  await wrapper.get('input').setValue('歌03')
  expect(rows()).toEqual(['歌03', '歌20'])
})

it('opens a long list a step at a time, and collapses from the heading row', async () => {
  const { wrapper, rows } = list(130)
  const more = wrapper.get('.shown-more button')
  expect(more.text()).toBe(t('shownList.more', { n: 50 }))
  expect(wrapper.find('.shown-less').exists()).toBe(false)
  await more.trigger('click')
  expect(rows()).toHaveLength(60)
  await more.trigger('click')
  expect(rows()).toHaveLength(110)
  expect(more.text()).toBe(t('shownList.all', { n: 130 }))
  await more.trigger('click')
  expect(rows()).toHaveLength(130)
  expect(more.text()).toBe(t('shownList.less'))
  await wrapper.get('.shown-head .shown-less').trigger('click')
  expect(rows()).toHaveLength(10)
  expect(wrapper.find('.shown-less').exists()).toBe(false)
})

it('offers to collapse a partly opened list, and starts over on a new search', async () => {
  const { wrapper, rows } = list(130)
  await wrapper.get('.shown-more button').trigger('click')
  expect(wrapper.findAll('.shown-more button').map((b) => b.text())).toEqual([t('shownList.more', { n: 50 }), t('shownList.less')])
  await wrapper.get('input').setValue('歌')
  expect(rows()).toHaveLength(10)
})

it('reveals an item far down on its own, without drawing the rows above it', async () => {
  const { wrapper, shown, rows } = list(130)
  shown.value!.reveal((s) => s === '歌125')
  await nextTick()
  expect(rows()).toEqual([...names(10), '歌125'])
  await wrapper.get('input').setValue('歌')
  expect(rows()).toEqual(names(10))
})

it('reveals an item past the first rows, clearing the search', async () => {
  const { wrapper, shown, rows } = list(25)
  shown.value!.reveal((s) => s === '歌05')
  await nextTick()
  expect(rows()).toEqual(names(10))
  await wrapper.get('input').setValue('歌03')
  shown.value!.reveal((s) => s === '歌24')
  await nextTick()
  expect(rows()).toEqual(names(25))
  expect(wrapper.get<HTMLInputElement>('input').element.value).toBe('')
})

const paged = (n: number) => {
  const l = list(n, false)
  const pick = (what: 'size' | 'jump', value: number) =>
    l.wrapper.findAllComponents({ name: 'Select' }).find((s) => s.attributes(`data-page-${what}`) !== undefined)!.vm.$emit('update:modelValue', value)
  return { ...l, pick, next: () => l.wrapper.get('[data-page="1"]').trigger('click') }
}

it('pages: draws a list of ten whole, with no pager', () => {
  const { wrapper, rows } = paged(10)
  expect(rows()).toEqual(names(10))
  expect(wrapper.find('nav').exists()).toBe(false)
})

it('pages: turns a longer list ten rows at a time, and draws more a page when asked', async () => {
  const { wrapper, rows, next, pick } = paged(30)
  expect(rows()).toEqual(names(10))
  expect(wrapper.find('.shown-more').exists()).toBe(false)
  await next()
  expect(rows()).toEqual(names(30).slice(10, 20))
  pick('jump', 2)
  await nextTick()
  expect(rows()).toEqual(names(30).slice(20))
  pick('size', 25)
  await nextTick()
  expect(rows()).toEqual(names(25))
})

it('pages: searches every page, from the first page of what it finds', async () => {
  const { wrapper, rows, next } = paged(30)
  await next()
  await wrapper.get('input').setValue('歌2')
  expect(rows()).toEqual(names(30).slice(20))
  expect(wrapper.find('nav').exists()).toBe(false)
  await wrapper.get('input').setValue('歌')
  expect(rows()).toEqual(names(10))
})

it('pages: goes back a page when the last row of the last one is deleted', async () => {
  const { items, rows, pick } = paged(21)
  pick('jump', 2)
  await nextTick()
  expect(rows()).toEqual(['歌20'])
  items.value = names(20)
  await nextTick()
  expect(rows()).toEqual(names(20).slice(10))
  // One that comes later does not take the reader forward again.
  items.value = names(21)
  await nextTick()
  expect(rows()).toEqual(names(21).slice(10, 20))
})

it('pages: always draws a kept item, in its place', async () => {
  const { kept, rows } = paged(30)
  kept.value = '歌20'
  await nextTick()
  expect(rows()).toEqual([...names(10), '歌20'])
})

it('pages: turns to a revealed item, also one that arrives later, unless the reader turned the page meanwhile', async () => {
  const { wrapper, items, shown, rows, next } = paged(30)
  await wrapper.get('input').setValue('歌03')
  shown.value!.reveal((s) => s === '歌24')
  await nextTick()
  expect(wrapper.get<HTMLInputElement>('input').element.value).toBe('')
  expect(rows()).toEqual(names(30).slice(20))

  shown.value!.reveal((s) => s === '歌30')
  await nextTick()
  expect(rows()).toEqual(names(30).slice(20))
  items.value = names(31)
  await nextTick()
  expect(rows()).toEqual(['歌30'])

  shown.value!.reveal((s) => s === '歌31')
  await wrapper.get('[data-page="-1"]').trigger('click')
  items.value = names(32)
  await nextTick()
  expect(rows()).toEqual(names(30).slice(20))
  await next()
  expect(rows()).toEqual(['歌30', '歌31'])
})

it('pages: hands back what is drawn beside the pages, searched with them', async () => {
  const beside = names(6).map((s) => `旁${s}`)
  const wrapper = mount(ShownList as unknown as Component, {
    props: { items: names(12), beside, label: '列', text: (s: string) => s },
    slots: { default: (p: { items: string[]; matched: number; beside: string[] }) => `${p.items.length}/${p.matched}+${p.beside.join()}` },
    global: { plugins: [i18n, OpenVue] },
  })
  expect(wrapper.text()).toContain(`10/12+${beside.join()}`)
  await wrapper.get('input').setValue('歌05')
  expect(wrapper.text()).toContain('1/1+旁歌05')
  // A match beside the pages is a match: nothing says there is none.
  await wrapper.get('input').setValue('旁')
  expect(wrapper.text()).toContain('0/0+')
  expect(wrapper.find('[role="status"]').exists()).toBe(false)
})

// A `whole` list: every row drawn, searched, with the skip link; what the pages with pinned table headings use.
const wholeNames = (n: number) => Array.from({ length: n }, (_, i) => `列${String(i).padStart(2, '0')}`)

function whole(n: number) {
  const items = ref(wholeNames(n))
  const found = ref<{ reveal: () => void }>()
  const wrapper = mount(
    defineComponent({
      components: { ShownList: ShownList as unknown as Component },
      setup: () => ({ items, found, text: (s: string) => s }),
      template: `
        <ShownList ref="found" v-slot="{ items: rows }" whole skip :items="items" label="搜尋列" :text="text">
          <ul><li v-for="r in rows" :key="r">{{ r }}</li></ul>
        </ShownList>`,
    }),
    { attachTo: document.body, global: { plugins: [i18n, OpenVue] } },
  )
  return { wrapper, items, found, rows: () => wrapper.findAll('li').map((li) => li.text()) }
}

it('whole: draws a list of fifteen whole, with no search box and no skip link', () => {
  const { wrapper, rows } = whole(15)
  expect(rows()).toEqual(wholeNames(15))
  expect(wrapper.find('input').exists()).toBe(false)
  expect(wrapper.find('a').exists()).toBe(false)
})

it('whole: draws a longer list whole too, and searches it', async () => {
  const { wrapper, rows } = whole(40)
  expect(rows()).toEqual(wholeNames(40))
  const box = wrapper.get('input[type="search"]')
  await box.setValue('列39')
  expect(rows()).toEqual(['列39'])
  await box.setValue('沒有這列')
  expect(rows()).toEqual([])
  expect(wrapper.get('[role="status"]').text()).toBe(t('shownList.none'))
})

it('whole: clears the search on reveal', async () => {
  const { wrapper, found, rows } = whole(20)
  await wrapper.get('input').setValue('列03')
  found.value!.reveal()
  await nextTick()
  expect(rows()).toEqual(wholeNames(20))
})

it('whole: moves the focus past the rows from the skip link', async () => {
  const { wrapper } = whole(20)
  const link = wrapper.get('a')
  expect(link.text()).toBe(t('shownList.skip'))
  await link.trigger('click')
  const end = document.activeElement
  expect(end?.textContent).toBe(t('shownList.end'))
  expect(end!.compareDocumentPosition(wrapper.get('ul').element) & Node.DOCUMENT_POSITION_PRECEDING).toBeTruthy()
})

it('draws no search box with `noSearch`, and keeps the skip link', () => {
  const wrapper = mount(ShownList as unknown as Component, {
    props: { items: names(25), label: '列', text: (s: string) => s, whole: true, skip: true, noSearch: true },
    global: { plugins: [i18n, OpenVue] },
  })
  expect(wrapper.find('input').exists()).toBe(false)
  expect(wrapper.get('.skip-list').text()).toBe(t('shownList.skip'))
})
