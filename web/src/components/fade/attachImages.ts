// screenshots for Fade: shrunk in the browser before they are sent, so a
// phone photo of a launcher costs the model about as much as a desktop
// screenshot. mirrors the limits in server/src/fade_images.rs.

/** images per message (fade_images::MAX_IMAGES_PER_MESSAGE) */
export const MAX_IMAGES = 3
/** the longest side after shrinking; text in a 1600px screenshot stays readable */
export const MAX_SIDE_PIXELS = 1600
const JPEG_QUALITY = 0.85

/** the size an image is drawn at: unchanged when it already fits, else scaled so its longest side is `maxSide` */
export function fittedSize(width: number, height: number, maxSide = MAX_SIDE_PIXELS): { width: number; height: number } {
  const longest = Math.max(width, height)
  if (longest <= maxSide) return { width, height }
  const scale = maxSide / longest
  return { width: Math.round(width * scale), height: Math.round(height * scale) }
}

/** an image file (picked, pasted or dropped) as a shrunk jpeg data url */
export async function shrinkImage(file: Blob): Promise<string> {
  const bitmap = await createImageBitmap(file)
  const size = fittedSize(bitmap.width, bitmap.height)
  const canvas = document.createElement('canvas')
  canvas.width = size.width
  canvas.height = size.height
  const context = canvas.getContext('2d')
  if (!context) throw new Error('this browser cannot draw images')
  // jpeg has no transparency: a transparent screenshot gets a white background instead of black
  context.fillStyle = '#ffffff'
  context.fillRect(0, 0, size.width, size.height)
  context.drawImage(bitmap, 0, 0, size.width, size.height)
  bitmap.close()
  return canvas.toDataURL('image/jpeg', JPEG_QUALITY)
}

/** the image files among picked, pasted or dropped files */
export function onlyImages(files: FileList | File[] | null | undefined): File[] {
  return Array.from(files ?? []).filter((file) => file.type.startsWith('image/'))
}

/** where an attached image is drawn from: a fresh data url as is, a stored one by id */
export function imageSource(image: string): string {
  return image.startsWith('data:') ? image : `/api/fade/images/${encodeURIComponent(image)}`
}
