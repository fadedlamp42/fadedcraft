// what a pack changes, by topic, with the mods responsible. mods that change
// the rules for every player (health, hunger, thirst) are called out first,
// because those are what make a pack feel punishing (Aged's three hearts)

import { useQuery } from '@tanstack/react-query'
import { HeartCrack } from 'lucide-react'
import { bundlesApi } from '../bundlesApi'
import { Card, ModIcon } from '../ui'

export default function PackSummaryView({ packId, revision, openMod }: { packId: string; revision: number; openMod: (projectId: string) => void }) {
  const summary = useQuery({ queryKey: ['summary', packId, revision], queryFn: () => bundlesApi.summary(packId, revision), staleTime: Infinity })
  if (summary.isLoading) return <div className="text-sm text-zinc-500">Reading what every mod does…</div>
  if (!summary.data) return <div className="text-sm text-red-300">Could not read the mods from Modrinth right now.</div>
  const { rule_changers, topics } = summary.data
  return (
    <div className="flex flex-col gap-3" data-testid="pack-summary">
      {rule_changers.length > 0 && (
        <Card className="border-amber-500/30 p-4" data-testid="rule-changers">
          <div className="flex items-center gap-2 font-semibold text-amber-300">
            <HeartCrack className="size-4" /> Changes the rules for every player
          </div>
          <ul className="mt-2 flex flex-col gap-1.5 text-sm">
            {rule_changers.map((mod) => (
              <li key={mod.project_id}>
                <button className="font-medium text-zinc-100 hover:text-grass-300" onClick={() => openMod(mod.project_id)}>
                  {mod.title}
                </button>
                <span className="text-zinc-400">: {mod.summary}</span>
              </li>
            ))}
          </ul>
        </Card>
      )}
      {topics.map((topic) => (
        <Card key={topic.key} className="p-4" data-testid={`topic-${topic.key}`}>
          <div className="font-semibold text-zinc-100">
            {topic.title} <span className="text-xs font-normal text-zinc-500">{topic.mods.length}</span>
          </div>
          <ul className="mt-2 flex flex-col gap-2">
            {topic.mods.map((mod) => (
              <li key={mod.project_id} className="flex items-start gap-3 text-sm">
                <ModIcon url={mod.icon_url} title={mod.title} size={28} />
                <div className="min-w-0">
                  <button className="font-medium text-zinc-100 hover:text-grass-300" onClick={() => openMod(mod.project_id)}>
                    {mod.title}
                  </button>
                  <div className="text-zinc-400">{mod.summary}</div>
                </div>
              </li>
            ))}
          </ul>
        </Card>
      ))}
    </div>
  )
}
