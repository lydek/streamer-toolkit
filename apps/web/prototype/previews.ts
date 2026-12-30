// The app's example data for what is not built yet (src/admin/preview) has no fake to grow it: `?many` adds to its lists here.
import { goals, outfits } from '../src/admin/preview/scene'
import { musicRequests } from '../src/admin/preview/songs'
import { modeTemplates } from '../src/admin/preview/streamInfo'
import { grow, line, name, person, song } from './many'

const more = <T>(list: T[], make: (i: number) => T, max = Infinity) => void list.push(...grow(list, max, make).slice(list.length))

more(goals, (i) => ({ name: name(i), now: i, target: 40, shown: `${i} / 40`, note: '自己設定' }))
more(outfits, name)
more(musicRequests, (i) => ({ title: `${song(i).title} - ${song(i).artist}`, viewer: person(i), length: '4:12', playing: false, tooLong: i % 7 === 3 }))
more(modeTemplates, (i) => ({ name: name(i), icon: 'pi pi-comments', title: line(i), category: 'Just Chatting', on: true }), 8)
