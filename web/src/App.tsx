import { Route, Routes } from 'react-router-dom'
import { useQuery } from '@tanstack/react-query'
import { api } from './api'
import { bundlesApi } from './bundlesApi'
import FadeCorner from './components/fade/FadeCorner'
import ModDrawer from './components/ModDrawer'
import Shell from './components/Shell'
import BundleDetail from './pages/BundleDetail'
import Bundles from './pages/Bundles'
import Discover from './pages/Discover'
import Home from './pages/Home'
import PackDetail from './pages/PackDetail'
import Packs from './pages/Packs'
import ServerDetail from './pages/ServerDetail'
import Servers from './pages/Servers'
import Settings from './pages/Settings'

export default function App() {
  const packs = useQuery({ queryKey: ['packs'], queryFn: api.packs })
  const bundles = useQuery({ queryKey: ['bundles'], queryFn: bundlesApi.list })
  const servers = useQuery({ queryKey: ['servers'], queryFn: api.servers, refetchInterval: 5000 })
  const online = servers.data?.filter((entry) => entry.status.phase === 'ready' && !entry.server.ephemeral).length ?? 0
  return (
    <Shell packCount={packs.data?.length} bundleCount={bundles.data?.length} serverCount={servers.data?.filter((entry) => !entry.server.ephemeral).length} onlineCount={online} corner={<FadeCorner />}>
      <Routes>
        <Route path="/" element={<Home />} />
        <Route path="/discover" element={<Discover />} />
        <Route path="/packs" element={<Packs />} />
        <Route path="/packs/:id" element={<PackDetail />} />
        <Route path="/bundles" element={<Bundles />} />
        <Route path="/bundles/:id" element={<BundleDetail />} />
        <Route path="/servers" element={<Servers />} />
        <Route path="/servers/:id" element={<ServerDetail />} />
        <Route path="/settings" element={<Settings />} />
      </Routes>
      <ModDrawer />
    </Shell>
  )
}
