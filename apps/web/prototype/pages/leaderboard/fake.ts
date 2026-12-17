// 排行榜: the old file's four boards, the same for every period.
import type { Handlers } from '../../contract'
import type { components } from '../../../src/api/schema'
import { grow, person } from '../../many'

type S = components['schemas']
const rows: [S['BoardKind'], [string, number][]][] = [
  ['bits', [['阿凱', 1100], ['莓莓', 100]]],
  ['gifts', [['小雨', 5], ['橘子', 1]]],
  ['chat', [['小魚', 212], ['阿凱', 180], ['莓莓', 96]]],
  ['checkins', [['小魚', 47], ['阿凱', 30], ['莓莓', 13]]],
]
const payload: S['LeaderboardPayload'] = {
  boards: (['stream', 'month', 'all'] as const).flatMap((period) =>
    rows.map(([board, entries]) => ({ board, period, entries: [...entries, ...grow<[string, number]>([], 10 - entries.length, (i) => [person(i + 6), 10 - i])].map(([name, value]) => ({ name, value })) })),
  ),
}

export const snapshot = () => ({ 'leaderboard.update': [{ payload }] })

export default { '/api/admin/leaderboard': { get: () => payload } } satisfies Handlers
