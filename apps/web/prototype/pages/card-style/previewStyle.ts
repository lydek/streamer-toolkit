// The card as the default template draws it, with the content typed under 卡片樣式: the previews of 卡片樣式 and
// 打卡規則 both show it.
import type { Schemas } from '../../../src/admin/api'
import { cardContent, library, lookOf } from '../template-editor/store'

export function cardStyleOf(showRepeat: boolean): Schemas['CardStyleBody'] {
  const { vals } = lookOf(library.defaults.checkin)
  return {
    preset: library.defaults.checkin === 'checkin:journal' ? 'journal' : 'simple',
    animation: String(vals.anim),
    background_color: String(vals.cardBg),
    stamp_color: String(vals.stampColor),
    title: cardContent.title,
    description: cardContent.sub,
    per_row: cardContent.cols,
    show_repeat: showRepeat,
  }
}
