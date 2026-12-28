// The saved check-in card style, which the look page's card preview wears.
import type { components } from '../../../src/api/schema'
import type { Handlers } from '../../contract'

const style: components['schemas']['CardStyleBody'] = {
  preset: 'simple',
  background_color: '#181624',
  stamp_color: '#d8b7ff',
  per_row: 5,
  title: '#觀眾# 的集點卡',
  description: '第 #次數# 次打卡',
  animation: 'slide',
  show_repeat: true,
}

export default { '/api/admin/checkin/card-style': { get: () => style } } satisfies Handlers
