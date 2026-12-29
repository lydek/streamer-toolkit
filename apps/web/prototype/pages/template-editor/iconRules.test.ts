// @vitest-environment jsdom
import { expect, it, vi } from 'vitest'
import { iconRules } from './iconRules'

it('makes the font\'s URL absolute, and passes over a style sheet it may not read, such as a browser extension\'s', () => {
  const extension = {
    get cssRules(): never {
      throw new DOMException('Cannot access rules', 'SecurityError')
    },
  }
  const icons = { href: 'http://localhost/a/icons.css', cssRules: [{ cssText: '@font-face { font-family: openicons; src: url("fonts/icons.woff2") format("woff2"); }' }, { cssText: '.pi { font-family: openicons; }' }, { cssText: '.other { color: red; }' }] }
  vi.spyOn(document, 'styleSheets', 'get').mockReturnValue([extension, icons] as unknown as StyleSheetList)
  expect(iconRules()).toBe('@font-face { font-family: openicons; src: url("http://localhost/a/fonts/icons.woff2") format("woff2"); }.pi { font-family: openicons; }')
})
