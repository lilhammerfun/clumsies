// Import the modular build so the desktop client only ships the graph
// elements, behaviors and transforms used by the memory space.
import {
  AutoAdaptLabel,
  Circle,
  DragCanvas,
  DragElement,
  HoverActivate,
  Line,
  Quadratic,
  ZoomCanvas,
  register,
} from '@antv/g6/esm/exports'
import {
  ArrangeDrawOrder,
  CollapseExpandCombo,
  CollapseExpandNode,
  GetEdgeActualEnds,
  ProcessParallelEdges,
  UpdateRelatedEdge,
} from '@antv/g6/esm/transforms'

register('node', 'circle', Circle)
register('edge', 'line', Line)
register('edge', 'quadratic', Quadratic)
register('behavior', 'drag-canvas', DragCanvas)
register('behavior', 'zoom-canvas', ZoomCanvas)
register('behavior', 'drag-element', DragElement)
register('behavior', 'hover-activate', HoverActivate)
register('behavior', 'auto-adapt-label', AutoAdaptLabel)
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
