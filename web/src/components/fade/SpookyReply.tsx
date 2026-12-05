// Fade's replies appear word by word: each word fades in from a blur, drifts up
// past its spot with a little wobble and settles (index.css, `spooky-in`), then
// the reply glows faintly once. plain CSS; this file only wraps each word of the
// rendered markdown in a span that knows when to start. only replies that just
// arrived animate, a tap finishes at once, and "reduce motion" turns it all off.

import { useState, type ReactNode } from 'react'
import Markdown, { type Components } from 'react-markdown'

/** each word starts this long after the previous one, unless the reply is long */
const WORD_STEP_MS = 35
/** however long the reply, the last word starts by then */
const LONGEST_REVEAL_MS = 2500
/** one word's own animation */
export const WORD_MS = 700

/** the delay between words and when the whole reply has settled */
export function revealTiming(words: number): { stepMs: number; totalMs: number } {
  const stepMs = words > 1 ? Math.min(WORD_STEP_MS, LONGEST_REVEAL_MS / (words - 1)) : 0
  return { stepMs, totalMs: Math.round(stepMs * Math.max(words - 1, 0) + WORD_MS) }
}

/** words in a reply, the way the reveal counts them (markdown marks are not words) */
export function countWords(markdown: string): number {
  return markdown.replace(/[*_`#>[\]()-]/g, ' ').split(/\s+/).filter(Boolean).length
}

type HastNode = { type: string; value?: string; tagName?: string; properties?: Record<string, unknown>; children?: HastNode[] }

/** a rehype step: every word of every text node becomes <span class="spooky-word" style="--spooky-delay:Nms"> */
export function rehypeSpookyWords() {
  return (tree: HastNode) => {
    const texts: HastNode[] = []
    const collect = (node: HastNode) => {
      if (node.type === 'text') texts.push(node)
      // code keeps its exact characters and is revealed whole
      if (node.tagName === 'code' || node.tagName === 'pre') return
      node.children?.forEach(collect)
    }
    collect(tree)
    const words = texts.reduce((total, text) => total + (text.value ?? '').split(/\s+/).filter(Boolean).length, 0)
    const { stepMs } = revealTiming(words)
    let index = 0
    const split = (node: HastNode): HastNode[] => {
      if (node.type === 'text') {
        return (node.value ?? '').split(/(\s+)/).filter((part) => part !== '').map((part) =>
          /^\s+$/.test(part)
            ? { type: 'text', value: part }
            : { type: 'element', tagName: 'span', properties: { className: ['spooky-word'], style: `--spooky-delay:${Math.round(index++ * stepMs)}ms` }, children: [{ type: 'text', value: part }] },
        )
      }
      if (node.children && node.tagName !== 'code' && node.tagName !== 'pre') node.children = node.children.flatMap(split)
      return [node]
    }
    split(tree)
  }
}

/** a reply: animated when it just arrived and not yet tapped, plain otherwise */
export default function SpookyReply({ content, fresh, components }: { content: string; fresh: boolean; components: Components }) {
  const [finished, setFinished] = useState(false)
  if (!fresh || finished) return <Markdown components={components}>{content}</Markdown>
  const { totalMs } = revealTiming(countWords(content))
  return (
    <div
      data-testid="spooky-reply"
      className="spooky-glow"
      style={{ '--glow-delay': `${totalMs}ms` } as React.CSSProperties}
      // a tap shows the whole reply at once
      onClick={() => setFinished(true)}
    >
      <Markdown components={components} rehypePlugins={[rehypeSpookyWords]}>
        {content}
      </Markdown>
    </div>
  )
}

/** proposal cards wait for the reply above them to finish appearing */
export function AfterReply({ delayMs, children }: { delayMs: number; children: ReactNode }) {
  return (
    <div className="spooky-card" style={{ animationDelay: `${delayMs}ms` }}>
      {children}
    </div>
  )
}
