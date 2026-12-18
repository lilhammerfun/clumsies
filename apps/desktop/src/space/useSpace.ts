import { useQueries, useQuery } from '@tanstack/react-query'
import { useLibrary } from '../data/library'
import type { Neighborhood } from './model'
import { mergeSlices } from './model'

export function useSpace(neighborhoods: Neighborhood[]) {
  const { api } = useLibrary()
  const overview = useQuery({
    queryKey: ['graph_overview'],
    queryFn: () => api.request('graph_overview'),
  })
  const windows = useQueries({
    queries: neighborhoods.map(({ focus, offset }) => ({
      queryKey: ['graph_neighbors', focus.kind, focus.id, offset],
      queryFn: () => api.request('graph_neighbors', { focus, offset }),
    })),
  })
  const active = windows[windows.length - 1]
  const focus = neighborhoods[neighborhoods.length - 1]?.focus
  const loaded = windows.flatMap((p, i) =>
    !p.isError && p.data ? [{ target: neighborhoods[i].focus, data: p.data }] : [],
  )
  const parts = [
    ...(!overview.isError && overview.data ? [overview.data] : []),
    ...loaded.slice(-3).map((p) => p.data),
  ]
  const branch = mergeSlices(loaded.filter((p) => p.target.id === focus?.id).map((p) => p.data))
  return {
    scene: mergeSlices(parts),
    branch,
    empty: !overview.isPending && parts.every((p) => p.nodes.length === 0),
    busy: overview.isPending || !!active?.isPending,
    error: overview.error ?? active?.error,
    retry: () => void (overview.error ? overview : active)?.refetch(),
    next: active?.data?.next,
  }
}
