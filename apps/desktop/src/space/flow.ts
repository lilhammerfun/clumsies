import type { Path, DisplayObject, PathStyleProps } from '@antv/g'
import type { palette } from './visuals'

export type Flow = ReturnType<typeof palette>['flow'] | false

// Keep the bright core narrow, with a diffuse wake behind it.
const veil = [
  { length: 1, width: 8, opacity: 0.08, tint: 'active' },
  { length: 0.74, width: 5.5, opacity: 0.17, tint: 'active' },
  { length: 0.5, width: 3.5, opacity: 0.36, tint: 'light' },
  { length: 0.29, width: 2.6, opacity: 0.68, tint: 'light' },
  { length: 0.13, width: 2.1, opacity: 1, tint: 'light' },
] as const

function sweep(length: number, index: number) {
  const layer = veil[index]
  // Start completely outside the source, and let the tail clear the arrow.
  const tail = Math.min(100, length * 0.28)
  const span = tail * layer.length
  const travel = length + tail
  return {
    lineDash: [span, travel - span],
    duration: Math.min(900, 450 + length * 1.1),
    frames: [0, 0.12, length / travel, 1].map((offset) => ({
      offset,
      lineDashOffset: span - travel * offset,
      strokeOpacity: offset === 0 || offset === 1 ? 0 : layer.opacity,
    })),
  }
}

type Upsert = (id: string, style: PathStyleProps | false) => void
type Lookup = (id: string) => Path | undefined

export function drawSweep(key: Path | undefined, flow: Flow, upsert: Upsert) {
  const length = flow && key ? key.getTotalLength() : 0
  if (!flow || !key || length <= 10 || !Number.isFinite(length)) {
    veil.forEach((_, i) => upsert('wash' + i, false))
    return
  }
  veil.forEach((layer, i) => {
    upsert('wash' + i, {
      d: key.attributes.d,
      zIndex: 1,
      pointerEvents: 'none',
      fill: 'none',
      lineCap: 'round',
      stroke: flow[layer.tint],
      lineWidth: layer.width,
      strokeOpacity: 0,
      lineDash: sweep(length, i).lineDash,
    })
  })
}

// G6 constructs the shapes before attaching them to a timeline. Start on
// mount and on a new selection, never replay on hover, zoom or layout.
const played = new WeakSet<Path>()
function play(path: Path | undefined, frames: Keyframe[], options: KeyframeAnimationOptions) {
  if (!path || played.has(path)) return
  if (path.animate(frames, options)) played.add(path)
}

export function playSweep(get: Lookup) {
  const first = get('wash0')
  if (!first || played.has(first)) return
  const length = first.getTotalLength()
  veil.forEach((_, i) => {
    const { frames, duration } = sweep(length, i)
    play(get('wash' + i), frames, { duration, easing: 'cubic-bezier(0.24, 0.12, 0.72, 0.94)' })
  })
}

// upsert(false) only detaches the shape. Don't leave its timeline running.
export const flowHooks = {
  beforeDestroy(shape: DisplayObject) {
    for (const animation of shape.getAnimations()) animation.cancel()
  },
}
