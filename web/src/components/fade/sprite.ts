// Fade's sprite: a 16-bit pixel ghost, drawn as text (see components/PixelSprite).
// one character per pixel: o outline, w body, s shade, h shine, k eyes, p blush,
// m mouth, g stem, r petals, y flower center, c particle. edit a frame by
// editing its rows; every frame has a story under Fade/Sprite.

import type { Frame, Palette } from '../PixelSprite'

export const palette: Palette = {
  o: '#2e1065',
  w: '#f5f3ff',
  s: '#ddd6fe',
  h: '#ffffff',
  k: '#1e1b4b',
  p: '#f9a8d4',
  m: '#4c1d95',
  g: '#22c55e',
  r: '#f472b6',
  y: '#fde047',
  c: '#c4b5fd',
}

export const idle: Frame = [
  '.......oooooooo.......',
  '.....oowwwwwwwwoo.....',
  '....owwwwwwwwwwwwo....',
  '...owhhwwwwwwwwwwwo...',
  '...owhwwwwwwwwwwwwo...',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwkkwwwwkkwwwwo..',
  '..owwwwkkwwwwkkwwwwo..',
  '..owwwpwwwwwwwwpwwwo..',
  '..owwwwwwwmmwwwwwwwo..',
  '.oowwwwwwwwwwwwwwwsoo.',
  'owowwwwwwwwwwwwwwssowo',
  '.oowwwwwwwwwwwwwwssoo.',
  '..owwwwwwwwwwwwwwwso..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwoowwwwoowwwwo..',
  '...oooo..oooo..oooo...',
]

export const blink: Frame = [
  '.......oooooooo.......',
  '.....oowwwwwwwwoo.....',
  '....owwwwwwwwwwwwo....',
  '...owhhwwwwwwwwwwwo...',
  '...owhwwwwwwwwwwwwo...',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwkkwwwwkkwwwwo..',
  '..owwwpwwwwwwwwpwwwo..',
  '..owwwwwwwmmwwwwwwwo..',
  '.oowwwwwwwwwwwwwwwsoo.',
  'owowwwwwwwwwwwwwwssowo',
  '.oowwwwwwwwwwwwwwssoo.',
  '..owwwwwwwwwwwwwwwso..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwoowwwwoowwwwo..',
  '...oooo..oooo..oooo...',
]

export const happy: Frame = [
  '.......oooooooo.......',
  '.....oowwwwwwwwoo.....',
  '....owwwwwwwwwwwwo....',
  '...owhhwwwwwwwwwwwo...',
  '...owhwwwwwwwwwwwwo...',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwkkwwwwkkwwwwo..',
  '..owwwkwwkwwkwwkwwwo..',
  '..owwwpwwwwwwwwpwwwo..',
  '..owwwwwwwmmwwwwwwwo..',
  '.oowwwwwwwwwwwwwwwsoo.',
  'owowwwwwwwwwwwwwwssowo',
  '.oowwwwwwwwwwwwwwssoo.',
  '..owwwwwwwwwwwwwwwso..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwoowwwwoowwwwo..',
  '...oooo..oooo..oooo...',
]

export const waveUp: Frame = [
  '.......oooooooo.......',
  '.....oowwwwwwwwoo.....',
  '....owwwwwwwwwwwwo....',
  '...owhhwwwwwwwwwwwo...',
  '...owhwwwwwwwwwwwwo...',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwkkwwwwkkwwwwoo.',
  '..owwwwkkwwwwkkwwwwowo',
  '..owwwpwwwwwwwwpwwwowo',
  '..owwwwwwwmmwwwwwwwowo',
  '.oowwwwwwwwwwwwwwwsoo.',
  'owowwwwwwwwwwwwwwsso..',
  '.oowwwwwwwwwwwwwwsso..',
  '..owwwwwwwwwwwwwwwso..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwoowwwwoowwwwo..',
  '...oooo..oooo..oooo...',
]

export const waveMiddle: Frame = [
  '.......oooooooo.......',
  '.....oowwwwwwwwoo.....',
  '....owwwwwwwwwwwwo....',
  '...owhhwwwwwwwwwwwo...',
  '...owhwwwwwwwwwwwwo...',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwkkwwwwkkwwwwo..',
  '..owwwwkkwwwwkkwwwwo..',
  '..owwwpwwwwwwwwpwwwo.o',
  '..owwwwwwwmmwwwwwwwoow',
  '.oowwwwwwwwwwwwwwwsowo',
  'owowwwwwwwwwwwwwwssoo.',
  '.oowwwwwwwwwwwwwwsso..',
  '..owwwwwwwwwwwwwwwso..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwoowwwwoowwwwo..',
  '...oooo..oooo..oooo...',
]

export const holdingFlower: Frame = [
  '.......oooooooo.......',
  '.....oowwwwwwwwoo.....',
  '....owwwwwwwwwwwwo....',
  '...owhhwwwwwwwwwwwo...',
  '...owhwwwwwwwwwwwwo...',
  '.rowwwwwwwwwwwwwwwwo..',
  'ryowwwwkkwwwwkkwwwwo..',
  '.rowwwwkkwwwwkkwwwwo..',
  '.gowwwpwwwwwwwwpwwwo..',
  '.gowwwwwwwmmwwwwwwwo..',
  '.oowwwwwwwwwwwwwwwsoo.',
  'owowwwwwwwwwwwwwwssowo',
  '.oowwwwwwwwwwwwwwssoo.',
  '..owwwwwwwwwwwwwwwso..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwoowwwwoowwwwo..',
  '...oooo..oooo..oooo...',
]

export const sad: Frame = [
  '.......oooooooo.......',
  '.....oowwwwwwwwoo.....',
  '....owwwwwwwwwwwwo....',
  '...owhhwwwwwwwwwwwo...',
  '...owhwwwwwwwwwwwwo...',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwkkwwwwkkwwwwo..',
  '..owwwwkkwwwwkkwwwwo..',
  '..owwwpwwwwwwwwpwwwo..',
  '..owwwwwwwmmwwwwwwwo..',
  '.oowwwwwwmwwmwwwwwsoo.',
  'owowwwwwwwwwwwwwwssowo',
  '.oowwwwwwwwwwwwwwssoo.',
  '..owwwwwwwwwwwwwwwso..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwwwwwwwwwwwwwo..',
  '..owwwwoowwwwoowwwwo..',
  '...oooo..oooo..oooo...',
]

export const digitFour: Frame = [
  'c.c',
  'c.c',
  'ccc',
  '..c',
  '..c',
]

export const digitTwo: Frame = [
  'ccc',
  '..c',
  'ccc',
  'c..',
  'ccc',
]

export const wisp: Frame = [
  '.c.',
  'ccc',
  '.c.',
]

/** every pose, for stories and for picking by name */
export const poses = { idle, blink, happy, waveUp, waveMiddle, holdingFlower, sad } as const
export type Pose = keyof typeof poses
