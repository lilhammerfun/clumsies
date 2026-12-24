import { Plugin as DragDrop } from '@antv/g-plugin-dragndrop'
import { isTauri } from '@tauri-apps/api/core'
import {
  CanvasEvent,
  EdgeEvent,
  Graph,
  GraphEvent,
  NodeEvent,
  type IAnimateEvent,
  type IDragEvent,
  type IPointerEvent,
} from './engine'
import { layoutCache } from './layout'
import { edgeId, type focusElements, type Scene } from './model'
import {
  cameraView,
  drawing,
  emphasis,
  mapPadding,
  paint,
  palette,
  pulseTarget,
  zoomLevel,
} from './visuals'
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
  reviewMemory?: string
  pulse?: GraphTarget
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
  const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)')
  let reduced = reduceMotion.matches
  const graph = new Graph({
    container: host,
    renderer: SvgRenderer ? () => new SvgRenderer() : undefined,
    theme: false,
    animation: false,
    autoResize: false,
    zoomRange: [0.22, 3.2],
    ...paint(palette(), !reduced),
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
      {
        type: 'hover-activate',
        key: 'preview-statement',
        enable: () => last?.focus?.kind !== 'knowledge',
        degree: (event: IPointerEvent) =>
          event.targetType === 'node' &&
          (!last?.focus || ('id' in event.target && event.target.id === last.focus.id))
            ? 0
            : 1,
        state: 'hot',
        animation: false,
      },
      {
        type: 'hover-activate',
        key: 'preview-neighbors',
        enable: (event: IPointerEvent) =>
          last?.focus?.kind === 'knowledge' && event.targetType === 'node',
        state: 'expand',
        animation: false,
      },
    ],
  })
  let closed = false
  let ready = false
  let queue = Promise.resolve()
  let last: Frame | undefined
  let latestPulse: GraphTarget | undefined
  let pulseTimer: number | undefined
  let signature = ''
  let inset = -1
  let sheetHeight = 0
  let level = zoomLevel(1)
  const motion = () => (document.hidden || reduceMotion.matches ? false : { duration: 260 })
  let sliding: IAnimateEvent['animation'] = null
  function settle() {
    sliding?.finish()
    sliding = null
  }
  document.addEventListener('visibilitychange', settle)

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
    settle()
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
    const stacked = panel && getComputedStyle(panel).getPropertyValue('--stacked').trim() === '1'
    const next =
      panel && !stacked
        ? host.getBoundingClientRect().right - panel.getBoundingClientRect().left
        : 0
    const reserve = stacked ? host.clientHeight * 0.45 : 0
    if (next === inset && sheetHeight === reserve) return false
    inset = next
    sheetHeight = reserve
    const { top, side, bottom } = mapPadding
    graph.setOptions({ padding: [top, side + inset, bottom + sheetHeight, side] })
    return true
  }
  async function fit(frame = last, selection?: ReturnType<typeof focusElements>) {
    if (!frame?.scene.nodes.length) return
    // During a page change fitView can still include the previous page's
    // shapes. Use only the IDs in this frame for both zoom and centering.
    const { ids, zoom } = cameraView(
      { clientWidth: host.clientWidth - inset, clientHeight: host.clientHeight - sheetHeight },
      frame.scene.nodes.map(({ target: { id } }) => ({
        id,
        bounds: graph.getElementRenderBounds(id),
      })),
      selection,
    )
    await graph.zoomTo(zoom, false)
    await graph.focusElement(ids, ids.length < frame.scene.nodes.length ? motion() : false)
  }
  // Keep shared endpoints in place on screen when the camera changes, then
  // gather them around the verb or spread them back into the neighborhood.
  type Point = ReturnType<Graph['getElementPosition']>
  function sharedEndpoints(frame: Frame) {
    if (!motion() || !last?.focus || !frame.focus || last.focus.kind === frame.focus.kind) return
    const before = new Set(last.scene.nodes.map((n) => n.target.id))
    const shared = new Map<string, Point>()
    for (const { target } of frame.scene.nodes) {
      if (before.has(target.id))
        shared.set(target.id, graph.getViewportByCanvas(graph.getElementPosition(target.id)))
    }
    return shared
  }
  async function slideEndpoints(shared: Map<string, Point>) {
    const from: Record<string, Point> = Object.create(null)
    const to: Record<string, Point> = Object.create(null)
    for (const [id, point] of shared) {
      const end = graph.getElementPosition(id)
      const [x, y] = graph.getViewportByCanvas(end)
      const distance = Math.hypot(x - point[0], y - point[1])
      // A drag or flipped layout can put the old endpoint across its peer.
      if (distance < 2 || distance > 220) continue
      from[id] = graph.getCanvasByViewport(point)
      to[id] = end
    }
    if (!Object.keys(to).length || !motion()) return
    await graph.translateElementTo(from, false)
    function started(event: IAnimateEvent) {
      sliding = event.animation
    }
    graph.on(GraphEvent.BEFORE_ANIMATE, started)
    graph.setOptions({ animation: true })
    try {
      await graph.translateElementTo(to, !!motion() && !closed)
    } finally {
      graph.setOptions({ animation: false })
      graph.off(GraphEvent.BEFORE_ANIMATE, started)
      sliding = null
    }
  }
  async function emphasize(frame: Frame, locate: boolean) {
    const { matches, states } = emphasis(frame.scene, frame.focus, frame.reviewMemory)
    await graph.setElementState(states, false)
    if (locate && !closed) await fit(frame, matches)
  }

  async function update(frame: Frame, resized = false) {
    const changed = padCamera(frame)
    const mode = sheetHeight > 0 ? 'stacked' : host.clientWidth - inset < 580 ? 'compact' : 'full'
    const hash = JSON.stringify([mode, frame.focus?.id, frame.scene.nodes, frame.scene.edges])
    const stylesChanged = last?.theme !== frame.theme || reduced !== reduceMotion.matches
    const move = resized || changed || hash !== signature || last?.request !== frame.request
    const nextLevel = zoomLevel(ready && !move ? graph.getZoom() : 1)
    const repaint = !ready || hash !== signature || stylesChanged || level !== nextLevel
    // Reviewing a different statement changes only styles, not layout or camera.
    if (
      !repaint &&
      !move &&
      last?.pulse === frame.pulse &&
      last?.reviewMemory === frame.reviewMemory
    )
      return
    const shared = move ? sharedEndpoints(frame) : undefined
    if (repaint) {
      const p = palette()
      if (stylesChanged && ready) {
        reduced = reduceMotion.matches
        const { node, edge } = paint(p, !reduced)
        graph.setNode(node!)
        graph.setEdge(edge!)
      }
      level = nextLevel
      const points = await positions.place(frame.scene, frame.focus?.id, mode)
      graph.setData(drawing(frame.scene, points, p, level, mode !== 'full'))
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
    if (shared?.size && !closed) await slideEndpoints(shared)
  }

  function zoomChanged() {
    if (closed || !ready) return
    const [x, y] = graph.getPosition()
    host.style.setProperty('--graph-origin', `${x}px ${y}px`)
    host.style.setProperty('--graph-gap', `${22 * Math.max(0.55, graph.getZoom())}px`)
    if (last && level !== zoomLevel(graph.getZoom()))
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
        if (last) await update(last, true)
        zoomChanged()
      }),
    )
  })
  observer.observe(host)
  function refreshMotion() {
    settle()
    run(async () => {
      if (last) await update(last)
    })
  }
  reduceMotion.addEventListener('change', refreshMotion)
  return {
    draw: (frame: Frame) => {
      settle()
      const pulse = frame.pulse
      const activate = pulse && pulse !== latestPulse
      if (pulse !== latestPulse) window.clearTimeout(pulseTimer)
      latestPulse = pulse
      return run(async () => {
        await update(frame)
        zoomChanged()
        if (!activate || closed || latestPulse !== pulse || !motion()) return
        // Start after camera motion. Coalesce rapid pager clicks into one sweep.
        pulseTimer = window.setTimeout(
          () => {
            run(async () => {
              if (latestPulse !== pulse || !last || !motion()) return
              const { states } = emphasis(last.scene, last.focus, last.reviewMemory)
              const id = pulseTarget(last.scene, pulse, states)
              if (!id) return
              await graph.setElementState(id, [...graph.getElementState(id), 'pulse'], false)
            })
          },
          pulse.kind === 'entity' ? 0 : 110,
        )
      })
    },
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
      window.clearTimeout(pulseTimer)
      settle()
      document.removeEventListener('visibilitychange', settle)
      observer.disconnect()
      reduceMotion.removeEventListener('change', refreshMotion)
      cancelAnimationFrame(resizeFrame)
      void queue.finally(() => graph.destroy())
    },
  }
}
