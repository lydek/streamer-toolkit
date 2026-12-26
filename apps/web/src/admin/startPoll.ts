import { type Schemas, api, client } from './api'

type Contest = Schemas['ContestPayload']

/** The running poll was ended for good, then the new one was refused (`cause`): the message has to say both. */
export class ReplaceFailed extends Error {
  constructor(
    readonly title: string,
    readonly cause: unknown,
  ) {
    super('the running poll was ended, but the new one did not start')
  }
}

/**
 * Starts a poll. Twitch runs one at a time, so the one still running is ended first, for good: `changed` hears of each
 * step, so a start that fails after that (`ReplaceFailed`) does not leave the ended one shown as running.
 */
export async function startPoll(body: Schemas['PollTemplate'], running: Contest['poll'], changed: (c: Contest) => void) {
  let ended = ''
  if (running?.status === 'active') {
    try {
      changed(await api(client.POST('/api/admin/polls/{id}/end', { params: { path: { id: running.id } } })))
      ended = running.title
    } catch (e) {
      // Its time may be up with the news still on its way: Twitch then refuses to end it, and the new one can start.
      if (Date.parse(running.endsAt) > Date.now()) throw e
    }
  }
  try {
    changed(await api(client.POST('/api/admin/polls', { body })))
  } catch (e) {
    throw ended ? new ReplaceFailed(ended, e) : e
  }
}
