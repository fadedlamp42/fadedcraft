// a mod's description (markdown with html, as authors write it on modrinth),
// rendered safely and styled like the rest of the app. links to other modrinth
// projects open in the drawer instead of leaving fadedcraft.

import ReactMarkdown from 'react-markdown'
import rehypeRaw from 'rehype-raw'
import rehypeSanitize, { defaultSchema } from 'rehype-sanitize'
import remarkGfm from 'remark-gfm'
import { useOpenMod } from './ModDrawer'

const schema = {
  ...defaultSchema,
  tagNames: [...(defaultSchema.tagNames ?? []), 'center', 'details', 'summary', 'iframe'],
  attributes: {
    ...defaultSchema.attributes,
    img: [...(defaultSchema.attributes?.img ?? []), 'width', 'height', 'align'],
    iframe: ['src', 'width', 'height', 'allowfullscreen'],
    '*': [...(defaultSchema.attributes?.['*'] ?? []), 'align'],
  },
}

const MODRINTH_PROJECT = /^https?:\/\/(?:www\.)?modrinth\.com\/(?:mod|modpack|plugin|datapack|resourcepack|shader|project)\/([^/?#]+)/

export default function ModBody({ markdown }: { markdown: string }) {
  const openMod = useOpenMod()
  return (
    <div className="mod-body text-sm leading-relaxed text-zinc-300" data-testid="mod-body">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={[rehypeRaw, [rehypeSanitize, schema]]}
        components={{
          a: ({ href, children }) => {
            const inApp = href?.match(MODRINTH_PROJECT)
            if (inApp)
              return (
                <a
                  href={`?mod=${inApp[1]}`}
                  onClick={(event) => {
                    event.preventDefault()
                    openMod(inApp[1])
                  }}
                >
                  {children}
                </a>
              )
            return (
              <a href={href} target="_blank" rel="noreferrer">
                {children}
              </a>
            )
          },
          iframe: ({ src }) =>
            src?.includes('youtube') ? (
              <iframe src={src} className="aspect-video w-full rounded-lg" allowFullScreen />
            ) : null,
        }}
      >
        {markdown}
      </ReactMarkdown>
    </div>
  )
}
