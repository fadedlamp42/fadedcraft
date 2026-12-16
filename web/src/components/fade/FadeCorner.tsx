// Fade floating in the corner, alive: he bobs, glances around, twists to look
// behind him, jiggles, dances, holds a flower, pulls faces (:D ;) :3) and
// spins now and then. tap him and he waves ("I can help!") and opens the chat.
// when he drives the app he leaves the corner, floats to each thing, spins,
// uses it, and floats home. with the ai switched off he is not here at all.
// a `?thread=<id>` link opens the chat straight onto that thread.

import { useQuery } from '@tanstack/react-query'
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { useNavigate, useSearchParams } from 'react-router-dom'
import { fadeApi } from '../../fadeApi'
import { drive, type DriveStep } from '../../fadeDrive'
import FadeChat, { CONVERSATION_KEY } from './FadeChat'
import FadeGhost, { type Motion } from './FadeGhost'
import type { Pose } from './sprite'

const WAVE: Pose[] = ['waveUp', 'waveMiddle', 'waveUp', 'waveMiddle', 'waveUp', 'happy']
const FLIGHT_MILLISECONDS = 800
const FACES: Pose[] = ['grin', 'wink', 'catFace', 'happy', 'surprised']

const sleep = (milliseconds: number) => new Promise((resolve) => setTimeout(resolve, milliseconds))
/** how often the closed corner asks whether this device's thread grew (a pre-flight finished, a reply landed after the chat was closed) */
const NEWS_POLL_MS = 15000

/** where he rests: the bottom right corner, above the phone's tab bar */
function homePosition(width: number, height: number) {
  const desktop = window.innerWidth >= 768
  return { x: window.innerWidth - width - (desktop ? 24 : 12), y: window.innerHeight - height - (desktop ? 24 : 76) }
}

export default function FadeCorner({ newsPollMs = NEWS_POLL_MS }: { /** how often to ask whether the thread grew (stories shorten it) */ newsPollMs?: number } = {}) {
  const status = useQuery({ queryKey: ['fade'], queryFn: fadeApi.status, staleTime: 60_000 })
  const navigate = useNavigate()
  const ghost = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(false)
  const [pose, setPose] = useState<Pose>('idle')
  const [motion, setMotion] = useState<Motion>('bob')
  const [bubble, setBubble] = useState<string | null>(null)
  const [position, setPosition] = useState({ x: -200, y: -200 })
  const [driving, setDriving] = useState(false)
  const [linkedThread, setLinkedThread] = useState<string | null>(null)
  const [searchParams, setSearchParams] = useSearchParams()
  const drift = useRef(0)
  // with the chat closed, he says so when the thread this device had open grows without it
  const watchedThread = open ? null : localStorage.getItem(CONVERSATION_KEY)
  const watched = useQuery({ queryKey: ['fade-thread-watch', watchedThread], queryFn: () => fadeApi.thread(watchedThread!), enabled: !!watchedThread && !!status.data?.enabled, refetchInterval: newsPollMs, retry: false })
  const messagesSeen = useRef<{ thread: string; messages: number } | null>(null)
  const [news, setNews] = useState(false)
  useEffect(() => {
    if (!watchedThread || !watched.data) return
    const before = messagesSeen.current
    messagesSeen.current = { thread: watchedThread, messages: watched.data.messages }
    if (before && before.thread === watchedThread && watched.data.messages > before.messages) setNews(true)
  }, [watchedThread, watched.data])
  useEffect(() => {
    if (!open) return
    messagesSeen.current = null
    setNews(false)
  }, [open])

  // a thread link opens the chat on that thread once, then leaves the address clean
  const threadParameter = searchParams.get('thread')
  useEffect(() => {
    if (!threadParameter || !status.data?.enabled) return
    setLinkedThread(threadParameter)
    setOpen(true)
    setSearchParams((current) => {
      const next = new URLSearchParams(current)
      next.delete('thread')
      return next
    }, { replace: true })
  }, [threadParameter, status.data?.enabled, setSearchParams])

  const size = () => ({ width: ghost.current?.offsetWidth ?? 66, height: ghost.current?.offsetHeight ?? 60 })
  const goHome = useCallback(() => {
    const { width, height } = size()
    const home = homePosition(width, height)
    setPosition({ x: home.x + drift.current, y: home.y })
  }, [])
  useLayoutEffect(() => {
    goHome()
    window.addEventListener('resize', goHome)
    return () => window.removeEventListener('resize', goHome)
  }, [goHome, status.data?.enabled])

  /** play one move for a while, then settle back to bobbing */
  const perform = useCallback(async (move: Motion, milliseconds: number) => {
    setMotion(move)
    await sleep(milliseconds)
    setMotion('bob')
  }, [])

  useEffect(() => {
    // his idle life: every few seconds, one little thing
    const life = setInterval(async () => {
      if (driving) return
      const roll = Math.random()
      if (roll < 0.14) {
        drift.current = -Math.round(Math.random() * 56)
        goHome()
      } else if (roll < 0.28) {
        setPose('lookLeft')
        await sleep(700)
        setPose('lookRight')
        await sleep(700)
        setPose('idle')
      } else if (roll < 0.4) {
        // a twist: he turns to look behind him and back, swapping which way he faces mid-turn
        setPose('lookLeft')
        setMotion('twist')
        await sleep(550)
        setPose('lookRight')
        await sleep(550)
        setMotion('bob')
        setPose('idle')
      } else if (roll < 0.52) {
        await perform('jiggle', 1000)
      } else if (roll < 0.62) {
        await perform('dance', 1900)
      } else if (roll < 0.72) {
        setPose('holdingFlower')
        await sleep(7000)
        setPose('idle')
      } else if (roll < 0.86) {
        setPose(FACES[Math.floor(Math.random() * FACES.length)])
        await sleep(1600)
        setPose('idle')
      } else if (roll < 0.92) {
        await perform('spin', 650)
      }
    }, 7000)
    return () => clearInterval(life)
  }, [driving, goHome, perform])

  const flyTo = useCallback(async (element: HTMLElement | null) => {
    if (!element) return
    const box = element.getBoundingClientRect()
    const { width, height } = size()
    // hover just above the thing, kept on screen
    const x = Math.min(Math.max(box.left + box.width / 2 - width / 2, 4), window.innerWidth - width - 4)
    const y = Math.min(Math.max(box.top - height + 4, 4), window.innerHeight - height - 4)
    setPosition({ x, y })
    await sleep(FLIGHT_MILLISECONDS + 50)
  }, [])

  const runSteps = useCallback(
    async (steps: DriveStep[]) => {
      setOpen(false)
      setDriving(true)
      setPose('happy')
      await sleep(250)
      const stopped = await drive(steps, {
        flyTo,
        spin: () => perform('spin', 650),
        navigate: (path) => navigate(path),
        say: (text) => setBubble(text.slice(0, 80)),
      })
      drift.current = 0
      goHome()
      await sleep(FLIGHT_MILLISECONDS)
      setPose(stopped ? 'sad' : 'grin')
      setBubble(stopped ?? 'Here you go! :D')
      setDriving(false)
      await sleep(3000)
      setPose('idle')
      setBubble(null)
    },
    [flyTo, goHome, navigate, perform],
  )

  if (!status.data?.enabled) return null
  const greet = () => {
    if (driving) return
    setBubble('I can help!')
    WAVE.forEach((step, index) => setTimeout(() => setPose(step), index * 180))
    setTimeout(() => {
      setPose('idle')
      setBubble(null)
      setOpen(true)
    }, WAVE.length * 180 + 500)
  }
  return (
    <>
      {!open && (
        <button
          ref={ghost}
          data-testid="fade"
          data-driving={driving || undefined}
          aria-label="Fade, your helper"
          onClick={greet}
          className="fixed top-0 left-0 z-50 ease-in-out"
          style={{ transform: `translate(${position.x}px, ${position.y}px)`, transition: `transform ${FLIGHT_MILLISECONDS}ms` }}
        >
          {news && !bubble && (
            <span data-testid="fade-news" className="absolute -top-9 right-0 rounded-xl bg-violet-100 px-2.5 py-1 text-xs font-semibold whitespace-nowrap text-violet-950 shadow-lg">
              I have news!
            </span>
          )}
          {bubble && (
            <span data-testid="fade-bubble" className="absolute -top-9 right-0 max-w-56 truncate rounded-xl bg-violet-100 px-2.5 py-1 text-xs font-semibold whitespace-nowrap text-violet-950 shadow-lg">
              {bubble}
            </span>
          )}
          <FadeGhost pose={news && pose === 'idle' ? 'happy' : pose} pixel={3} motion={motion} />
        </button>
      )}
      {open && (
        <FadeChat
          onClose={() => {
            setOpen(false)
            setLinkedThread(null)
          }}
          onDrive={runSteps}
          onFace={setPose}
          initialThread={linkedThread}
        />
      )}
    </>
  )
}
