// What the contract says each operation takes and answers, for the hand-written parts of the fake: a renamed path,
// field or status then fails the type check instead of leaving the fake quietly wrong.
import type { paths } from '../src/api/schema'

export type Method = 'get' | 'put' | 'post' | 'patch' | 'delete'
type Operation<P extends keyof paths, M extends Method> = NonNullable<paths[P][M]>
type Body<O> = O extends { requestBody: { content: { 'application/json': infer B } } } ? B : undefined
/** The success answer: the 200 or 201 JSON, nothing for a 204; anything else the fake does not know how to give. */
export type Answer<O> = O extends { responses: { 200: { content: { 'application/json': infer R } } } }
  ? R
  : O extends { responses: { 201: { content: { 'application/json': infer R } } } }
    ? R
    : O extends { responses: { 204: unknown } }
      ? void
      : never

export class Fail {
  constructor(
    readonly code: string,
    readonly status: number,
  ) {}
}

/** A page's fake.ts default export. `id` is the path's first parameter, `''` when it has none; `query` is the URL's;
 *  `path` holds all of the path's parameters. */
export type Handlers = {
  [P in keyof paths]?: {
    [M in Method]?: [Operation<P, M>] extends [never]
      ? never
      : (id: string, body: Body<Operation<P, M>>, query: URLSearchParams, path: string[]) => Answer<Operation<P, M>> | Fail
  }
}

/** Fixed GET answers, each held to its own path's response. */
export type Answers = { [P in keyof paths]?: Answer<Operation<P, 'get'>> }
