// Until the console page exists: pairs this device and says whether it is paired. No credential is kept here; the
// session is an HttpOnly cookie.
const $ = (id) => document.getElementById(id)
const MESSAGES = {
  'console.pair_failed': '配對碼錯誤或已失效，請在管理視窗重新產生。',
  'console.name_invalid': '裝置名稱要 1～40 字，不能換行。',
  'console.devices_full': '已經有 10 台裝置，請先在管理視窗撤銷一台。',
}
let retry
let socket

function view(name) {
  $('offline').hidden = name !== undefined
  $('paired').hidden = !name
  $('pair').hidden = name !== null
  if (name) $('device').textContent = name
}

async function show() {
  clearTimeout(retry)
  try {
    const res = await fetch('/api/console/session')
    if (res.status === 401) return view(null)
    // A console switched off or moving answers 503: try again.
    if (!res.ok) throw new Error(String(res.status))
    view((await res.json()).name)
    if (socket) socket.onclose = null
    socket?.close()
    socket = new WebSocket(`ws://${location.host}/ws/console`)
    socket.onclose = () => (retry = setTimeout(show, 2000))
  } catch {
    view(undefined)
    retry = setTimeout(show, 2000)
  }
}

$('pair').addEventListener('submit', async (e) => {
  e.preventDefault()
  $('error').textContent = ''
  try {
    const res = await fetch('/pair', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-Toolkit-Console': '1' },
      body: JSON.stringify({ code: $('code').value, name: $('name').value }),
    })
    if (res.ok) {
      $('code').value = ''
      return show()
    }
    const body = await res.json().catch(() => ({}))
    $('error').textContent = MESSAGES[body.code] ?? '配對失敗，請再試一次。'
  } catch {
    $('error').textContent = '連不上本工具。'
  }
})

show()
