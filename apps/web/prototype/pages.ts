// One folder per page under pages/: adding a page only adds files, so parallel branches never meet in a shared list.
import type { RouteComponent, Router } from 'vue-router'

/** pages/<name>/page.json (upstream.mjs checks its shape). */
export interface PageMeta {
  /** Absent: the folder only holds copies that replace app files. */
  route?: string
  /** Where the design ends up: moved back into the app, kept as a prototype-only feature, or thrown away. */
  fate: 'app' | 'prototype' | 'discard'
  /** Files copied from the app: name in this folder, and the repo path it came from. */
  copies?: Record<string, string>
  /** For each copy, what the prototype has that the app does not. Once the app has it too, the copy goes. */
  ahead?: Record<string, string>
}

export interface Page {
  dir: string
  meta: PageMeta
  component?: () => Promise<RouteComponent>
}

type Node = Record<string, unknown>
// A compiled message is an object too; only it has a numeric node type.
const isGroup = (v: unknown): v is Node =>
  typeof v === 'object' && v !== null && !Array.isArray(v) && typeof (v as Node).type !== 'number' && typeof (v as Node).t !== 'number'

/** A page's strings over the app's: each text replaces the whole text. A deep merge would keep parts of the old one. */
export function overlayMessages(base: Node, own: Node): Node {
  const out = { ...base }
  for (const [key, value] of Object.entries(own)) out[key] = isGroup(value) && isGroup(out[key]) ? overlayMessages(out[key], value) : value
  return out
}

/** Puts each page on its route: instead of the app's component when the app has the route, as a new one when not. */
export function addPages(router: Router, pages: Page[]) {
  const taken = new Map<string, string>()
  for (const { dir, meta, component } of pages) {
    const { route } = meta
    if (route === undefined) continue
    if (!component) throw new Error(`prototype: ${dir} has no Page.vue`)
    const other = taken.get(route)
    if (other) throw new Error(`prototype: ${dir} and ${other} both take ${route}`)
    taken.set(route, dir)
    const existing = router.getRoutes().find((r) => r.path === route)
    if (existing) existing.components = { default: component }
    // A copy whose route is gone would otherwise turn into a second page without anyone noticing.
    else if (meta.copies?.['Page.vue']) throw new Error(`prototype: ${dir} copies a page, but the app has no route ${route}`)
    else router.addRoute({ path: route, component })
  }
}
