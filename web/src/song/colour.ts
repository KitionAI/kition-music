import type { Song, Track } from './model'

/** Hues that are told apart beside one another, for tracks nobody gave a color. */
const HUES = [190, 45, 300, 140, 15, 250, 90, 340]

/** A track's color as CSS: its own, or one by its place in the song, which is legible on a light and a dark ground. */
export function trackColour(song: Song, track: Track): string {
  if (track.color) return track.color
  if (track.kind === 'master') return 'oklch(0.6 0 0)'
  return `oklch(0.64 0.12 ${HUES[Math.max(0, song.tracks.indexOf(track)) % HUES.length]})`
}

/** The colors offered for a track or a section. */
export const COLOURS = ['#0F766E', '#0369A1', '#6D28D9', '#BE185D', '#B91C1C', '#C2410C', '#A16207', '#4D7C0F'] as const
