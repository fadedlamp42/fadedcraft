import { clsx } from 'clsx'
import { Boxes, Compass, Home as HomeIcon, Server as ServerIcon } from 'lucide-react'
import { NavLink, Route, Routes } from 'react-router-dom'
import { useQuery } from '@tanstack/react-query'
import { api } from './api'
import ModDrawer from './components/ModDrawer'
import Discover from './pages/Discover'
import Home from './pages/Home'
import PackDetail from './pages/PackDetail'
import Packs from './pages/Packs'
import ServerDetail from './pages/ServerDetail'
import Servers from './pages/Servers'

function Logo() {
  return (
    <div className="flex items-center gap-3 px-2">
      <svg viewBox="0 0 16 16" className="size-9 rounded-md shadow-[0_0_24px_-4px] shadow-grass-500/60" shapeRendering="crispEdges">
        <rect width="16" height="16" fill="#3b2a1d" />
        <rect width="16" height="5" fill="#4ade80" />
        <rect y="5" width="16" height="1" fill="#22c55e" />
        <rect x="2" y="5" width="2" height="2" fill="#4ade80" />
        <rect x="9" y="5" width="3" height="2" fill="#4ade80" />
        <rect x="4" y="9" width="2" height="2" fill="#5b4330" />
        <rect x="11" y="11" width="2" height="2" fill="#5b4330" />
      </svg>
      <div>
        <div className="font-pixel text-lg leading-none text-zinc-50">fadedcraft</div>
        <div className="mt-1 text-[11px] text-zinc-500">packs that prove they boot</div>
      </div>
    </div>
  )
}

function NavItem({ to, icon, label, count, end }: { to: string; icon: React.ReactNode; label: string; count?: number; end?: boolean }) {
  return (
    <NavLink
      to={to}
      end={end}
      className={({ isActive }) =>
        clsx(
          'flex items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium transition-colors',
          isActive ? 'bg-grass-500/10 text-grass-300 ring-1 ring-grass-500/25' : 'text-zinc-400 hover:bg-ink-800 hover:text-zinc-100',
        )
      }
    >
      {icon}
      <span className="flex-1">{label}</span>
      {count !== undefined && count > 0 && <span className="rounded-md bg-ink-700 px-1.5 text-[11px] text-zinc-300">{count}</span>}
    </NavLink>
  )
}

export default function App() {
  const packs = useQuery({ queryKey: ['packs'], queryFn: api.packs })
  const servers = useQuery({ queryKey: ['servers'], queryFn: api.servers, refetchInterval: 5000 })
  const online = servers.data?.filter((entry) => entry.status.phase === 'ready' && !entry.server.ephemeral).length ?? 0
  return (
    <div className="flex h-full">
      <aside className="flex w-60 shrink-0 flex-col gap-6 border-r border-ink-800 bg-ink-950/60 px-3 py-5">
        <Logo />
        <nav className="flex flex-col gap-1">
          <NavItem to="/" end icon={<HomeIcon className="size-4" />} label="Home" />
          <NavItem to="/discover" icon={<Compass className="size-4" />} label="Discover" />
          <NavItem to="/packs" icon={<Boxes className="size-4" />} label="Packs" count={packs.data?.length} />
          <NavItem to="/servers" icon={<ServerIcon className="size-4" />} label="Servers" count={servers.data?.filter((entry) => !entry.server.ephemeral).length} />
        </nav>
        <div className="mt-auto rounded-xl border border-ink-700 bg-ink-900 p-3 text-xs text-zinc-400">
          <div className="flex items-center gap-2">
            <span className={clsx('size-2 rounded-full', online ? 'bg-grass-400 shadow-[0_0_8px] shadow-grass-400' : 'bg-zinc-600')} />
            {online} server{online === 1 ? '' : 's'} online
          </div>
          <div className="mt-1 text-zinc-500">mods from Modrinth</div>
        </div>
      </aside>
      <main className="scrollbar-thin flex-1 overflow-y-auto">
        <div className="mx-auto max-w-6xl px-8 py-8">
          <Routes>
            <Route path="/" element={<Home />} />
            <Route path="/discover" element={<Discover />} />
            <Route path="/packs" element={<Packs />} />
            <Route path="/packs/:id" element={<PackDetail />} />
            <Route path="/servers" element={<Servers />} />
            <Route path="/servers/:id" element={<ServerDetail />} />
          </Routes>
        </div>
      </main>
      <ModDrawer />
    </div>
  )
}
