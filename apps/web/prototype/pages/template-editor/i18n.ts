// The editor's strings, added as this module loads: the model reads its labels at import time, which can be before
// routes.ts adds every page's strings (and a test imports the store without routes.ts).
import { i18n } from '../../../src/i18n'
import messages from './zh-TW.json'

i18n.global.mergeLocaleMessage('zh-TW', messages)
export const t = i18n.global.t
