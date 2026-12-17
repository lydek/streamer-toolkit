// 直播資訊: the old prototype's demo values.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { grow, name, word } from '../../many'

type Schemas = components['schemas']

const known: Schemas['Category'][] = [
  { id: '26936', name: 'Music' },
  { id: '509658', name: 'Just Chatting' },
  { id: '27471', name: 'Minecraft' },
]
known.push(...grow<Schemas['Category']>([], Infinity, (i) => ({ id: `many-${i}`, name: name(i) })))
let info: Schemas['StreamInfo'] = { title: '【唱歌】週二點歌夜 🎤 !點歌 開放中', category: known[0]!, tags: grow(['中文', '唱歌', '點歌'], 10, word), language: 'zh' }

export default {
  '/api/admin/stream-info': {
    get: () => info,
    put: (_, body) => {
      if (!body.title.trim() || body.tags.length > 10 || body.tags.some((t) => !t.trim() || [...t].length > 25)) return new Fail('stream_info.invalid', 400)
      // Twitch refuses a tag with a space or a symbol.
      if (body.tags.some((t) => /[\s\p{P}\p{S}]/u.test(t))) return new Fail('stream_info.refused', 400)
      info = { title: body.title, category: known.find((c) => c.id === body.category_id) ?? null, tags: body.tags, language: body.language }
    },
  },
  '/api/admin/stream-info/categories': {
    get: (_, __, query) => known.filter((c) => c.name.toLowerCase().includes((query.get('query') ?? '').toLowerCase())),
  },
} satisfies Handlers
