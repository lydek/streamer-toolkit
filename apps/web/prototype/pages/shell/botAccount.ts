// The bot account's state, for what warns about it away from 設定 › 連線 (home's 待處理 and 開播前檢查, the commands
// page). The single-file prototype starts with it fine; the settings card's demo states set it.
import { ref } from 'vue'

export const botAccount = ref<'ok' | 'expired' | 'refused'>('ok')
