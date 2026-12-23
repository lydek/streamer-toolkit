// 投票與預測: the old file's running poll, locked prediction and saved questions.
import { Fail, type Handlers } from '../../contract'
import { publish } from '../../world'
import { grow, line, name, word } from '../../many'
import type { components } from '../../../src/api/schema'

type S = components['schemas']
const soon = (seconds: number) => new Date(Date.now() + seconds * 1000).toISOString()
const choices = (list: [string, number][]) => list.map(([title, votes], i) => ({ id: `c${i}`, title, votes }))
let contest: S['ContestPayload'] = {
  poll: { id: 'poll1', title: '下一首唱什麼？', status: 'active', endsAt: soon(72), choices: choices([['晴天', 12], ['小幸運', 8], ['告白氣球', 5]]) },
  prediction: {
    id: 'pred1', title: '這把能不能吃雞？', status: 'locked', locksAt: soon(-60), endedAt: soon(-60), winningOutcomeId: null,
    outcomes: [{ id: 'o0', title: '能', points: 12400, users: 18 }, { id: 'o1', title: '不能', points: 8900, users: 11 }],
  },
}
// Nothing running, for journeys.mjs's empty data: in the fake itself, as Twitch takes one poll at a time.
if (typeof location !== 'undefined' && new URLSearchParams(location.search).get('contest') === 'none') contest = { poll: null, prediction: null }
let templates: S['PollTemplate'][] = [
  { title: '下一首唱什麼？', choices: ['晴天', '小幸運', '告白氣球'], seconds: 120 },
  { title: '今晚玩哪款？', choices: ['恐怖遊戲', '派對遊戲'], seconds: 60 },
]
templates = grow(templates, Infinity, (i) => ({ title: i % 11 === 5 ? line(5) : `${name(i)}要選哪一個？`, choices: Array.from({ length: 2 + (i % 4) }, (_, j) => word(i + j)), seconds: 60 }))
const change = (patch: Partial<S['ContestPayload']>) => {
  contest = { ...contest, ...patch }
  publish('twitch.contest', contest)
  return contest
}

/** Votes for the running poll and points for the prediction. */
export const flow = {
  every: 4,
  arrive(i: number) {
    const { poll, prediction } = contest
    change({
      poll: poll?.status === 'active' ? { ...poll, choices: poll.choices.map((c, n) => (n === i % poll.choices.length ? { ...c, votes: c.votes + 1 } : c)) } : poll,
      prediction: prediction?.status === 'active' ? { ...prediction, outcomes: prediction.outcomes.map((o, n) => (n === i % 2 ? { ...o, points: o.points + 100, users: o.users + 1 } : o)) } : prediction,
    })
  },
}

export const snapshot = () => ({ 'twitch.contest': [{ payload: contest }] })

export default {
  '/api/admin/polls': {
    get: () => contest,
    // As Twitch does: one at a time.
    post: (_id, body) =>
      contest.poll?.status === 'active' ? new Fail('polls.refused', 400) : change({ poll: { id: `poll${Date.now()}`, title: body.title, status: 'active', endsAt: soon(body.seconds), choices: choices(body.choices.map((c) => [c, 0])) } }),
  },
  '/api/admin/polls/{id}/end': {
    post: (id) =>
      contest.poll?.status === 'active' && contest.poll.id === id ? change({ poll: { ...contest.poll, status: 'terminated', endsAt: soon(0) } }) : new Fail('polls.refused', 400),
  },
  '/api/admin/polls/templates': { get: () => templates, put: (_id, body) => (templates = body) },
  '/api/admin/predictions': {
    post: (_id, body) =>
      change({
        prediction: {
          id: `pred${Date.now()}`, title: body.title, status: 'active', locksAt: soon(body.seconds), endedAt: soon(body.seconds), winningOutcomeId: null,
          outcomes: body.outcomes.map((title, i) => ({ id: `o${i}`, title, points: 0, users: 0 })),
        },
      }),
  },
  '/api/admin/predictions/{id}/end': {
    post: (_id, body) => {
      const prediction = contest.prediction
      if (!prediction) return contest
      const status = body.action === 'lock' ? 'locked' : body.action === 'resolve' ? 'resolved' : 'canceled'
      return change({ prediction: { ...prediction, status, endedAt: soon(0), winningOutcomeId: body.action === 'resolve' ? body.winning_outcome_id : null } })
    },
  },
} satisfies Handlers
