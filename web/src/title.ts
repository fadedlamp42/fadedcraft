// the browser tab's title: "<what you are looking at> - fadedcraft", or just
// "fadedcraft" on the home page and while a page is still loading its name

import { useEffect } from 'react'

export const APP_NAME = 'fadedcraft'

export function pageTitle(subject: string | null | undefined): string {
  const trimmed = subject?.trim()
  return trimmed ? `${trimmed} - ${APP_NAME}` : APP_NAME
}

/** set the tab title while this page is shown; `null` while its name is still loading */
export function useTitle(subject: string | null | undefined) {
  useEffect(() => {
    document.title = pageTitle(subject)
  }, [subject])
}
