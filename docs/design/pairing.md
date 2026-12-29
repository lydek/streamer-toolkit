**繁體中文** | [English](../en/design/pairing.md)

# 配對：手機遙控台與 OBS Dock

狀態：設計已定案（2026-11-29）。第 11 節的第 1 段「本機遙控台」已完成，第 2 段「區網開放」還沒做。現行規則以 [architecture.md](../architecture.md)「本機 API 安全」為準；第 10 節的提案 B 要先經同意才套用。

## 1. 目標與範圍

讓兩種瀏覽器在管理視窗以外操作本工具：

- **OBS Dock**：OBS 的「自訂瀏覽器停駐視窗」，和本工具在同一台電腦。
- **手機瀏覽器**：和電腦在同一個區網。區網開放是之後另外做的改動，預設關閉。

兩者合稱「遙控台」。同區網的第二台電腦和手機走同一套配對，不另外設計。

不做：原生手機 App、經網際網路連線（不做通道、轉送、UPnP）、雲端帳號、多人帳號與角色、Overlay 的任何新權限。

## 2. 現況

Host 只綁 `127.0.0.1`。管理 API 要每次啟動的管理 token（`Authorization: Bearer`），token 只經 Tauri IPC 交給管理視窗、只放記憶體。`/ws/admin` 以第一則訊息驗 token。Host 標頭與 Origin 有白名單，API 不開 CORS。

一般瀏覽器沒有 Tauri IPC，拿不到 token；把 token 放進網址或讓使用者抄寫都不可接受。所以遙控台需要另一種憑證。

## 3. 架構：獨立的遙控台 port

遙控台由**第二個監聽 port** 提供，有自己的路由表。主 port（`47810`）完全不變。

| | 主 port | 遙控台 port |
|---|---|---|
| 綁定位址 | 永遠只有 `127.0.0.1` | `127.0.0.1`；之後可另加一個區網位址 |
| 內容 | 管理 UI、Overlay、樣板、媒體、全部管理 API | 遙控台頁面、配對、白名單內的 API、遙控台 WebSocket |
| 憑證 | 管理 token（不讀任何 cookie） | 裝置的 session cookie（不接受管理 token） |
| 預設 | 啟動 | 關閉，使用者開啟遙控台才監聽 |

預設 port `47820`（dev 建置 `47821`），存在 `settings.json`。被佔用時遙控台不啟動，管理視窗顯示原因並可改 port；主 Host 照常。

**為什麼不共用主 port：** cookie 驗證是瀏覽器自動帶上的。Overlay、使用者樣板和匯入的動畫包都和管理 API 同源，現在它們沒有權限是因為沒有 token；改用 cookie 後，已配對的瀏覽器只要開啟任何同源頁面（包括有漏洞的 Overlay），該頁面就直接有權限。分開 port 之後：

- Overlay 和樣板的 origin 不是遙控台的 origin，改變狀態的請求被 Origin 檢查擋下，回應也讀不到（沒有 CORS）。
- 區網開放只影響遙控台 port。Overlay、媒體檔與管理 token 的 API 永遠不出現在區網上。
- 遙控台沒列進白名單的功能，在這個 port 上就是不存在。

代價是多一個 port 設定，以及 Host 要啟動第二個監聽。

## 4. 配對流程

1. 管理視窗「設定 › 遙控台」按「新增裝置」。Host 產生只能用一次的配對碼並顯示，同時顯示遙控台網址。
2. 裝置打開遙控台網址。沒有有效 session 時只看得到配對畫面：輸入配對碼與裝置名稱。
3. 裝置送 `POST /pair`（`{ "code", "name" }`）。正確時 Host 回 `Set-Cookie`，配對碼立刻作廢。
4. 管理視窗提示「已配對：<名稱>」，裝置清單多一筆。

### 配對碼

- 8 位數字（手機叫得出數字鍵盤），用系統亂數產生。
- 5 分鐘失效；用一次就作廢；輸錯 5 次作廢。
- 同時只有一組有效；再按「新增裝置」換新的。關掉配對視窗也作廢。
- 只存在記憶體，以固定時間比對，不寫進記錄檔。
- 沒有有效配對碼時，`/pair` 一律失敗，回應不分「錯」「過期」「沒有」。
- 配對碼不放進網址（含 query 與 fragment）。

### session cookie

- 32 bytes 系統亂數。`HttpOnly; SameSite=Strict; Path=/; Max-Age=` 400 天。名稱帶 port（`st_console_47820`），避免正式版與 dev 互蓋。
- Host 只存 SHA-256 雜湊，連同裝置 ID、名稱、建立時間、最後使用時間，寫在資料夾的 `paired-devices.json`。
  - 不放資料庫：備份會包含資料庫，還原舊備份會讓已撤銷的裝置復活。這個檔案不進備份。
  - cookie 原文只在裝置的 cookie 儲存區，Host 不保留。
  - 寫檔先寫暫存檔再改名，中途當掉不會留下半個檔案。配對與撤銷立即寫入；「最後使用時間」先記在記憶體，最多每 5 分鐘寫一次，不是每個請求都寫磁碟。
- 超過 90 天沒使用就失效，要重新配對。
- 最多 10 台裝置。滿了就要先撤銷一台。
- 換遙控台 port 時（cookie 綁在舊 port）全部撤銷並作廢配對碼。`paired-devices.json` 也記下配對時的 port；遙控台開在別的 port 時（例如還原了舊的 `settings.json`），先全部撤銷再開始服務。
- 裝置名稱是外部輸入：1–40 字，去掉控制、雙向格式與零寬字元，含換行（包括 U+2028、U+2029）就拒絕；顯示時 escape。
- Host 重啟後 session 仍有效（OBS Dock 不必每次開播重配）。

### OBS Dock

1. 在管理視窗開啟遙控台，按「複製網址」得到 `http://127.0.0.1:47820/`。
2. OBS「停駐視窗 › 自訂瀏覽器停駐視窗」貼上網址。
3. 在 Dock 裡輸入配對碼。

網址固定用 `127.0.0.1`（`localhost` 是另一組 cookie）。網址裡沒有任何憑證，被看到也沒用。

停駐視窗的 cookie 存在 `%APPDATA%\obs-studio\plugin_config\obs-browser\obs_profile_cookies`。2026-11-30 用 dev 建置（遙控台 port `47821`）在實際的 OBS 確認：

| 操作 | 結果 |
|---|---|
| 在停駐視窗輸入配對碼 | 已配對；輸錯配對碼時顯示錯誤訊息 |
| 重開 OBS | 維持配對 |
| 重開本工具 | 維持配對；停駐視窗先顯示連不上，本工具回來後自動恢復 |
| 切換 OBS 設定檔 | 停駐視窗還在，維持配對 |
| 撤銷全部裝置 | 停駐視窗回到配對畫面 |
| OBS 關閉時移走 `obs_profile_cookies` | 要重新配對 |

原本依 OBS 原始碼（`frontend/widgets/OBSBasic_Browser.cpp`）推論 cookie 依設定檔分開、換設定檔要重新配對；實測換設定檔不影響配對。

### 手機（區網開放之後）

1. 管理視窗開啟「允許區網裝置連線」，選要綁定的區網位址。
2. 手機打開畫面顯示的 `http://192.168.x.x:47820/`，輸入配對碼。

規則：

- 只綁使用者選的那一個私有 IPv4（`10/8`、`172.16/12`、`192.168/16`），不綁 `0.0.0.0`、公網位址或 IPv6。
- `127.0.0.1` 的遙控台照常監聽。
- 電腦的區網位址變了：區網監聽停止，管理視窗提示重新選擇；手機的 cookie 綁在舊位址，要重新配對。可在路由器固定位址避免。
- Windows 防火牆第一次會詢問；本工具不自行新增防火牆規則。
- 關閉開關立刻停止區網監聽並中斷區網連線。

**明文 HTTP 的風險：** 區網上沒有 TLS。能監看同一網路流量的人可以看到配對碼和 session cookie，進而操作遙控台白名單內的功能。開關旁要寫明「只在自己信任的家用網路開啟」。瀏覽器的安全環境功能（剪貼簿、螢幕恆亮等）在手機上也不能用。自簽憑證會讓手機跳出警告、教使用者忽略它，所以不用。

## 5. 撤銷

- 「設定 › 遙控台」列出裝置：名稱、配對時間、最後使用時間；每台可「撤銷」，另有「全部撤銷」。
- 撤銷立即生效：刪掉雜湊、中斷該裝置開著的 WebSocket，之後的請求回 401。
- 撤銷寫不進檔案時（例如被其他程式佔用），這次執行仍立即生效；Host 每分鐘再寫一次，寫進去之前，設定頁會提醒重新開啟程式後裝置可能又能操作。
- 裝置端回到配對畫面。
- 關閉遙控台只是停止監聽，不刪配對。
- 配對管理只在主 port 的管理 API（要管理 token）：`/api/admin/console/*`。遙控台 port 沒有任何能新增、列出或撤銷裝置的端點，裝置不能幫別的裝置配對。

## 6. 請求檢查（CSRF 與 Origin）

遙控台 port 的每個請求依序檢查：

1. **Host 標頭**：只接受 `127.0.0.1:<遙控台 port>`、`localhost:<遙控台 port>`，區網開啟時另加綁定的 `<位址>:<port>`。擋 DNS rebinding。
2. **Origin**：改變狀態的請求與 WebSocket 必須帶 Origin，且等於上述位址的 `http://` origin。缺少或 `null` 一律拒絕。dev 建置另外接受 Vite 的 origin。
3. **自訂標頭**：改變狀態的請求要帶 `X-Toolkit-Console: 1`。表單送不出自訂標頭；跨 origin 的 fetch 會先 preflight，而我們不開 CORS。
4. **session**：除了遙控台靜態檔與 `/pair`，都要有效 cookie，否則 401。
5. **白名單**：用「方法＋路由樣式」列出允許的端點，其他路徑回 404，路徑對但方法不在名單內回 405。新端點預設不在名單內。

另外：

- `/pair` 也要過第 1–3 項，且只收 `application/json`。
- `GET` 不得改變任何狀態。cookie 不分 port，同一台電腦上其他 port 的頁面發出 `GET` 時會帶 cookie，但沒有 CORS 所以讀不到回應。
- 遙控台頁面送嚴格 CSP：比照 `/admin`，但不含 IPC、不框任何頁面，並加 `frame-ancestors 'none'`（同主機不同 port 算同一個 site，`SameSite=Strict` 擋不住被框起來點擊）。
- WebSocket 在升級前就驗 Origin 與 cookie。事件型別用另一份白名單，新事件預設不送。

**cookie 不分 port 的限制：** 瀏覽器會把這個 cookie 也送給同一主機的其他 port。主 port 不讀 cookie。同一台電腦上的惡意程式若架一個服務並讓 Dock 或手機去開它，可以拿到 cookie；本設計不防這種情況，因為能做到這一步的程式，本來就能直接讀取使用者資料。

## 7. 遙控台能做什麼

第一版只放「直播中會按的東西」：

| 允許 | 不允許 |
|---|---|
| 連線狀態、聊天訊息 | 任何設定（含模組開關、port、遙控台本身） |
| 呈現佇列：跳過、緊急停止 | Twitch 登入、登出、Client ID |
| 音效與音樂播放控制 | OBS 位址與密碼 |
| 計數器、馬拉松、休息畫面 | 備份、還原、匯入、上傳檔案 |
| OBS 切換場景 | 刪除任何資料、清除紀錄、編輯樣板與獎勵 |
| 在聊天室發言 | 記錄檔與診斷報告、檢查更新、配對管理 |

逐一端點的清單在實作時定案；每加一個端點都要確認它的回應不含秘密。開始／停止直播與錄影第一版不放。

## 8. 絕對不允許

- Overlay、使用者樣板、預覽 iframe 不得取得任何管理或遙控台權限；遙控台 port 不提供 Overlay 與樣板路由。
- 主 port 不綁 `127.0.0.1` 以外的位址，不接受 session cookie。
- 管理 token 不離開管理視窗：不給遙控台、不放網址、不放 cookie。
- session 憑證與配對碼不放 `localStorage`、`sessionStorage`、IndexedDB、網址、記錄檔、診斷報告、備份。
- OAuth Token 與任何密碼永遠不傳給遙控台。
- 不開 CORS。區網預設關閉。

## 9. 記錄

記錄配對成功、撤銷、配對碼作廢（輸錯太多次）、遙控台與區網開關，附裝置名稱與 ID。不記配對碼、cookie、雜湊，請求記錄不含 `Cookie` 標頭。

## 10. `AGENTS.md` 安全規則的修改提案

提案 A、C～F 已隨本機遙控台套用。提案 B 還沒套用；同意後才在區網開放的同一個 PR 修改，[architecture.md](../architecture.md)、[dev.md](../dev.md) 同步更新。全部針對 Hard rules 的 `Security` 一條。

**提案 A（綁定位址）**，取代 `bind HTTP/WebSocket to 127.0.0.1 only.`：

```text
The main listener (admin, overlays, templates, admin API) binds to `127.0.0.1` only. The optional console listener (paired OBS dock or browser) is a separate port with its own router, off by default, bound to `127.0.0.1`.
```

**提案 B（區網，等區網改動時才套用）**，接在提案 A 之後：

```text
Only the console listener may additionally bind one private IPv4 address the user picked, behind an explicit opt-in; never `0.0.0.0`, a public address or the main listener.
```

**提案 C（遙控台憑證）**，加在管理 token 那句之後：

```text
The console listener never accepts the admin token and the main listener never reads cookies. Console access needs a per-device session cookie (`HttpOnly`, `SameSite=Strict`) obtained with a single-use, short-lived, attempt-limited pairing code shown in the admin window; the Host stores only its hash, outside the database and backups, and revocation takes effect immediately. The console allows only listed method and route pairs (default deny) and never settings, secrets, file import, data deletion or pairing management. State-changing console requests and WebSockets require an allowed `Origin`, and state-changing requests also require the `X-Toolkit-Console` header.
```

**提案 D（CSP 與 CORS）**，加在 CORS 那句之後：

```text
The console has no CORS either and sends a strict CSP with `frame-ancestors 'none'`.
```

**提案 E（Overlay）**，加在 Overlay 那句之後：

```text
The console listener serves no overlay or template routes.
```

**提案 F（秘密儲存）**，加在 Token 那句之後：

```text
Pairing codes stay in memory; console session values never go into localStorage, URLs, logs or backups.
```

其他規則（Host 與 Origin 檢查、管理 token、iframe sandbox、Credential Manager）不變。

## 11. 分段與驗證

1. **本機遙控台**（OBS Dock 可用）：監聽、配對、撤銷、白名單、遙控台頁面。畫面先在 prototype 定稿。
2. **區網開放**（手機可用）。

驗證重點：

- 配對碼過期、用過、輸錯 5 次後都失敗；兩個裝置搶同一組只有一個成功。
- 撤銷後 HTTP 回 401，開著的 WebSocket 被關閉。
- 錯的 Host、錯的或缺少的 Origin、缺自訂標頭各自被拒。
- 來自主 port origin、會改變狀態的遙控台請求被拒；遙控台 cookie 打主 port 管理 API 回 401；管理 token 打遙控台回 401。
- 列舉所有管理路由，不在白名單的一律 404 或 405。
- 備份檔不含 `paired-devices.json`；記錄檔不含配對碼與 cookie。
- 實機：Dock 在重開 OBS、重開本工具後仍維持配對。

## 12. 已決定（2026-11-29）

- 遙控台用獨立 port，不和主 port 共用。
- 功能範圍照第 7 節；開始／停止直播與錄影、兌換完成／退款、投票第一版不放。
- 區網接受明文 HTTP：預設關閉、只綁一個私有 IPv4、開關旁附警告。
- session 閒置 90 天失效，最多 10 台裝置。
- 配對不需要在電腦上另外按「允許」。
- QR code 第一版不做。
- 本文放 `docs/design/`，[dev.md](../dev.md)「文件規則」列出這個資料夾。
