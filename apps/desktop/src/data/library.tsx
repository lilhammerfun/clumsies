import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from 'react'
import { QueryClient, QueryClientProvider, useInfiniteQuery, useQuery } from '@tanstack/react-query'
import type { Collection, Id, Library, Observed, Status } from './contracts'
import { desktop } from './desktop'

interface Session {
  status: Status
  library: Library
  api: ReturnType<typeof desktop>
  refresh: () => Promise<void>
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
      <Current.Provider value={{ api, status, library, refresh }}>{children}</Current.Provider>
    </QueryClientProvider>
  )
}

export function usePreview(collection: 'portrait' | 'activity', limit: number) {
  const { api } = useLibrary()
  return useQuery({
    queryKey: ['preview', collection, limit],
    queryFn: () => api.request('query', { collection, limit }),
  })
}

export function useCollection(collection: Collection, text: string) {
  const { api } = useLibrary()
  return useInfiniteQuery({
    queryKey: ['collection', collection, text],
    queryFn: ({ pageParam }) =>
      api.request('query', { collection, text, offset: pageParam, limit: 40 }),
    initialPageParam: 0,
    getNextPageParam: (page) => page.next,
  })
}

export function useDetail(id: Id) {
  const { api } = useLibrary()
  return useInfiniteQuery({
    queryKey: ['detail', id],
    queryFn: ({ pageParam }) => api.request('detail', { id, offset: pageParam }),
    initialPageParam: 0,
    getNextPageParam: ({ related, observations, recalls }) =>
      related.next ?? observations.next ?? recalls.next,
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
