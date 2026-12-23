/** The fields of `now` that are no longer as they were in `sent`. */
export const changedSince = <T extends object>(sent: T, now: T) =>
  Object.fromEntries(
    (Object.keys(now) as (keyof T)[]).filter((k) => JSON.stringify(now[k]) !== JSON.stringify(sent[k])).map((k) => [k, now[k]]),
  ) as Partial<T>
