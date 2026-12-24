import { useAppearance, setAppearance } from '../shared/appearance'
import { Tabs, TabsList, TabsTrigger, TabsContent } from '@/components/ui/tabs'

const themes = [
  ['dark', '深色'],
  ['light', '浅色'],
  ['system', '跟随系统'],
] as const

export function Appearance() {
  const theme = useAppearance()
  return (
    <Tabs
      value={theme}
      onValueChange={(value) => {
        const next = themes.find(([id]) => id === value)
        if (next) setAppearance(next[0])
      }}
    >
      <TabsList className="w-fit rounded-popup p-[var(--item-inset)]" aria-label="主题">
        {themes.map(([id, label]) => (
          <TabsTrigger key={id} value={id}>
            {label}
          </TabsTrigger>
        ))}
      </TabsList>
      {themes.map(([id]) => (
        <TabsContent key={id} value={id}>
          {id === 'system' && <p className="px-2.5 py-2 text-muted-foreground">外观随系统切换。</p>}
        </TabsContent>
      ))}
    </Tabs>
  )
}
