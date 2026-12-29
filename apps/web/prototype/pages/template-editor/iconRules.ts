let found = ''

/** The icon font, which the canvas frame's own document does not have: only those rules, with their URLs made absolute.
 *  Read once: it goes through every rule of the page. */
export function iconRules() {
  if (found) return found
  for (const sheet of document.styleSheets) {
    let rules: CSSRuleList
    try {
      rules = sheet.cssRules
    } catch {
      continue // Another origin's, such as one a browser extension adds: it may not be read, and it is not the icons.
    }
    for (const rule of rules) {
      if (!/^(@font-face[^}]*openicons|\.pi\b)/i.test(rule.cssText)) continue
      found += rule.cssText.replace(/url\("([^"]+)"\)/g, (_, url: string) => `url("${new URL(url, sheet.href ?? document.baseURI).href}")`)
    }
  }
  return found
}
