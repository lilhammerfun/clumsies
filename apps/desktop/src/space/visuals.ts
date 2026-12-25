import type { Graph, GraphData, GraphOptions } from './engine'
import { getSvgPath } from 'figma-squircle'
import { relationName } from '../shared/knowledge'
import { nodeBox, parallelGap } from './layout'
import type { GraphTarget } from '../data/contracts'
import { edgeId, focusElements, type Scene } from './model'
import { nodeSymbol } from './symbols'

export function palette() {
  const sheet = getComputedStyle(document.documentElement)
  const color = (key: string) => sheet.getPropertyValue('--' + key).trim()
  return {
    active: color('graph-active'),
    paper: color('foreground'),
    surface: color('surface'),
    selected: color('selected'),
    hover: color('emphasis'),
    nodeSpan: parseFloat(color('span-popup')) || 16,
    smoothing: parseFloat(color('corner-smoothing')) || 0.35,
    soft: color('muted-foreground'),
    line: color('divider'),
    wire: color('control-edge'),
    shadow: color('popover-shadow'),
    flow: {
      active: color('graph-active'),
      light: color('graph-light'),
    },
    icons: {
      muted: color('muted'),
      cyan: color('data-cyan'),
      rose: color('data-rose'),
      amber: color('data-amber'),
      blue: color('data-blue'),
      green: color('data-green'),
    },
    font: sheet.fontFamily,
  }
}
type Palette = ReturnType<typeof palette>
export function paint(p: Palette, animate = true): Pick<GraphOptions, 'node' | 'edge'> {
  const highlight = {
    label: true,
    opacity: 1,
    strokeOpacity: 0.88,
    labelFillOpacity: 1,
    endArrowFillOpacity: 1,
    stroke: p.active,
    labelFill: p.paper,
    labelBackgroundFill: p.surface,
    labelBackgroundStroke: p.active,
    labelBackgroundStrokeOpacity: 0.3,
    endArrow: true,
    startArrowFill: p.active,
    endArrowFill: p.active,
    endArrowStroke: p.active,
  }
  const verb = {
    ...highlight,
    labelFill: p.surface,
    labelFontWeight: 650,
    labelPadding: [5, 11],
    labelBackgroundFill: p.paper,
    labelBackgroundStrokeOpacity: 0,
    labelBackgroundRadius: 10,
    lineWidth: 1.5,
  }
  const slide = { duration: 240, easing: 'ease-out' }
  return {
    node: {
      type: 'memory-node',
      animation: { translate: [{ fields: ['x', 'y'], ...slide }] },
      style: {
        cursor: 'pointer',
        opacity: 1,
        fill: p.surface,
        stroke: p.line,
        nodeLight: false,
        strokeOpacity: 0.65,
        lineWidth: 1,
        shadowBlur: 2,
        shadowOffsetY: 1,
        shadowColor: p.shadow,
        halo: false,
        labelFontWeight: 600,
        labelFontFamily: p.font,
        labelFill: p.paper,
        labelPlacement: 'center',
        labelWordWrap: true,
      },
      state: {
        dimmed: { labelFill: p.soft, shadowBlur: 0 },
        adjacent: { stroke: p.wire, strokeOpacity: 0.65, lineWidth: 1.3 },
        endpoint: { stroke: p.wire, strokeOpacity: 0.7 },
        statement: { fill: p.selected, stroke: p.paper, lineWidth: 1.6 },
        preview: { labelFill: p.paper },
        reviewing: { stroke: p.wire, strokeOpacity: 0.8, lineWidth: 1.5 },
        hot: { fill: p.hover, labelFill: p.paper },
        selected: {
          nodeLight: animate,
          fill: p.surface,
          stroke: p.active,
          strokeOpacity: animate ? 0.3 : 0.7,
          labelFill: p.paper,
          lineWidth: 2,
          shadowColor: p.shadow,
          shadowOffsetY: 0,
          shadowBlur: 12,
          labelFontWeight: 600,
        },
      },
    },
    edge: {
      type: 'relationship',
      animation: { translate: [{ fields: ['sourceNode', 'targetNode'], ...slide }] },
      style: {
        cursor: 'pointer',
        opacity: 1,
        stroke: p.wire,
        flow: false,
        strokeOpacity: 0.6,
        labelFillOpacity: 1,
        endArrowFillOpacity: 1,
        lineCap: 'round',
        lineDash: [5, 5],
        startArrow: true,
        startArrowType: 'circle',
        startArrowSize: 8,
        // Center the source dot on the outline, before the path's two-unit gap.
        startArrowOffset: -2,
        startArrowLineWidth: 0,
        startArrowFill: p.wire,
        endArrow: true,
        endArrowFill: p.wire,
        endArrowType: 'triangle',
        endArrowLineWidth: 0,
        labelOffsetX: 0,
        // A sweep is mounted after the label when changing selection.
        labelZIndex: 2,
        labelAutoRotate: false,
        labelFill: p.soft,
        labelFontFamily: p.font,
        labelFontWeight: 450,
        labelBackground: true,
        labelBackgroundOpacity: 1,
        labelBackgroundFill: p.surface,
        labelBackgroundStroke: p.line,
        labelBackgroundStrokeOpacity: 1,
        labelBackgroundLineWidth: 1,
        labelBackgroundRadius: 7,
        labelPadding: [4, 8],
      },
      state: {
        // Keep the backplate opaque so the wire never crosses the verb.
        dimmed: {
          strokeOpacity: 0.35,
          labelFillOpacity: 0.8,
          startArrowFillOpacity: 0.5,
          endArrowFillOpacity: 0.5,
        },
        adjacent: { label: true, endArrow: true, lineWidth: 1.7, labelFill: p.paper },
        preview: {
          label: true,
          labelFill: p.paper,
          labelFillOpacity: 1,
          strokeOpacity: 1,
          startArrowFillOpacity: 1,
          endArrowFillOpacity: 1,
        },
        hot: { label: true, labelBackgroundFill: p.hover, labelFill: p.paper },
        pulse: { flow: animate && p.flow },
        isolated: verb,
        selected: { ...highlight, lineWidth: 1.5 },
      },
    },
  }
}

// Only a single directed relationship can carry a one-shot pulse.
export function pulseTarget(scene: Scene, target: GraphTarget, states: Record<string, string[]>) {
  if (target.kind === 'entity') return
  const links = scene.edges.filter((edge) => edge.memory === target.id)
  if (links.length !== 1 || links[0].predicate === 'stopped_using') return
  const id = edgeId(links[0])
  if (states[id]?.some((state) => state === 'isolated' || state === 'selected')) return id
}

export function emphasis(scene: Scene, focus?: GraphTarget, reviewMemory?: string) {
  const matches = focus && focusElements(scene, focus)
  const primary = new Set(matches?.primary)
  const states: Record<string, string[]> = Object.create(null)
  const reviewing =
    focus?.kind === 'entity' && reviewMemory
      ? scene.edges.filter((e) => e.memory === reviewMemory)
      : []
  // A multi-party statement spans several edges. Highlight the whole statement
  // only when it belongs to the focused entity on the current page.
  const inspect = reviewing.some((e) => primary.has(e.source) || primary.has(e.target))
  for (const id of [...scene.nodes.map((n) => n.target.id), ...scene.edges.map(edgeId)]) {
    states[id] = !primary.size
      ? []
      : primary.has(id)
        ? ['selected']
        : !inspect && matches?.related.has(id)
          ? ['adjacent']
          : ['dimmed']
  }
  if (inspect) {
    for (const edge of reviewing) {
      states[edgeId(edge)] = ['selected']
      for (const id of [edge.source, edge.target]) {
        if (!primary.has(id)) states[id] = ['reviewing']
      }
    }
  }
  if (focus?.kind === 'knowledge') {
    // In a two-node neighborhood the topology can be identical in both
    // views. Move the visual focus from the entity to the assertion itself.
    for (const edge of scene.edges) {
      if (edge.memory !== focus.id) continue
      states[edgeId(edge)] = ['isolated']
      states[edge.source] = ['endpoint']
      states[edge.target] = ['endpoint']
    }
    for (const node of scene.nodes) {
      if (primary.has(node.target.id)) states[node.target.id] = ['statement']
    }
  }
  return { matches, states }
}

type Bounds = Pick<ReturnType<Graph['getElementRenderBounds']>, 'center' | 'halfExtents'>
export const mapPadding = { top: 40, side: 20, bottom: 72 }

// Frame both ends of a fact together. Centering the clicked endpoint alone
// wastes half the space beside the inspector for a one-sided neighborhood.
export function cameraView(
  viewport: Pick<HTMLElement, 'clientWidth' | 'clientHeight'>,
  nodes: { id: string; bounds: Bounds }[],
  selection?: ReturnType<typeof focusElements>,
) {
  const focus = selection?.primary.length ? selection : undefined
  const visible = focus
    ? nodes.filter(({ id }) => focus.primary.includes(id) || focus.related.has(id))
    : nodes
  const span = (axis: number) =>
    Math.max(...visible.map(({ bounds: b }) => b.center[axis] + b.halfExtents[axis])) -
    Math.min(...visible.map(({ bounds: b }) => b.center[axis] - b.halfExtents[axis]))
  const zoom = Math.min(
    1.1,
    (viewport.clientWidth - 2 * mapPadding.side) / Math.max(1, span(0)),
    (viewport.clientHeight - mapPadding.top - mapPadding.bottom) / Math.max(1, span(1)),
  )
  // Don't lose the selection to a distant neighbor that was dragged offscreen.
  if (focus && zoom < 0.45) return { ids: focus.primary, zoom: 0.45 }
  return { ids: visible.map(({ id }) => id), zoom }
}

// Group nearby zooms so trackpad gestures don't redraw every label on
// every frame. Use the absolute camera zoom, including after fitView.
export function zoomLevel(zoom: number) {
  return Math.pow(1.25, Math.round(Math.log(Math.max(0.2, zoom)) / Math.log(1.25)))
}

export function drawing(
  scene: Scene,
  positions: Map<string, [number, number]>,
  p: Palette,
  level: number,
  { compact = false, renderer = 'canvas' }: { compact?: boolean; renderer?: 'canvas' | 'svg' } = {},
): GraphData {
  // Keep labels legible near the normal zoom range, then scale the entire
  // object as a unit. Its name always stays inside the hit target.
  const scale = 1 / Math.min(1, Math.max(0.5, level))
  // At overview scale a dense mesh of verb backplates obscures the paths.
  // Hover and selection still reveal their labels at every zoom.
  const showVerbs = level >= (scene.edges.length > scene.nodes.length * 1.5 ? 0.75 : 0.5)
  // g-svg clones the initial path for increasedLineWidthForHitTesting.
  // A transparent G6 halo follows the edge during layout and dragging instead.
  const lineWidth = 1.4 * scale
  const hitWidth = 14 * scale
  const hitArea = renderer === 'svg'
    ? {
        halo: true,
        haloStroke: 'transparent',
        haloPointerEvents: 'stroke' as const,
        haloLineWidth: lineWidth + hitWidth,
      }
    : { increasedLineWidthForHitTesting: hitWidth }
  const databases = new Set(
    scene.edges.filter((e) => e.predicate === 'database_is').map((e) => e.target),
  )
  // G6's bundle transform also converts single links into quadratic edges.
  // Fan out only true parallel links, preserving a separate hit target for each.
  const pairs = new Map<string, string[]>()
  const pairKey = (a: string, b: string) => JSON.stringify([a, b].sort())
  for (const edge of scene.edges) {
    const pair = pairKey(edge.source, edge.target)
    const ids = pairs.get(pair) ?? []
    ids.push(edgeId(edge))
    pairs.set(pair, ids)
  }
  return {
    nodes: scene.nodes.map((n) => {
      const id = n.target.id
      const [x, y] = positions.get(id)!
      const {
        width,
        height,
        label,
        caption,
        labelWidth,
        lines,
        fontSize,
        lineHeight,
        iconBox,
        inset,
        left,
      } = nodeBox(n, scale, compact)
      const symbol = nodeSymbol(n, databases.has(id))
      const cornerRadius = Math.min(p.nodeSpan, width / 2, height / 2) / (1 + p.smoothing)
      return {
        id,
        style: {
          x,
          y,
          size: [width, height],
          d: getSvgPath({ width, height, cornerRadius, cornerSmoothing: p.smoothing }),
          label: true,
          iconGlyph: symbol.path,
          iconTint: p.icons[symbol.tone],
          iconBox,
          iconInset: inset,
          iconCaption: caption,
          iconCaptionFill: p.soft,
          labelTextAlign: 'left',
          labelOffsetX: left - width / 2,
          labelOffsetY: 0,
          labelText: label,
          labelFontSize: fontSize,
          labelLineHeight: lineHeight,
          labelMaxWidth: labelWidth,
          labelMaxLines: lines,
          labelTextOverflow: 'ellipsis',
        },
      }
    }),
    edges: scene.edges.map((e) => {
      const ids = pairs.get(pairKey(e.source, e.target))!
      const id = edgeId(e)
      const lane = ids.indexOf(id) - (ids.length - 1) / 2
      return {
        id,
        type: ids.length > 1 ? 'quadratic' : 'relationship',
        source: e.source,
        target: e.target,
        style: {
          ...(ids.length > 1 && {
            curveOffset: lane * 2 * parallelGap * (e.source < e.target ? 1 : -1),
          }),
          endArrowSize: 7 * Math.min(scale, 1.4),
          // Keep the tip visible if an outgoing link shares this contact.
          endArrowOffset: 3.5 * Math.min(scale, 1.4) + 3,
          lineWidth,
          ...hitArea,
          labelText: relationName(e.predicate),
          labelFontSize: Math.round(12 * Math.min(scale, 1.4)),
          label: showVerbs,
        },
      }
    }),
  }
}
