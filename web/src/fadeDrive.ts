// Fade driving the app: he floats to each thing, spins, and uses it.
//
// the same fence as the server (server/src/fade_tools.rs is_allowed_click /
// is_allowed_path), enforced again here before every click: he may move around,
// open and close things and type into search boxes, never save, apply, delete,
// start or stop. those buttons stay with the person.

export type DriveStep = { go_to?: string; click?: string; type_into?: string; text?: string; say?: string }

const CLICKABLE = /^(tab-[a-z]+|server-tab-[a-z]+|drawer-tab-[a-z]+|drawer-close|open-[A-Za-z0-9_-]+|term-[a-z_]+|new-pack|new-bundle|new-server|make-bundle|topbar-settings|fade-close)$/
const PATH = /^\/((packs|bundles|servers)(\/[A-Za-z0-9_-]{1,40})?|discover|settings)?(\?mod=[A-Za-z0-9_-]{1,64})?$/
export const TYPEABLE = ['search', 'bundle-search']

export const isAllowedClick = (target: string) => CLICKABLE.test(target)
export const isAllowedPath = (path: string) => PATH.test(path)

const isVisible = (element: HTMLElement) => element.offsetParent !== null || getComputedStyle(element).position === 'fixed'

/** what Fade can see and use right now, sent with every message so he names real targets */
export function screenSnapshot(root: ParentNode = document): { target: string; label: string }[] {
  const items: { target: string; label: string }[] = []
  root.querySelectorAll<HTMLElement>('[data-testid]').forEach((element) => {
    const target = element.dataset.testid ?? ''
    if (!isVisible(element) || !(isAllowedClick(target) || TYPEABLE.includes(target))) return
    const label = (element.getAttribute('aria-label') || element.getAttribute('placeholder') || element.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 60)
    items.push({ target, label })
  })
  root.querySelectorAll<HTMLAnchorElement>('a[href^="/"]').forEach((link) => {
    const path = link.getAttribute('href') ?? ''
    if (isVisible(link) && isAllowedPath(path)) items.push({ target: path, label: (link.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 60) })
  })
  const seen = new Set<string>()
  return items.filter((item) => !seen.has(item.target) && seen.add(item.target)).slice(0, 80)
}

const sleep = (milliseconds: number) => new Promise((resolve) => setTimeout(resolve, milliseconds))

async function waitForTarget(selector: string, timeout = 4000): Promise<HTMLElement | null> {
  const started = Date.now()
  while (Date.now() - started < timeout) {
    const found = [...document.querySelectorAll<HTMLElement>(selector)].find(isVisible)
    if (found) return found
    await sleep(100)
  }
  return null
}

/** what the corner gives the driver: move him, make him spin, change page, show words */
export interface Body {
  flyTo: (element: HTMLElement | null) => Promise<void>
  spin: () => Promise<void>
  navigate: (path: string) => void
  say: (text: string) => void
}

/** set an input's value the way typing does, so react sees it */
function typeInto(input: HTMLInputElement, text: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set
  setter?.call(input, text)
  input.dispatchEvent(new Event('input', { bubbles: true }))
  input.form?.requestSubmit()
}

/** run the steps in order; returns why it stopped early, or null when every step ran */
export async function drive(steps: DriveStep[], body: Body): Promise<string | null> {
  for (const step of steps) {
    if (step.say) body.say(step.say)
    if (step.go_to) {
      if (!isAllowedPath(step.go_to)) return `${step.go_to} is not a page I can go to`
      // float to the menu link when it is on screen, so the person sees where it lives
      const link = step.go_to.includes('?') ? null : await waitForTarget(`a[href="${step.go_to}"]`, 200)
      await body.flyTo(link)
      await body.spin()
      if (link) link.click()
      else body.navigate(step.go_to)
      await sleep(500)
    }
    if (step.click) {
      if (!isAllowedClick(step.click)) return `I'm not allowed to press ${step.click}; that one is yours`
      const element = await waitForTarget(`[data-testid="${step.click}"]`)
      if (!element) return `I couldn't find ${step.click} on this page`
      element.scrollIntoView({ block: 'center', behavior: 'smooth' })
      await sleep(350)
      await body.flyTo(element)
      await body.spin()
      element.click()
      await sleep(400)
    }
    if (step.type_into) {
      if (!TYPEABLE.includes(step.type_into)) return `I can only type into search boxes`
      const element = await waitForTarget(`[data-testid="${step.type_into}"]`)
      if (!(element instanceof HTMLInputElement)) return `I couldn't find the ${step.type_into} box`
      element.scrollIntoView({ block: 'center', behavior: 'smooth' })
      await sleep(350)
      await body.flyTo(element)
      await body.spin()
      element.focus()
      typeInto(element, step.text ?? '')
      await sleep(600)
    }
  }
  return null
}
