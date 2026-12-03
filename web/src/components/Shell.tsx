// the frame around every page: a sidebar from tablet width up, and on a phone a
// slim top bar plus a bottom tab bar in thumb reach. pages render as children,
// so storybook can show a page inside the real frame at any viewport.

import { clsx } from 'clsx'
import { Boxes, Compass, Home as HomeIcon, Layers, Server as ServerIcon, Settings as SettingsIcon } from 'lucide-react'
import type { ReactNode } from 'react'
import { Link, NavLink } from 'react-router-dom'

export function Logo({ compact }: { compact?: boolean }) {
  return (
    <div className="flex items-center gap-3 px-2">
      <svg viewBox="0 0 16 16" className={clsx('rounded-md shadow-[0_0_24px_-4px] shadow-grass-500/60', compact ? 'size-7' : 'size-9')} shapeRendering="crispEdges">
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
        {!compact && <div className="mt-1 text-[11px] text-zinc-500">packs that prove they boot</div>}
      </div>
    </div>
  )
}

type Destination = { to: string; label: string; icon: ReactNode; end?: boolean; count?: number }

function SidebarLink({ destination }: { destination: Destination }) {
  return (
    <NavLink
      to={destination.to}
      end={destination.end}
      className={({ isActive }) =>
        clsx(
          'flex items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium transition-colors',
          isActive ? 'bg-grass-500/10 text-grass-300 ring-1 ring-grass-500/25' : 'text-zinc-400 hover:bg-ink-800 hover:text-zinc-100',
        )
      }
    >
      {destination.icon}
      <span className="flex-1">{destination.label}</span>
      {destination.count !== undefined && destination.count > 0 && <span className="rounded-md bg-ink-700 px-1.5 text-[11px] text-zinc-300">{destination.count}</span>}
    </NavLink>
  )
}

function TabLink({ destination }: { destination: Destination }) {
  return (
    <NavLink
      to={destination.to}
      end={destination.end}
      data-testid={`tab-${destination.label.toLowerCase()}`}
      className={({ isActive }) =>
        clsx('flex min-h-14 flex-1 flex-col items-center justify-center gap-1 text-[11px] font-medium', isActive ? 'text-grass-300' : 'text-zinc-500')
      }
    >
      <span className="relative">
        {destination.icon}
        {destination.count !== undefined && destination.count > 0 && (
          <span className="absolute -top-1.5 -right-3 rounded-full bg-ink-700 px-1 text-[10px] leading-4 text-zinc-200">{destination.count}</span>
        )}
      </span>
      {destination.label}
    </NavLink>
  )
}

export default function Shell({ children, packCount, bundleCount, serverCount, onlineCount, corner }: {
  children: ReactNode
  packCount?: number
  bundleCount?: number
  serverCount?: number
  onlineCount: number
  /** floats above everything in the bottom corner (Fade lives here) */
  corner?: ReactNode
}) {
  const destinations: Destination[] = [
    { to: '/', label: 'Home', icon: <HomeIcon className="size-5 md:size-4" />, end: true },
    { to: '/discover', label: 'Discover', icon: <Compass className="size-5 md:size-4" /> },
    { to: '/packs', label: 'Packs', icon: <Boxes className="size-5 md:size-4" />, count: packCount },
    { to: '/bundles', label: 'Bundles', icon: <Layers className="size-5 md:size-4" />, count: bundleCount },
    { to: '/servers', label: 'Servers', icon: <ServerIcon className="size-5 md:size-4" />, count: serverCount },
  ]
  return (
    <div className="flex h-full flex-col md:flex-row">
      <aside data-testid="sidebar" className="hidden w-60 shrink-0 flex-col gap-6 border-r border-ink-800 bg-ink-950/60 px-3 py-5 md:flex">
        <Logo />
        <nav className="flex flex-col gap-1">
          {destinations.map((destination) => (
            <SidebarLink key={destination.to} destination={destination} />
          ))}
          <SidebarLink destination={{ to: '/settings', label: 'Settings', icon: <SettingsIcon className="size-4" /> }} />
        </nav>
        <div className="mt-auto rounded-xl border border-ink-700 bg-ink-900 p-3 text-xs text-zinc-400">
          <div className="flex items-center gap-2">
            <span className={clsx('size-2 rounded-full', onlineCount ? 'bg-grass-400 shadow-[0_0_8px] shadow-grass-400' : 'bg-zinc-600')} />
            {onlineCount} server{onlineCount === 1 ? '' : 's'} online
          </div>
          <div className="mt-1 text-zinc-500">mods from Modrinth</div>
        </div>
      </aside>
      <header data-testid="topbar" className="flex items-center justify-between border-b border-ink-800 bg-ink-950/80 px-3 py-2.5 md:hidden">
        <Logo compact />
        <span className="flex items-center gap-1 text-xs text-zinc-400">
          <span className={clsx('size-2 rounded-full', onlineCount ? 'bg-grass-400 shadow-[0_0_8px] shadow-grass-400' : 'bg-zinc-600')} />
          {onlineCount} online
          <Link to="/settings" aria-label="Settings" data-testid="topbar-settings" className="ml-1 grid size-11 place-items-center rounded-lg text-zinc-400 hover:text-zinc-100">
            <SettingsIcon className="size-5" />
          </Link>
        </span>
      </header>
      <main className="scrollbar-thin min-w-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-6xl px-4 pt-5 pb-28 md:px-8 md:py-8">{children}</div>
      </main>
      <nav
        data-testid="tabbar"
        className="fixed inset-x-0 bottom-0 z-20 flex border-t border-ink-800 bg-ink-950/95 pb-[env(safe-area-inset-bottom)] backdrop-blur md:hidden"
      >
        {destinations.map((destination) => (
          <TabLink key={destination.to} destination={destination} />
        ))}
      </nav>
      {corner}
    </div>
  )
}
