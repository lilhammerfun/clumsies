// Import the modular build so the desktop client only ships the graph
// elements, behaviors and transforms used by the memory space.
import {
  BaseNode,
  type BaseNodeStyleProps,
  DragCanvas,
  DragElement,
  HoverActivate,
  Line,
  Quadratic,
  ZoomCanvas,
  register,
} from '@antv/g6/esm/exports'
import { Path, type Group } from '@antv/g'
import {
  ArrangeDrawOrder,
  CollapseExpandCombo,
  CollapseExpandNode,
  GetEdgeActualEnds,
  ProcessParallelEdges,
  UpdateRelatedEdge,
} from '@antv/g6/esm/transforms'

// The key and selection halo share the same centered path in Canvas and SVG.
class MemoryNode extends BaseNode {
  protected getKeyStyle(attributes: Required<BaseNodeStyleProps>) {
    const [width, height] = this.getSize(attributes)
    return {
      ...super.getKeyStyle(attributes),
      transform: `translate(${-width / 2}, ${-height / 2})`,
    }
  }

  protected drawKeyShape(attributes: Required<BaseNodeStyleProps>, container: Group) {
    return this.upsert('key', Path, this.getKeyStyle(attributes), container)
  }
}

register('node', 'memory-node', MemoryNode)
register('edge', 'line', Line)
register('edge', 'quadratic', Quadratic)
register('behavior', 'drag-canvas', DragCanvas)
register('behavior', 'zoom-canvas', ZoomCanvas)
register('behavior', 'drag-element', DragElement)
register('behavior', 'hover-activate', HoverActivate)
register('transform', 'update-related-edges', UpdateRelatedEdge)
register('transform', 'collapse-expand-node', CollapseExpandNode)
register('transform', 'collapse-expand-combo', CollapseExpandCombo)
register('transform', 'get-edge-actual-ends', GetEdgeActualEnds)
register('transform', 'arrange-draw-order', ArrangeDrawOrder)
register('transform', 'process-parallel-edges', ProcessParallelEdges)

export {
  CanvasEvent,
  EdgeEvent,
  Graph,
  GraphEvent,
  NodeEvent,
  type IDragEvent,
  type IPointerEvent,
  type EdgeData,
  type GraphData,
  type GraphOptions,
} from '@antv/g6/esm/exports'
