// Example data for the part of 直播資訊 drawn ahead of its backend, as the prototype shows it. The page imports this under a
// literal `if (import.meta.env.DEV)`, so a release build leaves it out.

/** 每個模式的範本: the title and category a mode sets when it is applied; an empty one leaves Twitch's as it is. */
export const modeTemplates = [
  { name: '唱歌', icon: 'pi pi-microphone', title: '【唱歌】週二點歌夜 🎤 !點歌 開放中', category: 'Music', on: true },
  { name: '聊天', icon: 'pi pi-comments', title: '【雜談】今天聊什麼', category: 'Just Chatting', on: true },
  { name: '休息', icon: 'pi pi-moon', title: '', category: '', on: false },
]
