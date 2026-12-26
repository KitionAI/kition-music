import { words } from './words'

/** The song's tempo and its changes. */
export const TEMPO = words({
  en: {
    tempo: 'BPM',
    'tempo.changes': 'Tempo Changes',
    'tempo.add': 'Add Tempo Change at {place}',
    'tempo.ramp': 'Move Evenly to the Next Tempo',
    'tempo.remove': 'Remove Tempo Change',
    'tempo.at': '{place}: {bpm} BPM',
    'tempo.other': 'The tempo at {place} was changed or removed while you entered another. What you entered is not applied.',
  },
  zh: {
    tempo: 'BPM',
    'tempo.changes': '速度变化',
    'tempo.add': '在 {place} 添加速度变化',
    'tempo.ramp': '均匀过渡到下一个速度',
    'tempo.remove': '移除速度变化',
    'tempo.at': '{place}：{bpm} BPM',
    'tempo.other': '你输入时，{place} 的速度被改动或移除了，输入的值没有生效。',
  },
})
