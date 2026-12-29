// 設定檔, and the shortcuts and unused services they go with. The profile in use is what the pages show now; the others
// keep theirs until switched to, as on the Host.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { at, grow, name } from '../../many'
import { homeTiles, modules } from '../_shell/fake'
import { sceneRules } from '../music/fake'

type S = components['schemas']
type Held = Omit<S['ProfileView'], 'name' | 'active'>

let services: S['ServiceUse'] | null = null

const key = (id: string, combo: string, action: S['HotkeyAction']): S['HotkeyView'] => ({ id, combo, action, taken: false })
let bindings: S['HotkeyView'][] = grow([
  key('h1', 'Ctrl+Alt+1', { kind: 'scene', scene: '休息中' }),
  key('h2', 'Ctrl+Alt+P', { kind: 'bgmToggle' }),
  // Another program holds this one, and the last press of the scene shortcut below failed.
  { ...key('h3', 'Ctrl+Alt+N', { kind: 'bgmNext' }), taken: true },
  key('h4', 'Ctrl+Alt+D', { kind: 'counterUp', counter: 'c1' }),
  { ...key('h5', 'Ctrl+Alt+9', { kind: 'scene', scene: '結尾' }), failed: 'obs.not_connected' },
  key('h6', 'Ctrl+Alt+S', { kind: 'soundPlay', sound: 'cheer' }),
  key('h7', 'Ctrl+Alt+R', { kind: 'rewardsPause' }),
], Infinity, (i) => key(`h${i + 1}`, `Ctrl+Alt+Shift+F${i}`, i % 2 ? { kind: 'scene', scene: name(i) } : { kind: 'counterDown', counter: 'c2' }))
let enabled = true
let unlock = 'Ctrl+Shift+L'
let nextKey = bindings.length + 1
const hotkeys = (): S['HotkeysView'] => ({ bindings, enabled, unlock: { combo: unlock, taken: false } })
const plain = ({ id, combo, action }: S['HotkeyView']): S['Hotkey'] => ({ id, combo, action })

/** What the pages show now, as the profile in use holds it. */
const current = (): Held => ({
  disabled_modules: modules.filter((m) => !m.enabled).map((m) => m.id),
  home_tiles_before: homeTiles.get('before') ?? null,
  home_tiles: homeTiles.get('live') ?? null,
  home_tiles_after: homeTiles.get('after') ?? null,
  hotkeys: bindings.map(plain),
  bgm_scene_rules: sceneRules.get(),
})
const held = (disabled_modules: string[], keys: number, rules: string[], home_tiles: string[] | null = null): Held => ({
  disabled_modules, home_tiles, home_tiles_before: null, home_tiles_after: null,
  hotkeys: bindings.slice(0, keys).map(plain),
  bgm_scene_rules: sceneRules.get().filter((r) => rules.includes(r.id)),
})
let active = '唱歌台'
let profiles = grow<{ name: string; held: Held }>([
  { name: '預設', held: held(['counter'], 3, []) },
  { name: active, held: current() },
  { name: '遊戲台', held: held(['songs'], 5, ['game'], ['fulfill', 'redemption', 'chat', 'counter', 'clips', 'sound']) },
], 30, (i) => ({ name: name(i), held: held([at(['songs', 'counter'], i)], i % 8, []) }))
const views = (): S['ProfileView'][] => profiles.map((p) => ({ name: p.name, active: p.name === active, ...(p.name === active ? current() : p.held) }))

const nameTaken = (wanted: string, except?: string) => profiles.some((p) => p.name !== except && p.name.toLowerCase() === wanted.toLowerCase())
/** Why a name cannot be used, if it cannot. */
const refused = (wanted: string, except?: string) =>
  !wanted ? new Fail('profiles.invalid_name', 400) : nameTaken(wanted, except) ? new Fail('profiles.name_taken', 409) : undefined

export default {
  '/api/admin/services': { get: () => services, put: (_, body) => void (services = body) },
  '/api/admin/hotkeys': {
    get: hotkeys,
    put: (_, body) => {
      if (body.bindings) {
        bindings = body.bindings.map((b) => {
          const same = bindings.find((x) => x.id === b.id && x.combo === b.combo)
          return same ? { ...same, action: b.action } : key(b.id ?? `h${nextKey++}`, b.combo, b.action)
        })
      }
      enabled = body.enabled ?? enabled
      unlock = body.unlock ?? unlock
      return hotkeys()
    },
  },
  '/api/admin/profiles': {
    get: views,
    // A new one starts as a copy of the one in use.
    post: (_, body) => {
      const wanted = body.name.trim()
      const no = refused(wanted)
      if (no) return no
      profiles = [...profiles, { name: wanted, held: current() }]
      return views()
    },
  },
  '/api/admin/profiles/{name}': {
    put: (from, body) => {
      const wanted = body.name.trim()
      const p = profiles.find((x) => x.name === from)
      if (!p) return new Fail('profiles.not_found', 404)
      const no = refused(wanted, from)
      if (no) return no
      p.name = wanted
      if (active === from) active = wanted
      return views()
    },
    delete: (gone) => {
      if (gone === active) return new Fail('profiles.in_use', 409)
      if (!profiles.some((p) => p.name === gone)) return new Fail('profiles.not_found', 404)
      profiles = profiles.filter((p) => p.name !== gone)
      return views()
    },
  },
  '/api/admin/profile-switch': {
    post: (_, body) => {
      const to = profiles.find((p) => p.name === body.name)
      if (!to) return new Fail('profiles.not_found', 404)
      const previous = active
      const blocked = (body.blocked ?? []).map((b) => b.id)
      const heldBack = blocked.filter((id) => !to.held.disabled_modules.includes(id))
      if (previous !== to.name) {
        profiles.find((p) => p.name === previous)!.held = current()
        active = to.name
        for (const m of modules) m.enabled = !to.held.disabled_modules.includes(m.id) && !blocked.includes(m.id)
        for (const [stage, tiles] of [['before', to.held.home_tiles_before], ['live', to.held.home_tiles], ['after', to.held.home_tiles_after]] as const) homeTiles.set(stage, tiles ?? null)
        bindings = to.held.hotkeys.map((h) => key(h.id ?? `h${nextKey++}`, h.combo, h.action))
        sceneRules.set(to.held.bgm_scene_rules.map((r) => ({ ...r, playlist: r.playlist ?? null })))
      }
      return { held: heldBack, previous, profiles: views(), unlinked: [] }
    },
  },
} satisfies Handlers
