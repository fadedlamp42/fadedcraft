// answer the app's fetch calls from fixtures, so components and whole pages render
// in storybook (and its interaction tests) without a server. the longest matching
// path prefix wins; a function fixture gets the request and returns the body.
// EventSource (the live console) is replaced by one that stays quiet.

export type Fixture = unknown | ((url: URL, init?: RequestInit) => unknown)
export type ApiFixtures = Record<string, Fixture>

/** requests the stories made, newest last, for assertions in play functions */
export const requests: { method: string; path: string; body: unknown }[] = []

/** json bodies parsed; an uploaded file recorded by name and size, since it is not json */
function describeBody(body: BodyInit | null | undefined): unknown {
  if (!body) return undefined
  if (body instanceof Blob) return { file: body instanceof File ? body.name : 'blob', size: body.size }
  return JSON.parse(String(body))
}

export function installMockApi(fixtures: ApiFixtures) {
  requests.length = 0
  window.fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = new URL(typeof input === 'string' ? input : input instanceof URL ? input.href : input.url, window.location.origin)
    const method = (init?.method ?? 'GET').toUpperCase()
    requests.push({ method, path: url.pathname + url.search, body: describeBody(init?.body) })
    const keys = Object.keys(fixtures)
      .filter((key) => {
        const [keyMethod, keyPath] = key.includes(' ') ? key.split(' ') : ['', key]
        return (!keyMethod || keyMethod === method) && (url.pathname + url.search).startsWith(keyPath)
      })
      .sort((a, b) => b.length - a.length)
    if (!keys.length) return new Response(JSON.stringify({ error: `no fixture for ${method} ${url.pathname}` }), { status: 404 })
    const fixture = fixtures[keys[0]]
    const body = typeof fixture === 'function' ? (fixture as (url: URL, init?: RequestInit) => unknown)(url, init) : fixture
    return new Response(JSON.stringify(body), { status: 200, headers: { 'content-type': 'application/json' } })
  }
  class QuietEventSource {
    onmessage: ((event: MessageEvent) => void) | null = null
    close() {}
  }
  Object.defineProperty(window, 'EventSource', { value: QuietEventSource, configurable: true, writable: true })
}
