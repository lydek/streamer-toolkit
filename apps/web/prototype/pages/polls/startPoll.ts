import { type Schemas, api, client } from '../../../src/admin/api'

type Contest = Schemas['ContestPayload']

/** Starts a poll. Twitch runs one at a time, so the one still running is ended first; `changed` hears of each step, so a
 * start that fails after that does not leave the ended one shown as running. */
export async function startPoll(body: Schemas['PollTemplate'], running: Contest['poll'], changed: (c: Contest) => void) {
  if (running?.status === 'active') {
    const end = () => api(client.POST('/api/admin/polls/{id}/end', { params: { path: { id: running.id } } }))
    // Its time may be up with the news still on its way: Twitch then refuses to end it, and the new one can start.
    await end().then(changed, (e) => {
      if (!(Date.parse(running.endsAt) <= Date.now())) throw e
    })
  }
  changed(await api(client.POST('/api/admin/polls', { body })))
}
