import type { ComposerTranslation } from 'vue-i18n'
import { type Feature, turnOnPlan } from './features'
import { missingScopes } from './scopes'

/** Twitch scopes a feature, or what it needs turned on with it, still waits for. */
export const scopesFor = (f: Feature, on: (f: Feature) => boolean) =>
  [...new Set([...turnOnPlan(f, on, new Set()).requires, f].flatMap(missingScopes))]

/**
 * Turning `f` on, from its switch in the feature list or its turned-off page's 開啟: `features` (it, and what it
 * requires that is off) turn on after `confirm` (none: at once). With `scopes` still missing, the permission list opens
 * with them ticked and they turn on only once a sign-in grants them (docs/decisions.md Twitch scope).
 */
export function turnOnSteps(f: Feature, on: (f: Feature) => boolean, t: ComposerTranslation) {
  const name = (x: Feature) => t(`features.${x.id}.name`)
  const { requires } = turnOnPlan(f, on, new Set())
  const scopes = scopesFor(f, on)
  const confirm = !requires.length
    ? undefined
    : scopes.length
      ? {
          title: t('features.scopes.title', { name: name(f) }),
          text: t('features.scopes.text'),
          lines: [...requires.map(name), ...scopes],
          ok: t('features.scopes.ok'),
        }
      : {
          title: t('features.confirm.onTitle', { name: name(f) }),
          text: t('features.confirm.onText'),
          lines: requires.map(name),
          ok: t('features.confirm.onOk'),
        }
  return { features: [...requires, f].filter((x) => x.module), scopes, confirm }
}
