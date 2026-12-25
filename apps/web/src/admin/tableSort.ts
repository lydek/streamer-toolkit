// Sorting and page size of a paged table. The choices live in the page's own state and are not stored.

export type SortOrder = 'asc' | 'desc'

export interface TableSort<C extends string = string> {
  by: C
  order: SortOrder
}

/** A column the reader can sort by, and the direction its first press gives: names from A, numbers and times from the top. */
export interface SortColumn<C extends string = string> {
  value: C
  label: string
  first: SortOrder
}

/** The page sizes of a list the page holds whole (ShownList), the first one to start with. */
export const LIST_PAGE_SIZES = [10, 25, 50]
/** The page sizes of a table the Host pages, and of the song list. */
export const PAGE_SIZES = [25, 50, 100]
/** What the Host gives without a `limit`. */
export const DEFAULT_PAGE_SIZE = 50

/** The sort after `column` was pressed: the other direction when it is the sorted one already. */
export const nextSort = <C extends string>(sort: TableSort<C>, column: C, first: SortOrder): TableSort<C> => ({
  by: column,
  order: sort.by !== column ? first : sort.order === 'asc' ? 'desc' : 'asc',
})

/** The query parameters of `sort`; none for the endpoint's own order. */
export const sortQuery = <C extends string>(sort: TableSort<C>, fallback: TableSort<C>) =>
  sort.by === fallback.by && sort.order === fallback.order ? {} : { sort: sort.by, order: sort.order }

/** The `limit` parameter; none for the endpoint's own page size. */
export const limitQuery = (size: number) => (size === DEFAULT_PAGE_SIZE ? undefined : size)
