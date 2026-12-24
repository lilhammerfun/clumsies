import { Path, type Group } from '@antv/g'
import { Quadratic, type BaseEdgeStyleProps, type Node } from '@antv/g6/esm/exports'
import { flowHooks, drawSweep, playSweep, type Flow } from './flow'

type Box = { x: number; y: number; halfWidth: number; halfHeight: number }
type Curve = [['M', number, number], ['C', number, number, number, number, number, number]]

function box(node: Node): Box {
  const [x, y] = node.getCenter()
  const [halfWidth, halfHeight] = node.getShape('key').getLocalBounds().halfExtents
  return { x, y, halfWidth, halfHeight }
}

// The layered layout runs left to right. Keep horizontal tangents as long as
// both endpoints fit between the nodes, even when a neighbor is far above us.
export function relationshipPath(from: Box, to: Box): Curve {
  const gap = 2
  const dx = to.x - from.x
  const dy = to.y - from.y
  if (Math.abs(dx) > from.halfWidth + to.halfWidth + 2 * gap) {
    const start = from.x + Math.sign(dx) * (from.halfWidth + gap)
    const end = to.x - Math.sign(dx) * (to.halfWidth + gap)
    const mid = (start + end) / 2
    return [
      ['M', start, from.y],
      ['C', mid, from.y, mid, to.y, end, to.y],
    ]
  }
  if (Math.abs(dy) > from.halfHeight + to.halfHeight + 2 * gap) {
    const start = from.y + Math.sign(dy) * (from.halfHeight + gap)
    const end = to.y - Math.sign(dy) * (to.halfHeight + gap)
    const mid = (start + end) / 2
    return [
      ['M', from.x, start],
      ['C', from.x, mid, to.x, mid, to.x, end],
    ]
  }
  // While dragging nodes together, facing endpoints could reverse the arrow.
  // Route around their outer sides until there is room between them again.
  if (Math.abs(dx) >= Math.abs(dy)) {
    const start = from.y + from.halfHeight + gap
    const end = to.y + to.halfHeight + gap
    const bend = Math.max(start, end) + 32
    return [
      ['M', from.x, start],
      ['C', from.x, bend, to.x, bend, to.x, end],
    ]
  }
  const start = from.x + from.halfWidth + gap
  const end = to.x + to.halfWidth + gap
  const bend = Math.max(start, end) + 32
  return [
    ['M', start, from.y],
    ['C', bend, from.y, bend, to.y, end, to.y],
  ]
}

export class FlowEdge extends Quadratic {
  protected override onframe() {
    // G calls onframe before applying this frame's node translations.
    queueMicrotask(() => {
      if (!this.destroyed) super.onframe()
    })
  }

  protected override drawKeyShape(
    attributes: Required<BaseEdgeStyleProps> & { flow?: Flow },
    container: Group,
  ) {
    const key = super.drawKeyShape(attributes, container)
    if (!attributes.flow && !this.getShape('wash0')) return key
    drawSweep(key, attributes.flow ?? false, (id, style) => {
      this.upsert(id, Path, style, container, flowHooks)
    })
    return key
  }

  onCreate() {
    playSweep((id) => this.getShape<Path>(id))
  }

  onUpdate() {
    playSweep((id) => this.getShape<Path>(id))
  }
}

export class Relationship extends FlowEdge {
  protected override getKeyPath() {
    return relationshipPath(box(this.sourceNode), box(this.targetNode))
  }
}
