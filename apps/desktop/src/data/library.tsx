import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from 'react'
import { QueryClient, QueryClientProvider, useInfiniteQuery, useQuery } from '@tanstack/react-query'
import type { Collection, GraphMatches, Id, Library, Observed, Status } from './contracts'
import { desktop } from './desktop'

interface Session {
  status: Status
  library: Library
  api: ReturnType<typeof desktop>
  refresh: () => Promise<void>
  restart?: { run: () => void; busy: boolean; error: unknown; reset: () => void }
}

const Current = createContext<Session | null>(null)

export function useLibrary() {
  const state = useContext(Current)
  if (!state) throw new Error('Missing library')
  return state
}

// A login gets a fresh, in-memory cache so a later account cannot see
// the previous account's results while its own queries are loading.
export function Personal({
  status,
  library,
  refresh,
  restart,
  children,
}: Omit<Session, 'api'> & { children: ReactNode }) {
  const [client] = useState(
    () =>
      new QueryClient({
        defaultOptions: {
          queries: { networkMode: 'always', retry: false, gcTime: 0, staleTime: Infinity },
          mutations: { networkMode: 'always', retry: false, gcTime: 0 },
        },
      }),
  )
  const api = useMemo(() => desktop(library.account.library), [library.account.library])
  useEffect(() => {
    void client.invalidateQueries()
  }, [client, library.generation])
  return (
    <QueryClientProvider client={client}>
      <Current.Provider value={{ api, status, library, refresh, restart }}>
        {children}
      </Current.Provider>
    </QueryClientProvider>
  )
}

export function useGraphSearch(text: string, collection: Collection | { id: Id }, open: boolean) {
  const { api } = useLibrary()
  const entity = typeof collection === 'object'
  return useInfiniteQuery({
    enabled: open,
    queryKey: entity ? ['entity_memories', collection.id] : ['graph_search', collection, text],
    queryFn: async ({ pageParam }): Promise<GraphMatches> => {
      if (entity) {
        const results = await api.request('entity_memories', {
          id: collection.id,
          offset: pageParam,
        })
        return { names: { items: [], next: null }, results }
      }
      return api.request('graph_search', { text, collection, offset: pageParam, limit: 20 })
    },
    initialPageParam: 0,
    getNextPageParam: (page) => page.results.next ?? page.names.next,
  })
}

export function useDetail(id: Id) {
  const { api } = useLibrary()
  return useInfiniteQuery({
    queryKey: ['detail', id],
    queryFn: ({ pageParam }) => api.request('detail', { id, offset: pageParam }),
    initialPageParam: 0,
    getNextPageParam: ({ observations, recalls }) => observations.next ?? recalls.next,
  })
}

export function useSource(event: Observed) {
  const { api } = useLibrary()
  return useInfiniteQuery({
    queryKey: ['source', event.id, event.original_version],
    queryFn: ({ pageParam }) =>
      api.request('source', {
        event: event.id,
        version: event.original_version,
        offset: pageParam,
      }),
    initialPageParam: 0,
    getNextPageParam: (page) => page.next,
  })
}

export function useProvided(recall: Id) {
  const { api } = useLibrary()
  return useQuery({
    queryKey: ['provided', recall],
    queryFn: () => api.request('provided', { recall }),
  })
}
