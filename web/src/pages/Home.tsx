// the front door: what fadedcraft is, how a pack becomes a running server, what
// every word means, and what is going on right now

import { useQuery } from '@tanstack/react-query'
import { ArrowRight, Boxes, Compass, Server as ServerIcon, ShieldCheck, Wrench } from 'lucide-react'
import type { ReactNode } from 'react'
import { Link } from 'react-router-dom'
import { api } from '../api'
import Term from '../components/Term'
import { GLOSSARY, glossaryOrder } from '../glossary'
import { Card, PhaseBadge, VerificationBadge } from '../ui'
import { useTitle } from '../title'

function Step({ number, icon, title, to, children }: { number: number; icon: ReactNode; title: string; to: string; children: ReactNode }) {
  return (
    <Link to={to} className="group">
      <Card className="flex h-full flex-col gap-2 p-5 transition-colors group-hover:border-grass-500/40">
        <div className="flex items-center gap-3">
          <span className="grid size-8 place-items-center rounded-full bg-grass-500 font-pixel text-sm text-ink-950">{number}</span>
          <span className="text-grass-300">{icon}</span>
          <span className="font-semibold text-zinc-50">{title}</span>
          <ArrowRight className="ml-auto size-4 text-zinc-600 group-hover:text-grass-300" />
        </div>
        <div className="text-sm leading-relaxed text-zinc-400">{children}</div>
      </Card>
    </Link>
  )
}

export default function Home() {
  useTitle(null)
  const packs = useQuery({ queryKey: ['packs'], queryFn: api.packs })
  const servers = useQuery({ queryKey: ['servers'], queryFn: api.servers, refetchInterval: 5000 })
  const hosted = servers.data?.filter((entry) => !entry.server.ephemeral) ?? []
  return (
    <div className="flex flex-col gap-8" data-testid="home">
      <header className="flex flex-col gap-3">
        <h1 className="font-pixel text-4xl text-zinc-50">fadedcraft</h1>
        <p className="max-w-3xl text-lg leading-relaxed text-zinc-300">
          Build your own Minecraft <Term id="modpack">modpack</Term>, prove it actually starts, and run it as a server your friends can join. fadedcraft picks
          compatible files, adds what mods need, refuses combinations that cannot work, and repairs the common reasons a server will not start.
        </p>
      </header>

      <section className="grid gap-3 md:grid-cols-2 xl:grid-cols-4">
        <Step number={1} icon={<Boxes className="size-4" />} title="Make a pack" to="/packs">
          Choose a <Term id="loader">mod loader</Term> and a <Term id="minecraft_version">Minecraft version</Term>. Only combinations that exist are offered.
        </Step>
        <Step number={2} icon={<Compass className="size-4" />} title="Add mods" to="/discover">
          Search Modrinth, open any mod to read about it here, and add it. <Term id="dependency">Dependencies</Term> come along automatically; mods that cannot fit say why.
        </Step>
        <Step number={3} icon={<ShieldCheck className="size-4" />} title="Verify it boots" to="/packs">
          <Term id="verify" /> starts a real throwaway server. With <Term id="autofix" /> on, fadedcraft repairs what it recognizes and tries again.
        </Step>
        <Step number={4} icon={<ServerIcon className="size-4" />} title="Host it" to="/servers">
          One click makes a server with a <Term id="join_address" />. Change settings, type commands, restart with a countdown, and keep <Term id="backup">backups</Term>.
        </Step>
      </section>

      <section className="grid gap-4 lg:grid-cols-2">
        <Card className="p-5">
          <div className="mb-3 flex items-center justify-between">
            <span className="font-semibold text-zinc-50">Your packs</span>
            <Link to="/packs" className="text-xs text-grass-300 hover:underline">
              all packs
            </Link>
          </div>
          {packs.data?.length === 0 && <div className="text-sm text-zinc-500">None yet. Start with step 1.</div>}
          <div className="flex flex-col gap-2">
            {packs.data?.slice(0, 5).map((pack) => (
              <Link key={pack.id} to={`/packs/${pack.id}`} className="flex items-center gap-3 rounded-lg bg-ink-850 px-3 py-2 text-sm hover:bg-ink-800">
                <span className="flex-1 truncate text-zinc-100">{pack.name}</span>
                <span className="text-xs text-zinc-500">{pack.latest?.mod_count ?? 0} mods</span>
                <VerificationBadge verification={pack.latest?.verification ?? null} />
              </Link>
            ))}
          </div>
        </Card>
        <Card className="p-5">
          <div className="mb-3 flex items-center justify-between">
            <span className="font-semibold text-zinc-50">Your servers</span>
            <Link to="/servers" className="text-xs text-grass-300 hover:underline">
              all servers
            </Link>
          </div>
          {hosted.length === 0 && <div className="text-sm text-zinc-500">None running. Host a pack from its page, or start a plain one.</div>}
          <div className="flex flex-col gap-2">
            {hosted.slice(0, 5).map((entry) => (
              <Link key={entry.server.id} to={`/servers/${entry.server.id}`} className="flex items-center gap-3 rounded-lg bg-ink-850 px-3 py-2 text-sm hover:bg-ink-800">
                <span className="flex-1 truncate text-zinc-100">{entry.server.name}</span>
                <span className="font-mono text-xs text-zinc-500">{entry.address}</span>
                <PhaseBadge phase={entry.status.phase} />
              </Link>
            ))}
          </div>
        </Card>
      </section>

      <section className="flex flex-col gap-3">
        <div className="flex items-center gap-2">
          <Wrench className="size-4 text-grass-300" />
          <h2 className="text-lg font-semibold text-zinc-50">What autofix repairs on its own</h2>
        </div>
        <Card className="grid gap-x-8 gap-y-2 p-5 text-sm text-zinc-300 md:grid-cols-2">
          {[
            ['Ran out of memory', 'gives the server more, one step at a time, up to 8G'],
            ['A mod needs a library that is missing', 'finds the library on Modrinth and adds it'],
            ['A mod needs a newer version of another', 'updates the outdated one'],
            ['The mod loader is too old for a mod', 'moves to the newest stable loader build'],
            ['A players-only mod crashed the server', 'keeps it for players, skips it on the server'],
            ['Java is too old or too new', 'switches the server to the Java that fits'],
            ['A mod could not patch Minecraft', 'tries the mod\u2019s newest build'],
            ['The port is taken', 'moves the server to a free one'],
            ['A download failed during install', 'tries the install again'],
            ['The world took too long to generate', 'turns off the freeze watchdog'],
            ['A duplicate mod file', 'deletes the copy that is not in the pack'],
            ['Minecraft\u2019s crash report names a mod', 'tries that mod\u2019s newest build'],
          ].map(([problem, repair]) => (
            <div key={problem}>
              <span className="text-zinc-100">{problem}:</span> <span className="text-zinc-400">{repair}.</span>
            </div>
          ))}
          <div className="text-zinc-400 md:col-span-2">
            Some calls stay yours, one click each: which of two clashing mods to remove, restoring a damaged world from a backup, and using less memory when the computer itself runs out. Every repair to a pack is a new <Term id="revision" />, so you can see it and undo it.
          </div>
        </Card>
      </section>

      <section className="flex flex-col gap-3" data-testid="glossary">
        <h2 className="text-lg font-semibold text-zinc-50">Words you will see</h2>
        <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
          {glossaryOrder.map((key) => (
            <Card key={key} className="p-4">
              <div className="font-semibold text-zinc-100">{GLOSSARY[key].term}</div>
              <div className="mt-1 text-sm leading-relaxed text-zinc-400">{GLOSSARY[key].short}</div>
              {GLOSSARY[key].long && <div className="mt-1 text-xs leading-relaxed text-zinc-500">{GLOSSARY[key].long}</div>}
            </Card>
          ))}
        </div>
      </section>
    </div>
  )
}
