import { __iconNode as box } from '@tabler/icons-react/icons/IconBox'
import { __iconNode as code } from '@tabler/icons-react/icons/IconCode'
import { __iconNode as database } from '@tabler/icons-react/icons/IconDatabase'
import { __iconNode as folder } from '@tabler/icons-react/icons/IconFolder'
import { __iconNode as user } from '@tabler/icons-react/icons/IconUser'
import { __iconNode as group } from '@tabler/icons-react/icons/IconBuilding'
import { __iconNode as tool } from '@tabler/icons-react/icons/IconTool'
import { __iconNode as note } from '@tabler/icons-react/icons/IconNotes'
import { __iconNode as idea } from '@tabler/icons-react/icons/IconBulb'
import { __iconNode as react } from '@tabler/icons-react/icons/IconBrandReact'
import { __iconNode as rust } from '@tabler/icons-react/icons/IconBrandRust'
import { __iconNode as network } from '@tabler/icons-react/icons/IconTopologyStar3'
import type { GraphPoint } from '../data/contracts'

// Tabler's vector paths render on both G6 surfaces, even offline. Only a
// technology can get a brand mark; a person or project may have the same name.
type Tone = 'accent' | 'cyan' | 'violet' | 'amber' | 'blue' | 'green' | 'muted'

function symbol(paths: typeof box, tone: Tone) {
  return { path: paths.map(([, attrs]) => attrs.d).join(' '), tone }
}

const tech = symbol(code, 'cyan')
export const networkGlyph = symbol(network, 'cyan').path
const db = symbol(database, 'violet')
const record = symbol(note, 'amber')
const other = symbol(box, 'muted')
const categories = new Map([
  ['project', symbol(folder, 'accent')],
  ['person', symbol(user, 'green')],
  ['organization', symbol(group, 'blue')],
  ['concept', symbol(idea, 'amber')],
  ['tool', symbol(tool, 'cyan')],
  ['technology', tech],
  ['database', db],
])
const technologies = new Map([
  ['react', symbol(react, 'cyan')],
  ['rust', symbol(rust, 'amber')],
])

export function nodeSymbol(node: GraphPoint, isDatabase: boolean) {
  if (node.target.kind !== 'entity') return record
  if (isDatabase) return db
  if (node.category === 'technology') return technologies.get(node.label.toLowerCase()) ?? tech
  return categories.get(node.category) ?? other
}
