import { useQueries, useQuery } from '@tanstack/react-query'
import type { GraphTarget, Id } from '../data/contracts'
import { useLibrary } from '../data/library'
import { graphPage, mergeSlices } from './model'

export interface View {
  target?: GraphTarget
  memory?: Id
  page: number
  offsets: number[]
}

export function useSpace(view: View) {
  const { api } = useLibrary()
  const focus = view.target
  const overview = useQuery({
    queryKey: ['graph_overview'],
    queryFn: () => api.request('graph_overview'),
  })
  const windows = useQueries({
    queries: focus
      ? view.offsets.map((offset) => ({
          queryKey: ['graph_neighbors', focus.kind, focus.id, offset],
          queryFn: () => api.request('graph_neighbors', { focus, offset }),
        }))
      : [],
  })
  // An edge followed from the other endpoint can be older than this node's
  // first batch. Resolve just that statement instead of walking every cursor.
  const slices = windows.flatMap((p) => (!p.isError && p.data ? [p.data] : []))
  const next = windows.at(-1)?.data?.next
  const hasMore = next != null && !view.offsets.includes(next)
  const pending = windows.some((p) => p.isPending)
  const memory = view.memory
  const missing =
    !!memory &&
    focus?.kind === 'entity' &&
    hasMore &&
    !pending &&
    !slices.some(
      (part) =>
        part.edges.some((e) => e.memory === memory) ||
        part.profile?.fields.some((field) => field.memory === memory),
    )
  const anchor = useQuery({
    queryKey: ['graph_neighbors', 'knowledge', memory, 0],
    enabled: missing,
    queryFn: () =>
      api.request('graph_neighbors', { focus: { kind: 'knowledge', id: memory! }, offset: 0 }),
  })
  if (
    missing &&
    anchor.data?.edges.some(
      (e) => e.memory === memory && (e.source === focus.id || e.target === focus.id),
    )
  ) {
    slices.push(anchor.data)
  }
  const branch = mergeSlices(slices)
  const selected = branch.nodes.length > 0
  const scene = selected ? branch : mergeSlices(overview.data ? [overview.data] : [])
  const failed =
    windows.find((p) => p.isError) ??
    (missing && anchor.isError ? anchor : !selected && overview.isError ? overview : null)
  const group = graphPage(scene, view.page, selected ? view.memory : undefined)
  // Server pages can contain fields only. Fill a partial group before
  // advancing, so the first new edges don't disappear onto the previous page.
  const forward =
    group.page + 1 < group.count
      ? { page: group.page + 1 }
      : hasMore
        ? { page: group.full ? group.page + 1 : group.page, offsets: [...view.offsets, next] }
        : undefined
  return {
    ...group,
    graphFocus: selected ? focus : undefined,
    branch,
    busy: (!selected && overview.isPending) || pending || (missing && anchor.isPending),
    error: failed?.error,
    retry: () => void failed?.refetch(),
    hasMore,
    forward,
  }
}
