// phone-first checks shared by every story that renders at phone size: nothing
// may scroll sideways, and everything tappable must be big enough for a thumb

import { expect } from 'storybook/test'

export const VIEWPORTS = {
  phone: { name: 'Phone (Pixel 7)', styles: { width: '412px', height: '915px' }, type: 'mobile' as const },
  smallPhone: { name: 'Small phone (iPhone SE)', styles: { width: '375px', height: '667px' }, type: 'mobile' as const },
  desktop: { name: 'Desktop', styles: { width: '1440px', height: '900px' }, type: 'desktop' as const },
}

export const atPhoneSize = { viewport: { value: 'phone', isRotated: false } }
export const atSmallPhoneSize = { viewport: { value: 'smallPhone', isRotated: false } }
export const atDesktopSize = { viewport: { value: 'desktop', isRotated: false } }

/** apple's and google's minimum comfortable tap target, in css pixels */
export const MINIMUM_TAP_SIZE = 44

const tappableSelector = 'button, [role="tab"], select, input:not([type="hidden"]), nav a'

/** every visible tappable element smaller than a thumb, described for the failure message */
export function tooSmallToTap(root: ParentNode = document): string[] {
  return [...root.querySelectorAll<HTMLElement>(tappableSelector)]
    .filter((element) => element.offsetParent !== null)
    .filter((element) => tapBox(element).height < MINIMUM_TAP_SIZE - 0.5)
    .map((element) => `${element.tagName.toLowerCase()} "${(element.textContent || element.getAttribute('aria-label') || element.getAttribute('data-testid') || '').trim().slice(0, 30)}" is ${Math.round(element.getBoundingClientRect().height)}px tall`)
}

/** a checkbox is tapped through its label, so the label is what must be thumb sized */
function tapBox(element: HTMLElement): DOMRect {
  const isToggle = element instanceof HTMLInputElement && (element.type === 'checkbox' || element.type === 'radio')
  const label = isToggle ? element.closest('label') : null
  return (label ?? element).getBoundingClientRect()
}

/** elements whose right edge passes the window's, which on a phone means sideways scrolling or clipping */
export function pastTheRightEdge(root: ParentNode = document): string[] {
  const width = document.documentElement.clientWidth
  return [...root.querySelectorAll<HTMLElement>('body *')]
    .filter((element) => element.offsetParent !== null && !element.closest('[data-allow-overflow]'))
    .filter((element) => element.getBoundingClientRect().right > width + 1)
    .filter((element) => !hasScrollingAncestor(element))
    .map((element) => `${element.tagName.toLowerCase()}.${String(element.className).split(' ').slice(0, 3).join('.')} ends at ${Math.round(element.getBoundingClientRect().right)}px`)
    .slice(0, 8)
}

function hasScrollingAncestor(element: HTMLElement): boolean {
  let parent = element.parentElement
  while (parent && parent !== document.body) {
    const overflowX = getComputedStyle(parent).overflowX
    if ((overflowX === 'auto' || overflowX === 'scroll' || overflowX === 'hidden' || overflowX === 'clip') && parent.getBoundingClientRect().right <= document.documentElement.clientWidth + 1) return true
    parent = parent.parentElement
  }
  return false
}

export async function expectPhoneFriendly() {
  await expect(window.innerWidth).toBeLessThan(500)
  await expect(pastTheRightEdge()).toEqual([])
  await expect(tooSmallToTap()).toEqual([])
}
