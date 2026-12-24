import { useQueries, useQuery } from '@tanstack/react-query'
import type { GraphTarget } from '../data/contracts'
import { useLibrary } from '../data/library'
import { graphPage, mergeSlices } from './model'

export interface View {
  target?: GraphTarget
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
  // An inspector may list several fetched pages. Only the current neighborhood
  // supplies the graph, never unrelated nodes from earlier searches.
  const branch = mergeSlices(windows.flatMap((p) => (!p.isError && p.data ? [p.data] : [])))
  const selected = branch.nodes.length > 0
  const scene = selected ? branch : mergeSlices(overview.data ? [overview.data] : [])
  const failed = windows.find((p) => p.isError) ?? (!selected && overview.isError ? overview : null)
  return {
    ...graphPage(scene, view.page),
    graphFocus: selected ? focus : undefined,
    branch,
    busy: (!selected && overview.isPending) || windows.some((p) => p.isPending),
    error: failed?.error,
    retry: () => void failed?.refetch(),
    next: windows.at(-1)?.data?.next,
  }
}
