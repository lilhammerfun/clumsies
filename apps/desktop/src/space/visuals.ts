import type { EdgeData, Graph, GraphData, GraphOptions } from './engine'
import { relationName } from '../shared/knowledge'
import { edgeId, type Scene } from './model'

export function palette() {
  const sheet = getComputedStyle(document.documentElement)
  const color = (key: string) => sheet.getPropertyValue('--' + key).trim()
  return {
    paper: color('foreground'),
    ink: color('background'),
    soft: color('muted-foreground'),
    line: color('input'),
    wood: color('highlight'),
    focus: color('ring'),
    font: sheet.fontFamily,
  }
}
type Palette = ReturnType<typeof palette>
export function paint(p: Palette): Pick<GraphOptions, 'node' | 'edge'> {
  const active = {
    opacity: 1,
    fill: p.wood,
    stroke: p.ink,
    lineWidth: 2,
    halo: true,
    haloStroke: p.wood,
    haloStrokeOpacity: 0.36,
    haloLineWidth: 8,
    label: true,
    labelFill: p.paper,
  }
  const highlight = {
    label: true,
    opacity: 1,
    stroke: p.wood,
    lineWidth: 1.5,
    labelFill: p.wood,
    endArrow: true,
    endArrowSize: 6,
    endArrowFill: p.wood,
  }
  const connected = (edge: EdgeData) =>
    edge.data?.crowded
      ? {
          ...highlight,
          label: false,
          stroke: p.wood,
          lineWidth: 1.2,
          endArrow: false,
          opacity: 0.66,
        }
      : highlight
  return {
    node: {
      type: 'circle',
      style: {
        cursor: 'pointer',
        opacity: 1,
        labelFontFamily: p.font,
        labelPlacement: 'bottom',
        labelPadding: [2, 5],
        labelBackground: true,
        labelBackgroundFill: p.ink,
        labelBackgroundRadius: 3,
        labelWordWrap: true,
        labelMaxLines: 2,
      },
      state: {
        dimmed: { opacity: 0.24 },
        adjacent: { opacity: 1, fill: p.paper, label: true, labelFill: p.paper },
        hot: active,
        selected: {
          ...active,
          fill: p.focus,
          haloStrokeOpacity: 0.48,
          haloLineWidth: 12,
          labelFontWeight: 600,
          labelFill: p.focus,
        },
      },
    },
    edge: {
      type: 'line',
      style: {
        cursor: 'pointer',
        opacity: 1,
        stroke: p.line,
        endArrow: false,
        labelAutoRotate: false,
        labelFill: p.soft,
        labelFontFamily: p.font,
        labelBackground: true,
        labelBackgroundFill: p.ink,
        labelBackgroundRadius: 3,
        labelPadding: [2, 6],
      },
      state: {
        dimmed: { opacity: 0.2 },
        adjacent: connected,
        hot: connected,
        pointed: highlight,
        selected: {
          ...highlight,
          stroke: p.focus,
          lineWidth: 2.1,
          labelFill: p.focus,
          endArrowFill: p.focus,
        },
      },
    },
  }
}

type Bounds = Pick<ReturnType<Graph['getElementRenderBounds']>, 'center' | 'halfExtents'>

// G6 centers on the selection. Keep the most distant neighbor on each axis in
// view, but don't shrink the whole graph for a single node dragged far away.
export function selectionZoom(
  viewport: Pick<HTMLElement, 'clientWidth' | 'clientHeight'>,
  zoom: number,
  selected: Bounds,
  neighbors: Bounds[],
) {
  const [x, y] = selected.center
  let [rx, ry] = selected.halfExtents
  for (const { center, halfExtents } of neighbors) {
    rx = Math.max(rx, Math.abs(center[0] - x) + halfExtents[0])
    ry = Math.max(ry, Math.abs(center[1] - y) + halfExtents[1])
  }
  const availableX = viewport.clientWidth / 2 - 24
  const availableY = viewport.clientHeight / 2 - 48
  const preferred = Math.max(1, Math.min(zoom, 1.22))
  return Math.max(
    0.45,
    Math.min(preferred, availableX / Math.max(rx, 1), availableY / Math.max(ry, 1)),
  )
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
): GraphData {
  const textScale = 1 / level
  const markScale = Math.sqrt(textScale)
  const degrees = new Map<string, number>()
  for (const link of scene.edges) {
    for (const id of [link.source, link.target]) degrees.set(id, (degrees.get(id) ?? 0) + 1)
  }
  const peak = Math.max(1, ...degrees.values())
  const crowded = (e: Scene['edges'][number]) =>
    Math.max(degrees.get(e.source) ?? 0, degrees.get(e.target) ?? 0) > 8
  return {
    nodes: scene.nodes.map((n) => {
      const id = n.target.id
      const [x, y] = positions.get(id)!
      const degree = degrees.get(id) ?? 0
      const hub = degree >= Math.max(3, peak * 0.65)
      const hollow = n.target.kind !== 'entity'
      const size = 15 + Math.min(18, 5 * Math.log2(Math.max(degree, 1)))
      return {
        id,
        data: { degree },
        style: {
          x,
          y,
          size: size * markScale,
          increasedLineWidthForHitTesting: 14 * textScale,
          labelOffsetY: 6 * textScale,
          labelMaxWidth: 208 * textScale,
          fill: hub ? p.wood : hollow ? p.ink : degree > 1 ? p.paper : p.soft,
          stroke: hollow ? p.wood : p.ink,
          lineWidth: hollow ? 1.8 : 2,
          halo: hub,
          haloStroke: p.wood,
          haloStrokeOpacity: 0.24,
          haloLineWidth: 8,
          label: level >= 0.5 || hub || degree > 1 || scene.nodes.length <= 18,
          labelText: n.label,
          labelFill: hub ? p.wood : p.paper,
          labelFontWeight: hub ? 550 : 400,
          labelFontSize: Math.round((hub ? 19 : degree > 1 ? 16 : 14) * textScale),
        },
      }
    }),
    edges: scene.edges.map((e) => ({
      id: edgeId(e),
      data: { crowded: crowded(e) },
      source: e.source,
      target: e.target,
      style: {
        labelText: relationName(e.predicate),
        lineWidth: 1.15 * markScale,
        increasedLineWidthForHitTesting: 11 * textScale,
        labelFontSize: Math.round(12 * textScale),
        label: !crowded(e) && (level > 1.19 || (level >= 0.8 && scene.edges.length <= 9)),
      },
    })),
  }
}
