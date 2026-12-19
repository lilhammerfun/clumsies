import type { Graph, GraphData, GraphOptions } from './engine'
import { getSvgPath } from 'figma-squircle'
import { relationName } from '../shared/knowledge'
import { nodeBox } from './layout'
import { edgeId, type Scene } from './model'

export function palette() {
  const sheet = getComputedStyle(document.documentElement)
  const color = (key: string) => sheet.getPropertyValue('--' + key).trim()
  return {
    paper: color('foreground'),
    surface: color('panel'),
    selected: color('selected'),
    span: parseFloat(color('span-item')) || 12,
    smoothing: parseFloat(color('corner-smoothing')) || 0.35,
    ink: color('background'),
    soft: color('muted-foreground'),
    line: color('input'),
    accent: color('highlight'),
    focus: color('ring'),
    font: sheet.fontFamily,
  }
}
type Palette = ReturnType<typeof palette>
export function paint(p: Palette): Pick<GraphOptions, 'node' | 'edge'> {
  const highlight = {
    label: true,
    opacity: 1,
    stroke: p.accent,
    lineWidth: 1.5,
    labelFill: p.accent,
    endArrow: true,
    endArrowFill: p.accent,
  }
  return {
    node: {
      type: 'memory-node',
      style: {
        cursor: 'pointer',
        opacity: 1,
        fill: p.surface,
        stroke: p.line,
        lineWidth: 1.25,
        halo: false,
        labelFontWeight: 400,
        labelFontFamily: p.font,
        labelFill: p.paper,
        labelPlacement: 'center',
        labelWordWrap: true,
        labelMaxLines: 2,
      },
      state: {
        dimmed: { opacity: 0.32 },
        adjacent: { stroke: p.soft },
        hot: { stroke: p.accent },
        selected: {
          fill: p.selected,
          stroke: p.focus,
          labelFill: p.accent,
          lineWidth: 1.5,
          halo: true,
          haloStroke: p.focus,
          haloStrokeOpacity: 0.16,
          haloLineWidth: 5,
          labelFontWeight: 600,
        },
      },
    },
    edge: {
      style: {
        cursor: 'pointer',
        opacity: 1,
        stroke: p.soft,
        endArrow: true,
        endArrowFill: p.soft,
        labelOffsetX: 0,
        labelAutoRotate: false,
        labelFill: p.soft,
        labelFontFamily: p.font,
        labelBackground: true,
        labelBackgroundFill: p.ink,
        labelBackgroundRadius: 3,
        labelPadding: [2, 6],
      },
      state: {
        dimmed: { opacity: 0.25 },
        adjacent: highlight,
        hot: { ...highlight, lineWidth: 2.25 },
        selected: {
          ...highlight,
          stroke: p.focus,
          lineWidth: 2.25,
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
  // Keep labels legible near the normal zoom range, then scale the entire
  // object as a unit. Its name always stays inside the hit target.
  const scale = 1 / Math.min(1.25, Math.max(0.5, level))
  return {
    nodes: scene.nodes.map((n) => {
      const id = n.target.id
      const [x, y] = positions.get(id)!
      const label = n.label.replace(/\s+/gu, ' ').trim()
      const { width, height } = nodeBox(label, scale)
      return {
        id,
        style: {
          x,
          y,
          size: [width, height],
          d: getSvgPath({
            width,
            height,
            cornerRadius: Math.min(p.span * scale, height / 2, width / 2) / (1 + p.smoothing),
            cornerSmoothing: p.smoothing,
          }),
          label: true,
          labelText: label,
          labelFontSize: Math.round(16 * scale),
          labelLineHeight: 20 * scale,
          labelMaxWidth: width - 18,
          labelTextOverflow: 'ellipsis',
        },
      }
    }),
    edges: scene.edges.map((e) => ({
      id: edgeId(e),
      source: e.source,
      target: e.target,
      style: {
        endArrowSize: 7 * scale,
        lineWidth: 1.25 * scale,
        increasedLineWidthForHitTesting: 12 * scale,
        labelText: relationName(e.predicate),
        labelFontSize: Math.round(13 * scale),
        label: level >= 0.5,
      },
    })),
  }
}
