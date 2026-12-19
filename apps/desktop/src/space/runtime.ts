import { Plugin as DragDrop } from '@antv/g-plugin-dragndrop'
import { isTauri } from '@tauri-apps/api/core'
import {
  CanvasEvent,
  EdgeEvent,
  Graph,
  GraphEvent,
  NodeEvent,
  type IDragEvent,
  type IPointerEvent,
} from './engine'
import { layoutCache, parallelGap } from './layout'
import { edgeId, focusElements, type Scene } from './model'
import { drawing, paint, palette, selectionZoom, zoomLevel } from './visuals'
import type { GraphTarget } from '../data/contracts'

// Browser reviewers can select individual nodes and labels. The desktop uses G6's canvas.
const SvgRenderer =
  import.meta.env.DEV &&
  !isTauri() &&
  new URLSearchParams(location.search).get('renderer') !== 'canvas'
    ? (await import('@antv/g-svg')).Renderer
    : undefined

export interface Frame {
  scene: Scene
  focus?: GraphTarget
  inspectorOpen?: boolean
  theme: string
  request: number
}
export interface MapActions {
  select: (target: GraphTarget) => void
  clear: () => void
  failed: (reason: unknown) => void
}

export function mountMap(host: HTMLElement, library: string, actions: MapActions) {
  const positions = layoutCache(library)
  const graph = new Graph({
    container: host,
    renderer: SvgRenderer ? () => new SvgRenderer() : undefined,
    theme: false,
    animation: false,
    autoResize: false,
    zoomRange: [0.22, 3.2],
    ...paint(palette()),
    behaviors: [
      'drag-canvas',
      { type: 'zoom-canvas', sensitivity: 1.2 },
      {
        type: 'drag-element',
        onFinish: (ids: string[]) => {
          for (const id of ids) {
            const [x, y] = graph.getElementPosition(id)
            positions.put(id, x, y)
          }
          positions.persist()
        },
      },
      { type: 'hover-activate', degree: 0, state: 'hot', animation: false },
    ],
    transforms: [{ type: 'process-parallel-edges', distance: parallelGap, mode: 'bundle' }],
  })
  let closed = false
  let ready = false
  let queue = Promise.resolve()
  let last: Frame | undefined
  let signature = ''
  let inset = -1
  let level = zoomLevel(1)
  const motion = () =>
    document.hidden || window.matchMedia('(prefers-reduced-motion: reduce)').matches
      ? false
      : { duration: 260 }

  // Serialize the asynchronous G6 draws with resizes, camera transitions
  // and teardown. No data or positions are shared across accounts.
  function run(operation: () => Promise<void>) {
    queue = queue
      .then(async () => {
        if (closed) return
        await operation()
        // WebKit can suspend animation frames before the first paint of an
        // occluded window. Flush this change once without a background timer.
        if (document.hidden && ready && !closed) {
          for (const layer of Object.values(graph.getCanvas().getLayers())) layer.render()
        }
      })
      .catch((reason) => {
        if (!closed) actions.failed(reason)
      })
  }

  function pick(event: IPointerEvent) {
    if (!('id' in event.target)) return
    const id = event.target.id
    const point = last?.scene.nodes.find((n) => n.target.id === id)
    const link = last?.scene.edges.find((e) => edgeId(e) === id)
    if (point) actions.select(point.target)
    if (link) actions.select({ kind: 'knowledge', id: link.memory })
  }
  graph.on(NodeEvent.CLICK, pick)
  graph.on(EdgeEvent.CLICK, pick)
  graph.on(CanvasEvent.CLICK, actions.clear)
  graph.on(CanvasEvent.DRAG, (event: IDragEvent) => {
    // WebKit may report zero movement even though the pointer changed
    // position. G6 computes the viewport delta from successive positions.
    if (!event.movement.x && !event.movement.y) {
      event.movement.x = event.dx
      event.movement.y = event.dy
    }
  })

  // The inspector floats above the canvas. Reserve space in the camera
  // only, so panning and dragging still work under the floating panel.
  function padCamera(frame: Frame) {
    const panel = frame.inspectorOpen && host.closest('.space')?.querySelector('.inspector')
    const right = panel
      ? host.getBoundingClientRect().right - panel.getBoundingClientRect().left
      : 0
    const next = Math.max(0, Math.min(right, host.clientWidth - 200))
    if (next === inset) return false
    inset = next
    graph.setOptions({ padding: [40, 32 + inset, 72, 32] })
    return true
  }
  async function fit(frame = last) {
    if (!frame?.scene.nodes.length) return
    // During a page change fitView can still include the previous page's
    // shapes. Use only the IDs in this frame for both zoom and centering.
    const ids = frame.scene.nodes.map((n) => n.target.id)
    const bounds = ids.map((id) => graph.getElementRenderBounds(id))
    const span = (axis: number) =>
      Math.max(...bounds.map((b) => b.center[axis] + b.halfExtents[axis])) -
      Math.min(...bounds.map((b) => b.center[axis] - b.halfExtents[axis]))
    const zoom = Math.min(
      1.1,
      (host.clientWidth - inset - 64) / Math.max(1, span(0)),
      (host.clientHeight - 112) / Math.max(1, span(1)),
    )
    await graph.zoomTo(zoom, false)
    await graph.focusElement(ids, false)
  }
  async function emphasize(frame: Frame, locate: boolean) {
    const { scene, focus } = frame
    const matches = focus && focusElements(scene, focus)
    const primary = new Set(matches?.primary ?? [])
    const states: Record<string, string[]> = Object.create(null)
    for (const id of [...scene.nodes.map((n) => n.target.id), ...scene.edges.map(edgeId)]) {
      states[id] = !primary.size
        ? []
        : primary.has(id)
          ? ['selected']
          : matches?.related.has(id)
            ? ['adjacent']
            : ['dimmed']
    }
    await graph.setElementState(states, false)
    if (!locate || closed) return
    if (!matches?.primary.length) return fit(frame)
    // A one-sided neighborhood can use the full available width. Center
    // the group instead of cutting off the outer column or shrinking it.
    if (scene.nodes.every(({ target }) => primary.has(target.id) || matches.related.has(target.id)))
      return fit(frame)
    const selected = graph.getElementRenderBounds(matches.primary[0])
    const neighbors = scene.nodes
      .filter(({ target }) => matches.related.has(target.id))
      .map(({ target }) => graph.getElementRenderBounds(target.id))
    const target = selectionZoom(
      { clientWidth: host.clientWidth - inset, clientHeight: host.clientHeight },
      graph.getZoom(),
      selected,
      neighbors,
    )
    if (Math.abs(target - graph.getZoom()) > 0.02) await graph.zoomTo(target, false)
    await graph.focusElement([...primary], motion())
  }

  async function update(frame: Frame) {
    const hash = JSON.stringify([frame.focus?.id, frame.scene.nodes, frame.scene.edges])
    const colors = last?.theme !== frame.theme
    const move = padCamera(frame) || hash !== signature || last?.request !== frame.request
    const nextLevel = zoomLevel(ready && !move ? graph.getZoom() : 1)
    const repaint = !ready || hash !== signature || colors || level !== nextLevel
    if (!repaint && !move) return
    if (repaint) {
      const p = palette()
      if (colors && ready) {
        const { node, edge } = paint(p)
        graph.setNode(node!)
        graph.setEdge(edge!)
      }
      level = nextLevel
      const points = await positions.place(frame.scene, frame.focus?.id)
      graph.setData(drawing(frame.scene, points, p, level))
      if (!ready) {
        await graph.render()
        // A quick drag can finish before G6's default 100 ms delay.
        // Use distance to distinguish it from an ordinary desktop click.
        const drag = graph.getCanvas().getRenderer('main').getPlugin('dragndrop')
        if (drag instanceof DragDrop) {
          drag.setOptions({ dragstartTimeThreshold: 0, dragstartDistanceThreshold: 4 })
        }
        ready = true
      } else await graph.draw()
      signature = hash
    }
    if (!closed) await emphasize(frame, move)
    last = frame
  }

  function zoomChanged() {
    if (last && ready && level !== zoomLevel(graph.getZoom()))
      run(async () => {
        if (last) await update(last)
      })
  }
  graph.on(GraphEvent.AFTER_TRANSFORM, zoomChanged)
  let resizeFrame = 0
  const observer = new ResizeObserver(() => {
    cancelAnimationFrame(resizeFrame)
    resizeFrame = requestAnimationFrame(() =>
      run(async () => {
        if (!ready || !host.clientWidth || !host.clientHeight) return
        const [width, height] = graph.getSize()
        if (width !== host.clientWidth || height !== host.clientHeight)
          graph.resize(host.clientWidth, host.clientHeight)
        if (last) padCamera(last)
        if (last?.focus) await emphasize(last, true)
        else await fit()
        zoomChanged()
      }),
    )
  })
  observer.observe(host)
  return {
    draw: (frame: Frame) =>
      run(async () => {
        await update(frame)
        zoomChanged()
      }),
    zoom: (factor: number) =>
      run(async () => {
        if (ready) await graph.zoomBy(factor, motion())
      }),
    fit: () =>
      run(async () => {
        if (ready) await fit()
      }),
    destroy: () => {
      closed = true
      observer.disconnect()
      cancelAnimationFrame(resizeFrame)
      void queue.finally(() => graph.destroy())
    },
  }
}
