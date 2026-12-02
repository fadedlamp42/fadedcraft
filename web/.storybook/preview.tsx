// every story renders inside the same providers as the app (query client, router,
// toasts, the global css), with the json api answered from fixtures instead of a
// server. a story lists its api answers in `parameters.api` and its route in
// `parameters.route`; see src/storybook/mockApi.ts. `parameters.bare` drops the
// padding, for stories that render the whole app frame.

import { definePreview } from '@storybook/react-vite'
import addonDocs from '@storybook/addon-docs'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import '../src/index.css'
import { installMockApi, type ApiFixtures } from '../src/storybook/mockApi'
import { VIEWPORTS } from '../src/storybook/phone'
import { ToastProvider } from '../src/ui'

export default definePreview({
  addons: [addonDocs()],
  parameters: {
    layout: 'fullscreen',
    backgrounds: { disable: true },
    controls: { matchers: { color: /(background|color)$/i, date: /Date$/i } },
    // `globals: { viewport: { value: 'phone' } }` on a story renders it (and runs its test) at phone size
    viewport: { options: VIEWPORTS },
  },
  decorators: [
    (Story, context) => {
      installMockApi((context.parameters.api ?? {}) as ApiFixtures)
      const route = (context.parameters.route ?? { path: '*', entry: '/' }) as { path: string; entry: string }
      const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity, refetchInterval: false } } })
      return (
        <QueryClientProvider client={queryClient}>
          <MemoryRouter initialEntries={[route.entry]}>
            <ToastProvider>
              <div className={context.parameters.bare ? 'h-screen' : 'min-h-screen p-8'}>
                <Routes>
                  <Route path={route.path} element={<Story />} />
                </Routes>
              </div>
            </ToastProvider>
          </MemoryRouter>
        </QueryClientProvider>
      )
    },
  ],
})
