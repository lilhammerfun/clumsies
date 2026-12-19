const { readFileSync } = require('node:fs')
const { resolve } = require('node:path')
const postcss = require('postcss')
const plugin = require('tailwindcss/plugin')
const { getSvgPath } = require('figma-squircle')

const roles = {
  detail: { alias: 'sm', strokes: [] },
  item: { alias: 'md', strokes: ['ring'] },
  control: { alias: 'lg', strokes: ['border', 'input', 'ring', 'destructive'] },
  popup: { alias: 'xl', strokes: ['border', 'highlight'] },
  dialog: { alias: '2xl', strokes: ['border'] },
}

// Data URLs cannot inherit CSS variables. Resolve the same palette at build time.
function tokens() {
  const themes = {}
  for (const file of ['../src/styles/theme.css', '../src/styles/base.css']) {
    const sheet = postcss.parse(readFileSync(resolve(__dirname, file), 'utf8'))
    sheet.walkRules(/^:root/, (rule) => {
      const theme = (themes[rule.selector] ??= {})
      rule.walkDecls(/^--/, ({ prop, value }) => (theme[prop] = value))
    })
  }
  return themes
}

// Figma's smoothing extends the tangent beyond the nominal radius. Keep the
// entire corner within its transition span and stretch only the straight edges.
function tile(span, smoothing) {
  const width = 2 * span + 2
  const path = getSvgPath({
    width,
    height: width,
    cornerRadius: span / (1 + smoothing),
    cornerSmoothing: smoothing,
  })
  return (color) => {
    const stroke = color ? `fill="none" stroke="${color}" stroke-width="2"` : ''
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${width}"><path d="${path}" ${stroke}/></svg>`
    return `url("data:image/svg+xml,${encodeURIComponent(svg)}") ${span} ${color ? '' : 'fill'}/ ${span}px stretch`
  }
}

module.exports = plugin(({ addBase, addUtilities }) => {
  const themes = tokens()
  const base = themes[':root']
  const native = `(corner-shape: ${base['--corner-shape']})`
  const fallback = `@supports (-webkit-mask-box-image: none) and (not ${native})`
  const variables = { ':root': {} }
  for (const [role, { strokes, alias }] of Object.entries(roles)) {
    const radius = '--radius-' + role
    const span = '--span-' + role
    if (!/^\d+px$/.test(base[span])) throw new Error(`${span} must use whole CSS pixels`)
    const render = tile(parseInt(base[span], 10), Number(base['--corner-smoothing']))
    const mask = '--mask-' + role
    variables[':root'][mask] = render()
    const shape = {
      backgroundClip: 'border-box',
      borderRadius: '0',
      '-webkit-mask-box-image': `var(${mask})`,
    }
    for (const color of strokes) {
      const token = '--curve-' + role + '-' + color
      for (const [selector, overrides] of Object.entries(themes)) {
        const theme = { ...base, ...overrides }
        const value = theme['--' + color].replace(/var\((--[\w-]+)\)/g, (_, key) => theme[key])
        const declarations = (variables[selector] ??= {})
        declarations[token] = render(value)
      }
      shape['--curve-' + color] = 'var(' + token + ')'
    }
    const rule = {
      borderRadius: `var(${radius})`,
      ['@supports ' + native]: {
        borderRadius: `var(${span})`,
        'corner-shape': 'var(--corner-shape)',
      },
      [fallback]: shape,
    }
    addUtilities({ ['.rounded-' + role]: rule, ['.rounded-' + alias]: rule })
  }
  addBase({ [fallback]: variables })
})
