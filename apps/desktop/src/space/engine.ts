// Import the modular build so the desktop client only ships the graph
// elements, behaviors and transforms used by the memory space.
import {
  BaseNode,
  type BaseNodeStyleProps,
  DragCanvas,
  DragElement,
  HoverActivate,
  ZoomCanvas,
  register,
} from '@antv/g6/esm/exports'
import { HTML, Path, Text, type Group } from '@antv/g'
import { FlowEdge, Relationship } from './relationship'
import './node-light.css'
import {
  ArrangeDrawOrder,
  CollapseExpandCombo,
  CollapseExpandNode,
  GetEdgeActualEnds,
  UpdateRelatedEdge,
} from '@antv/g6/esm/transforms'

interface PanelStyle extends BaseNodeStyleProps {
  nodeLight?: boolean
  iconGlyph: string
  iconTint: string
  iconBox: number
  iconInset: number
  iconCaption: string
  iconCaptionFill: string
}

class MemoryNode extends BaseNode<PanelStyle> {
  protected getKeyStyle(attributes: Required<PanelStyle>) {
    const [width, height] = this.getSize(attributes)
    return {
      ...super.getKeyStyle(attributes),
      transform: `translate(${-width / 2}, ${-height / 2})`,
    }
  }

  protected drawKeyShape(attributes: Required<PanelStyle>, container: Group) {
    const key = this.upsert('key', Path, this.getKeyStyle(attributes), container)
    if (attributes.nodeLight || this.getShape('light')) {
      // G6 keeps the border in node coordinates through dragging and zoom.
      // Only this decorative shape is HTML. Hit testing stays on the key path.
      const [width, height] = this.getSize(attributes)
      this.upsert(
        'light',
        HTML,
        attributes.nodeLight
          ? {
              x: -width / 2 - 1,
              y: -height / 2 - 1,
              width: width + 2,
              height: height + 2,
              pointerEvents: 'none',
              innerHTML: '<span aria-hidden="true" class="node-light"></span>',
            }
          : false,
        container,
      )
    }
    return key
  }

  protected drawIconShape(style: Required<PanelStyle>, container: Group) {
    const [width] = this.getSize(style)
    const { iconBox: size, iconInset: inset, iconTint: color } = style
    const x = -width / 2 + inset
    this.upsert(
      'symbol',
      Path,
      {
        d: style.iconGlyph,
        fill: 'none',
        stroke: color,
        lineWidth: 1.8,
        lineCap: 'round',
        lineJoin: 'round',
        pointerEvents: 'none',
        transform: `translate(${x}, ${-size / 2}) scale(${size / 24})`,
      },
      container,
    )
    this.upsert(
      'caption',
      Text,
      style.iconCaption
        ? {
            x: width / 2 - inset,
            y: 0,
            text: style.iconCaption,
            fontFamily: style.labelFontFamily,
            fontSize: 12,
            textAlign: 'right',
            textBaseline: 'middle',
            fill: style.iconCaptionFill,
            pointerEvents: 'none',
          }
        : false,
      container,
    )
  }
}

register('node', 'memory-node', MemoryNode)
register('edge', 'relationship', Relationship)
register('edge', 'quadratic', FlowEdge)
register('behavior', 'drag-canvas', DragCanvas)
register('behavior', 'zoom-canvas', ZoomCanvas)
register('behavior', 'drag-element', DragElement)
register('behavior', 'hover-activate', HoverActivate)
register('transform', 'update-related-edges', UpdateRelatedEdge)
register('transform', 'collapse-expand-node', CollapseExpandNode)
register('transform', 'collapse-expand-combo', CollapseExpandCombo)
register('transform', 'get-edge-actual-ends', GetEdgeActualEnds)
register('transform', 'arrange-draw-order', ArrangeDrawOrder)

export {
  CanvasEvent,
  EdgeEvent,
  Graph,
  GraphEvent,
  NodeEvent,
  type IDragEvent,
  type IAnimateEvent,
  type IPointerEvent,
  type EdgeData,
  type GraphData,
  type GraphOptions,
} from '@antv/g6/esm/exports'
