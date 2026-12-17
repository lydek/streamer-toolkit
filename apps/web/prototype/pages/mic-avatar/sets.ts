// The old prototype's demo image sets; swatch colours stand in for images. No contract yet, so memory only.
import { reactive, ref } from 'vue'
import { grow, name } from '../../many'

export const SLOTS = ['idle', 'talk', 'afk'] as const
export type Slot = (typeof SLOTS)[number]

export interface MicSet {
  id: number
  name: string
  /** A CSS `background` per picture; one left out falls back to the idle picture. */
  img: Partial<Record<Slot, string>>
}

export const sets = reactive<MicSet[]>(grow<MicSet>([
  { id: 1, name: '平常', img: { talk: '#3a2f5a', idle: '#2f3a5a', afk: '#33384f' } },
  { id: 2, name: '聖誕節', img: { talk: '#5a2f35', idle: '#2f5a3a', afk: '#4b4a2f' } },
  // Enough to overflow the card, to show the list scrolling.
  ...['萬聖節', '新年', '睡衣', '夏天', '遊戲夜', '生日'].map((name, i) => ({
    id: i + 3,
    name,
    img: { idle: `hsl(${i * 60} 30% 27%)`, talk: `hsl(${i * 60 + 20} 30% 27%)`, afk: `hsl(${i * 60 + 40} 20% 25%)` },
  })),
], Infinity, (i) => ({ id: i + 1, name: name(i), img: { idle: `hsl(${i * 37} 30% 27%)` } })))

export const active = ref<number | undefined>(1)
