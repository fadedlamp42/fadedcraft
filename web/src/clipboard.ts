// the clipboard, where the browser allows it: https or localhost only (see components/CopyButton.tsx)

/** whether this page may write to the clipboard (https or localhost) */
export function clipboardAvailable(): boolean {
  return typeof window !== 'undefined' && window.isSecureContext === true && typeof navigator.clipboard?.writeText === 'function'
}

/** copy if the browser allows it; false means the person has to copy by hand */
export async function copyText(text: string): Promise<boolean> {
  if (!clipboardAvailable()) return false
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    return false
  }
}
