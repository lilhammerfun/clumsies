import { useCallback, useState } from 'react'
import type { GraphTarget, Id } from '../data/contracts'
import { nodeMemories, statementScene } from './model'
import { useSpace, type View } from './useSpace'

const overview: View = { page: 0, offsets: [] }
type Selection = View & {
  target: GraphTarget
  pair?: Id[]
  isolated?: boolean
  // A fresh target object identifies a gesture across async data and layout updates.
  pulse?: GraphTarget
}

// Isolate a statement without discarding the neighborhood, its page or its cache.
export function useGraphSelection() {
  const [home, setHome] = useState(overview)
  const [selection, setSelection] = useState<Selection>()
  const [request, locate] = useState(0)
  const space = useSpace(selection ?? home)
  const { scene, branch, graphFocus, busy } = space
  const entity = graphFocus?.kind === 'entity' ? graphFocus : undefined
  const profile = entity && branch.profile?.id === entity.id ? branch.profile : undefined
  const fields = profile?.fields.map((field) => field.memory) ?? []
  const pair = selection?.pair?.filter(
    (id) => branch.edges.some((e) => e.memory === id) || (space.hasMore && id !== selection.memory),
  )
  const memories = entity && !busy ? (pair?.length ? pair : nodeMemories(scene, entity.id)) : []
  const preferred = selection?.memory
  const field = preferred && fields.includes(preferred)
  const ids = field && !memories.includes(preferred) ? [...memories, ...fields] : memories
  const index = preferred ? Math.max(0, ids.indexOf(preferred)) : 0
  const reviewed = ids[index]
  const statement = selection?.isolated && reviewed ? statementScene(branch, reviewed) : undefined
  const isolated = !!statement?.nodes.length
  const single = isolated || selection?.target.kind === 'knowledge'
  const focus: GraphTarget | undefined = isolated
    ? { kind: 'knowledge', id: reviewed }
    : selection?.target
  const point =
    branch.nodes.find((n) => n.target.id === focus?.id) ??
    scene.nodes.find((n) => n.target.id === focus?.id)

  function show(target: GraphTarget, memory?: Id, pair?: Id[], activate = true) {
    setSelection({
      target,
      page: 0,
      offsets: [0],
      memory,
      pair,
      pulse: activate ? { ...target } : undefined,
    })
    locate((n) => n + 1)
  }
  function isolate(id: Id) {
    if (entity && selection && (memories.includes(id) || fields.includes(id))) {
      setSelection({ ...selection, memory: id, isolated: true, pulse: { kind: 'knowledge', id } })
    } else show({ kind: 'knowledge', id })
  }
  function inspect(target: GraphTarget) {
    if (single && target.kind === 'knowledge' && target.id === focus?.id) return associations()
    if (target.kind === 'knowledge') return isolate(target.id)
    if (single && target.id === entity?.id) return associations()
    if (!single && entity && target.id !== entity.id) {
      const links = nodeMemories(branch, entity.id, target.id)
      if (links.length === 1) return isolate(links[0])
      if (links.length > 1)
        return show(target, links.find((id) => id === reviewed) ?? links[0], links)
    }
    if (!single && entity?.id === target.id) {
      if (reviewed) isolate(reviewed)
      return
    }
    // Preserve the statement that was visible before expanding the other endpoint.
    show(target, single ? focus?.id : nodeMemories(scene, target.id)[0])
  }
  function associations() {
    if (selection && entity) {
      setSelection({ ...selection, isolated: false, pulse: undefined })
      return
    }
    const owner = graphFocus && scene.nodes.find((n) => n.target.kind === 'entity')
    if (owner) show(owner.target, graphFocus.id, undefined, false)
    else setSelection(undefined)
  }
  function nextPage(change: Partial<View>) {
    if (selection)
      setSelection({
        ...selection,
        ...change,
        pulse: undefined,
        pair: undefined,
        memory: undefined,
      })
    else setHome({ ...home, ...change })
    locate((n) => n + 1)
  }
  function choose(id: Id) {
    if (selection) setSelection({ ...selection, memory: id, pulse: { kind: 'knowledge', id } })
  }
  function reset() {
    setSelection(undefined)
    setHome(overview)
    locate((n) => n + 1)
  }
  const clear = useCallback(() => setSelection(undefined), [])
  return {
    ...space,
    scene: isolated ? statement : scene,
    graphFocus: isolated ? focus : graphFocus,
    pulse: selection?.pulse,
    reviewMemory: !single ? reviewed : undefined,
    focus,
    point,
    profile,
    request,
    single,
    pager:
      ids.length > 1
        ? { index, count: ids.length, select: (i: number) => choose(ids[i]) }
        : undefined,
    inspect,
    show,
    choose,
    nextPage,
    reset,
    associations,
    isolate: reviewed ? () => isolate(reviewed) : undefined,
    clear,
  }
}
