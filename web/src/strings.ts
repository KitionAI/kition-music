import type { Catalog } from '@kition/base/editor'
import { ARRANGE } from './strings/arrange'
import { MIXER } from './strings/mixer'
import { NOTES } from './strings/notes'
import { RECORDINGS } from './strings/recordings'
import { SHELL } from './strings/shell'
import { TEMPO } from './strings/tempo'
import { words, type Words } from './strings/words'

/** What the frame says, and the export dialog. */
const FRAME = words({
  en: {
    noHost: 'This is the Music editor. Open a song in Kition to use it.',
    length: '{time} · {bars} bars',
    'tracks.one': '{count} track',
    'tracks.other': '{count} tracks',
    zoomIn: 'Zoom In',
    zoomOut: 'Zoom Out',
    zoomToFit: 'Zoom to Fit',
    'export.wav': 'WAV sound',
    'export.mid': 'MIDI file',
    'export.bitDepth': 'Bit depth',
    'export.bits': '{bits} bit',
    'export.floating': '{bits} bit floating point',
    'export.stems': 'A file for each track',
  },
  zh: {
    noHost: '这是音乐编辑器，请在 Kition 中打开一首歌曲。',
    length: '{time} · {bars} 小节',
    'tracks.one': '{count} 条轨道',
    'tracks.other': '{count} 条轨道',
    zoomIn: '放大',
    zoomOut: '缩小',
    zoomToFit: '适合窗口',
    'export.wav': 'WAV 声音',
    'export.mid': 'MIDI 文件',
    'export.bitDepth': '位深',
    'export.bits': '{bits} 位',
    'export.floating': '{bits} 位浮点',
    'export.stems': '每条轨道一个文件',
  },
})

const PARTS: readonly Words[] = [FRAME, SHELL, TEMPO, ARRANGE, NOTES, MIXER, RECORDINGS]
const all = (language: 'en' | 'zh') => Object.assign({}, ...PARTS.map((part) => part[language])) as Catalog

/** The editor's own strings (`en-US` is required; others fall back to it). */
export const CATALOGS: Record<string, Catalog> = { 'en-US': all('en'), 'zh-CN': all('zh') }

/** The engine's English titles and menu names in other languages (kit-editor's `phrase`). */
const ZH: Readonly<Record<string, string>> = {
  ...(Object.assign({}, ...PARTS.map((part) => part.names ?? {})) as Record<string, string>),
  File: '文件',
  Edit: '编辑',
  View: '视图',
  Undo: '撤销',
  Redo: '重做',
  Delete: '删除',
  Duplicate: '复制一份',
  'Song settings': '歌曲设置',
  'Rename song': '重命名歌曲',
  Tempo: '速度',
  'Time signature': '拍号',
  'Fit length': '适配时长',
  Section: '段落',
  'Section settings': '段落设置',
  'Rename section': '重命名段落',
  'Move section': '移动段落',
  Track: '轨道',
  Mixer: '混音器',
  'Rename track': '重命名轨道',
  'Move track': '移动轨道',
  'Change instrument': '更换乐器',
  'Instrument parameters': '乐器参数',
  'Add effect': '添加效果',
  'Effect parameters': '效果参数',
  'Move effect': '移动效果',
  Send: '发送',
  'Send level': '发送电平',
  Automation: '自动化',
  Pattern: '乐句',
  'Pattern settings': '乐句设置',
  'Rename pattern': '重命名乐句',
  'Add notes': '添加音符',
  'Change notes': '修改音符',
  'Move notes': '移动音符',
  Quantize: '量化',
  Clip: '片段',
  'Clip settings': '片段设置',
  'Move clips': '移动片段',
  'Split clip': '拆分片段',
  'Make unique': '变为独立乐句',
  'Read notes': '读取音符',
  'Instruments and effects': '乐器与效果',
  Inspect: '检查',
  Picture: '图片',
  Measure: '测量',
}

/** kit-editor's `phrase` for `locale`: Chinese, else the English. */
export function phrasesFor(locale: string): (english: string) => string {
  const table = locale.split('-')[0] === 'zh' ? ZH : {}
  return (english) => table[english] ?? english
}
