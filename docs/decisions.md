**繁體中文** | [English](en/decisions.md)

# 技術決策

以下皆已決定（2026-11-12）。實際遇到問題才改，改的時候在最下方「變更紀錄」寫一行。分層與模組規則見 [architecture.md](architecture.md)。

## 選型
| 項目 | 決策 |
|---|---|
| 架構 | DDD＋Clean Architecture，採用 Modular Monolith |
| DDD 範圍 | 戰術模式只用在複雜模組；判定標準見 architecture.md |
| 模組實作 | Cargo workspace，每個模組一個 crate，內部 `domain`／`application`／`infrastructure` 資料夾；薄模組也保留三層 |
| 模組溝通 | 公開 application service trait＋domain event（走 outbox）；聊天等整合事件只在記憶體廣播 |
| 資料所有權 | 單一 SQLite 檔，資料表歸屬模組，禁止跨模組 join；寫入交易一律 `BEGIN IMMEDIATE`（或單一 writer 連線） |
| 模型分離 | 複雜模組：Domain／DTO／Row／Event 全分離；薄模組：只分出 DTO |
| 後端 | Rust＋Axum |
| 桌面／前端 | Tauri 2＋Vue 3＋TypeScript |
| 資料庫存取 | SQLite＋SQLx，schema 由 migration 管理 |
| 通訊 | 所有用戶端都走 HTTP（指令／查詢）＋WebSocket（事件），快照＋重連 resync；例外是少數 Tauri IPC 指令（見 architecture.md） |
| API 契約 | Code-first：從 Rust 產生 OpenAPI 與 TS 型別 |
| 事件格式 | 首版就用 envelope：`id`、`type`、`version`、`seq`、`occurredAt`、`source` |
| Host 生命週期 | 與 Tauri 同程序，關視窗隱藏到系統匣，單一實例 |
| 架構強制 | crate 相依性＋架構測試（CI 執行） |
| 測試 | 首版：Unit＋Integration（真 SQLite）＋Contract（產物是否最新）＋UI E2E（Playwright＋Chromium） |
| CI | GitHub Actions，skeleton 就建，建置與測試只跑 Windows（判斷要跑哪些 job、格式與 `cargo deny check`、彙整結果在 Linux 跑），只在 PR 上跑；另跑 `cargo clippy --features tauri/custom-protocol` 檢查正式版才編譯的程式碼；UI E2E 是另一個 workflow，每週在 `main` 跑一次，手動觸發與發布前也跑；Rust 測試用 `cargo-nextest` 跑（每個測試一個 process），本機 pre-push 有裝 nextest 就用它，沒裝才退回 `cargo test`；nextest 不跑 doc-test，目前也沒有，有了再補 `cargo test --doc` |
| 正式發布 | 一律用 `tauri build`；不得散布沒有開啟 `tauri/custom-protocol` 的建置產物 |
| Overlay 自訂 | 目前只開放 HTML／CSS 樣板；聊天室與特效樣板在管理 UI 從內建款式選擇（特效沒有資料夾樣板），還不能編輯、上傳，也不能調整字型與顏色，階段 10 改用統一的樣板系統與編輯器（設計見 [design/overlay-templates.md](design/overlay-templates.md)）；聊天室的資料夾自訂樣板（`custom`）管理 UI 不提供入口，要手動在 `settings.json` 指定，重新啟動後生效 |
| 平台 | Windows 優先；macOS 之後再評估；Linux 不支援 |
| 決策紀錄 | 本檔＋architecture.md，不寫 ADR |
| 文件結構 | README＋`docs/` 四份（scope／architecture／decisions／dev）；複雜模組另寫 `docs/modules/<模組>.md`，跨模組設計寫在 `docs/design/<功能>.md` |
| 文件語言 | README 與 `docs/` 皆雙語：繁中為權威版本，英文版放在 `docs/en/` 的對應路徑；平時只寫中文，commit 文件前才產生英文；以 hash 檢查同步（規則見 dev.md）。封存文件不翻譯 |
| 程式語言慣例 | 識別碼、註解、API／DB 欄位、錯誤碼一律英文 |
| Commit | 英文 Conventional Commits，例：`feat(checkin): add daily check-in rule` |
| Backlog | GitHub Issues（label 依階段分 `phase-0`～`phase-10`，另有 `later`、`bug`），不寫在文件裡 |
| AI 指引 | `AGENTS.md`（英文）；`CLAUDE.md` 只引用 `AGENTS.md` |
| 遠端 repo | GitHub public |
| 授權 | MIT（`LICENSE`） |
| 相依套件授權 | Rust（`cargo-deny`）允許清單：MIT、Apache-2.0、BSD-2／3-Clause、ISC、Zlib、Unicode-3.0、MPL-2.0。前端另設清單，只檢查會打包進產物的相依套件：上述加上 0BSD、CC0-1.0、CC-BY-4.0、BlueOak-1.0.0、Python-2.0。GPL／LGPL／AGPL 一律擋下 |
| 授權例外 | 只對 iced 在 Windows 帶入的剪貼簿套件 `clipboard-win`、`error-code` 放行 Boost 授權（記在 `deny.toml` 的 `exceptions`）：只有假服務的控制面板用到，不進正式版 |
| 第三方授權清單 | `cargo-about`（Rust）＋`pnpm licenses`（前端）＋`assets/CREDITS.md` 合成 `THIRD_PARTY_LICENSES`，只在發布建置時產生、不 commit；放進可攜版 zip 與設定頁「關於」 |
| 內建素材 | 只收可再散布的素材（CC0、CC-BY、字型 OFL 等），來源與授權記在 `assets/CREDITS.md`；使用者匯入的素材不進 repo |
| 分支 | 預設 `main`；工作在短期分支進行，PR 在 CI 全過後 rebase-merge（repo 只開放這種合併方式），`main` 保持一條直線；每個 issue 固定一個 commit，一個 PR 可以放同一階段的多個獨立 issue |
| 換行 | `.gitattributes`：一律 LF；`.ps1`／`.bat`／`.cmd` 用 CRLF；圖片、音效、影片、字型標為 binary |
| Git hook | lefthook（`lefthook.yml`） |
| Commit 身分 | GitHub noreply email，只對本 repo 設定 |
| Twitch OAuth | Device Code Flow（public client，不需要 client secret） |
| Twitch app | 每位使用者自己在 Twitch Console 註冊 app（Public client；表單要求的 Redirect URL 填 `http://localhost`），首次設定時引導並填入 Client ID，存在設定；存檔前先用一次 device 請求確認 Twitch 認得這個 Client ID，不認得就不存並說明原因，連不上 Twitch 時說連不上；不內建共用 Client ID |
| Twitch scope | 基礎權限一律申請：`user:read:chat`、`moderator:read:followers`、`channel:read:subscriptions`、`channel:read:redemptions`、`bits:read`；其他功能需要的權限，登入時從權限清單勾選（Twitch 授權頁不能個別取消）：第一次登入、設定 › 連線裡「Twitch 權限」、開啟需要權限的功能、缺權限頁面都開啟同一份清單，已授權的、這次要求的、已開啟但還沒授權的功能預先勾好，登入一次就全部授權；登入完成後 `settings.json` 會記下 Twitch 這次確實授權的權限，取消勾選的會被拿掉，之後每次登入都一起申請；勾選但關閉的功能在授權後自動開啟，取消勾選的功能維持開啟，頁面與「Twitch 權限」提示需要重新登入；Host 一律併入基礎權限，只接受功能清單裡的權限；聊天置頂與刪除訊息（`moderator:manage:chat_messages`）、禁言與封鎖（`moderator:manage:banned_users`）在清單上各自成一列「置頂與刪除訊息」「禁言與封鎖」，沒有功能開關，只有已授權或按那個鈕時預先勾好；聊天過濾兩個權限都用，它那一列只在功能已開啟、或從它自己的開關開啟清單時預先勾好（持有這兩個權限不會順便打開過濾）；已存的登入缺少任何一項基礎權限時，管理 UI 提示重新登入一次，重新登入前聊天室照常運作，缺少權限的事件不訂閱 |
| Token 刷新 | 同時只允許一個 refresh；新 refresh token 先寫進 keyring 再使用新 access token，寫入失敗時新 token 留在記憶體並重試寫入（若程式在重試成功前關閉，下次需重新登入）；refresh 失敗（400／401）就重新走 Device Code Flow，UI 顯示「需重新登入」。Public client 的 refresh token 30 天後過期，長時間沒使用需重新登入 |
| 機器人帳號 | 另一個帳號用同樣的 Device Code Flow 登入，只要求 `user:write:chat`，token 存在自己的 Credential Manager 項目；驗證網址只給複製、不自動開啟（系統瀏覽器通常登入的是實況主帳號） |
| 管理視窗 | 載入 Host 網址 `http://127.0.0.1:<port>/admin`（與 API 同源，不開 CORS）；只能導向 `/admin` 路徑，開新視窗一律拒絕；`/admin` 送嚴格 CSP；Twitch 驗證頁由 Rust 指令用系統瀏覽器開啟；開啟縮放快速鍵（`zoom_hotkeys_enabled(true)`：`Ctrl` 加 `+`／`-`、`Ctrl` 加滾輪）；視窗內容區最小 360×480（寬×高） |
| Tauri IPC 權限 | app 指令以 `AppManifest` 宣告；四組 capability：port 修改小頁面（限 `port` 視窗）、管理視窗 dev 版（本機，限 `admin` 視窗）、管理視窗正式版（遠端，啟動時依實際 port 建立，URL 限 Host origin，路徑由 `on_navigation` 限制）、桌面置頂聊天室（限 `chat-window` 視窗，只能拖曳與關閉自己）；「dev」＝沒有開啟 `tauri/custom-protocol` feature（`cfg(dev)`）：`tauri build` 會開啟，是唯一可散布的建置；`tauri dev` 與一般 cargo 指令都是 dev；由 `apps/desktop` 判斷後以執行期設定告知 Host |
| 本機 API 安全 | 每次啟動的隨機管理 token，經 IPC 指令交給管理視窗、只放記憶體；Host 標頭白名單；Origin 檢查（拒絕 `Origin: null`）；Overlay 唯讀、不帶 token，Overlay 與樣板路徑都送從 `default-src 'none'` 開始的 CSP，不載外部資源（外部圖片只有 Twitch 圖片 CDN），樣板路徑另禁止腳本；樣板目錄只提供非腳本檔案並加 `nosniff`；樣板預覽放在 sandbox iframe，資料用 `postMessage` 傳入（細節見 architecture.md） |
| Port | 固定預設 port `47810`（dev 建置的新資料夾為 `47811`）；被佔用時不自動換 port，改開 port 修改小頁面讓使用者修改並重試；例外是資料夾第一次啟動時預設 port 被佔用，自動挑空的 port 並存下來 |
| 資料夾 | 每個資料夾是一個執行單位，以 `instance-id` 識別：`--data-dir` 指定的資料夾，沒有指定就用執行檔旁的 `data`；設定、記錄檔、快取、WebView2 資料都在裡面；一個資料夾同時只跑一份，不同資料夾可同時執行；Twitch 登入依資料夾分開；無法寫入時顯示錯誤並結束（細節見 architecture.md §6） |
| 前端檔案 | 管理 UI 與 Overlay 用 `rust-embed` 內嵌進執行檔，由 Host 提供；port 修改小頁面作為 Tauri 的 `frontendDist`；`app.windows: []`，視窗都由 Rust 建立（`setup` 中或 port 重試成功後）；建置產物的 `assets/` 目錄與樣板路徑（`/templates`，含內建樣板）送 `Access-Control-Allow-Origin: *`，供預覽 iframe 載入 |
| 開發模式 | Vite dev server＋proxy（`/api`、`/ws`、`/templates`、`/sounds`、`/music`、`/media`、`/checkin`，目標 `http://127.0.0.1:<port>`，port 每個請求都從 dev 資料夾的 `settings.json` 讀取，`changeOrigin: true`、`ws: true`）到 Host；Tauri `build.devUrl` 設為 Vite 網址，Vite `server.strictPort: true`；Vite 送出與 Host 相同的 CSP（`/admin` 或 Overlay 的）；dev 模式下 Vite 除了 `/api`、`/ws`、`/templates`、`/sounds`、`/music`、`/media`、`/checkin` 以外都允許 `null` origin（`server.cors: false`＋middleware），`server.fs.deny` 另加 Cargo 的 `target` 資料夾與有設的 `DEV_DATA_DIR`（dev 資料夾，`null` origin 不得讀到）；dev 模式的 Origin 白名單加入 Vite origin |
| 測試用假服務 | `crates/fakes`（執行檔 `fake-services`）：假 OBS（obs-websocket 5）與假 Twitch，只回應本工具會送的請求，只綁 `127.0.0.1`；只有 `host` 的測試（`dev-dependencies`）用它，正式程式沒有任何 crate 依賴它，不進發布的 zip，也不另外發布。放在這個 repo，假服務跟 `integrations` 的 client 同一個 commit 改，整合測試直接用真的 client 連它。WebSocket 伺服器用 `axum`（`obws` 與 `tokio-tungstenite` 只留在 `integrations`） |
| 管理 UI 版面 | 固定頂部＋路徑列，不用側欄；手機的群組改放在視窗底部的分頁列。頂部有標誌（按了回首頁；程式名稱只在手機顯示）、路徑、模式切換鈕（每個模式一顆，圖示加名稱，使用中的亮起，按下即套用，失敗提示和模式頁相同；App bar 窄於 70rem 時只有使用中的顯示名稱，手機只剩圖示，名稱在滑鼠停留提示；只剩圖示時，和別顆圖示相同的模式收進「⋯」；OBS 沒連上時不能按；沒有模式或「場景與模式」功能關閉時整組不顯示）、Twitch 與 OBS 狀態（無框 pill 加色點，App bar 窄於 84rem 時只顯示沒連上的；在首頁開啟連線抽屜，其他頁前往設定的對應區段）、「模擬事件」（彈出視窗，對聊天室、特效、音效、打卡卡片、計數器、馬拉松計時與背景音樂的 Overlay 各送一則測試，並顯示那個 Overlay 在 OBS 有沒有連上；功能關閉的列不能按）、頁面搜尋（手機沒有）、設定與緊急停止（手機只有圖示），往下捲也看得到。放得下時頂部列只有一排；放不下時依序讓位：多的模式收進「⋯」、藏開播時間與觀眾數、模式全部只剩圖示、Twitch 與 OBS 只剩名稱，還是放不下才變兩排，工具留在第一排。導覽分三層：群組、分類、頁面（首頁、點歌沒有分類，群組下面直接是頁面）。寬 600px 以上時是頂部的一條路徑，例如「互動 / 打卡 / 打卡規則」：按任一段開啟清單，換到同一層的其他群組、分類或頁面；只有一個選擇的那一段不顯示；路徑太長時截短，不自己佔一排。清單的每一項旁有待處理數，第一段旁的數字加總其他群組的。窄於 600px 時，群組在視窗底部的分頁列（前 4 個，其餘在「更多」；通知顯示在它上方），頂部的第二排是分類，滿版橫向捲動；首頁的開播前／直播中／下播後不換行，放不下時橫向捲動。點群組或分類回到上次在那裡看的頁面；同一層有多個頁面時，頁面標題下方是這些頁面的分頁（手機上，沒有分類的群組已經列在第二排，不重複）。Ctrl+K 或頂部的放大鏡開啟頁面搜尋，用頁面、群組或分類的名稱找。設定不在這三層裡。使用者可以選哪些群組放在手機的分頁列、排順序（可拖曳，也可用按鈕），從「更多」裡的「調整分頁」開啟；這些存在 `settings.json`，會一併備份還原。常駐聊天室在 1440px 以上的視窗預設開啟（開關過就記住）：寬視窗固定在右側或左側，關閉後從那一側的「聊天室」標籤再開啟（位置在聊天室的「顯示」選單選；可拉寬、收合；頁面至少留 720px，視窗不夠寬時聊天室只是顯示得窄一點，存下的寬度不變），寬度 260 到 640px（方向鍵每次 20px，加 Shift 80px），窄於 1100px 時從頂部的聊天按鈕開關，從右側滑出；開關、寬度與位置存在 `settings.json`，會一併備份還原；固定在旁邊時，首頁不顯示聊天室功能磚；在聊天紀錄頁時自動收起，離開後恢復，不改存下的開關；輸入框旁的星星按鈕列出頻道點數獎勵，「播放效果」只播那個獎勵設定的本機效果（音效、影片或 GIF）；「模擬兌換」（可填觀眾名稱）播同樣的效果，如果是打卡用的獎勵而打卡開著，再顯示一張模擬的集點卡，都標 `source=simulation`；兩者都不扣點、不留任何紀錄。頁面最寬 72rem、靠左對齊，開關右側的聊天室時內容不會左右移動；首頁與物件編輯器例外，用滿視窗寬度（上限 120rem）；都扣掉常駐聊天室。表單與一般文字維持 48rem 以內。版面依內容區的寬度換排，不看視窗寬度：表格在 45rem 以下每列變成一張卡片，每個值上方標出欄位名稱，28rem 以下表格裡的按鈕只留圖示；設定頁每個區塊照它那一欄的寬度換排；分段選擇放不下時整個選項換行。首頁仍是功能磚＋抽屜（每塊磚有彩色圖示、名稱、大數字（附單位）與一行摘要；小磚一樣高，沒有數字可算時，大數字改顯示「—」；計數器、音效、休息卡片的磚在摘要那一行直接操作（第一個計數器的 −1／+1、音效清單的前三個音效、蓋上休息卡片），點磚的其他地方照常開啟抽屜；還沒做的功能是灰色、不能點的磚，預設不在首頁，列在「編輯首頁」的隱藏的磚裡，可以加回；路徑的清單、分頁列、頁面分頁、「更多」選單與功能清單裡還沒做的也是灰色、不能點，網址導回首頁，群組裡沒有做好又開著的頁面時群組也是灰色（開發模式例外：前端由 Vite dev server 提供時，還沒做的頁面也能點，先畫好的直接開啟，其餘顯示「尚未開放」頁）；關掉的功能的頁面不列在導覽裡；從網址或上一頁進去時留在原網址，說明功能已關閉，可以直接開啟；設定 › 功能依分類列出功能；設定選單的「功能」底下列出各群組，點了直接跳過去；每個群組可以「全部開啟」「全部關閉」已做好的功能，一次確認列出所有連帶的功能，包含打卡時先選暫停或關閉，取消就什麼都不改；最上方有「使用 Twitch」「使用 OBS」開關，關掉時列出需要它的開著的功能（含間接需要的，例如練唱台需要點歌），確認後關閉並鎖住，頁面和功能磚都收起來，頂部列也不再顯示燈號與沒連上的提示，記住被關掉的功能（`settings.json` 的 `services`，`GET`／`PUT /api/admin/services`），改回使用時把它們再開啟；不使用的服務 Host 也不連線：不使用 Twitch 時不連 EventSub、IRC，也不查直播狀態，不使用 OBS 時不開 OBS WebSocket，開播前檢查不列它們；登入憑證保留，改回使用就用存著的設定重新連線），各功能的完整頁在 `/admin/<功能>`，頂端一列是目前分頁的圖示與名稱，名稱下一行是這頁的摘要（例如目前場景，或原型的固定說明；沒有就不顯示；只佔一行，太長時截斷，滑鼠停留看全文，窄頁面可到兩行），右邊是這頁的主要按鈕與 OBS 狀態 chip（「在 OBS：N 個場景，含／不含直播中」「OBS 裡有 2 個」「還沒加入 OBS」，點了到 OBS 來源頁；填色：在含直播中的場景是綠色，只在沒直播的場景或重複是黃色，還沒加入或 OBS 沒連上是灰色），太長時換到標題下一行；頁面太窄又有頁面分頁時，按鈕移到分頁下方，手機只留第一個按鈕，其他收進「⋯」；原型在內容上方有說明列的頁（警語、休息卡片、聊天室樣板，以及還沒做完的字幕、目標條、觀眾點播），說明句放在分頁列下方一列的左邊，OBS chip 移到那一列的右端；計數器的 chip 放在「全域計數」區塊標題的右端；沒有「回首頁」按鈕，從標誌、路徑或上一頁（Alt+←）回首頁；這一列與頁面分頁跟著頁面捲走，頁面分頁放不下時可以拖曳或用滾輪橫向捲動；視窗寬至少 601px、高至少是文字基準大小的 42 倍（文字大小 100% 時 672px、150% 時 1008px）時，首頁的階段列、長清單的搜尋與分頁列捲動時固定在頂部下方，否則也跟著頁面捲走。功能需要的 Twitch 或 OBS 沒連上時（載入中與管理介面自己斷線不算），頁面分頁下方每個服務顯示一則提示與「去連線」，設定 › 功能的那一列也標「Twitch 沒連上」或「OBS 沒連上」；頁面本身不再重複說明。只有一個 Overlay 的頁面才把它放在頁首；有多個 Overlay 時（例如計數器與馬拉松計時器），各放在自己的區塊；首頁的快速面板與開播前檢查也用同一個連結。抽屜標題旁是這塊磚的著色圖示；內容依序分「動作」「現在」「常改的設定」三段，功能用不到的段省略；標題列與底部列固定，只有內容捲動；底部列右側是「開啟完整頁」，有 Overlay 的抽屜在左側另有「OBS 來源」。功能磚排在同一個格線裡，使用者用「編輯首頁」直接在格線上排序、隱藏與加回；開播前檢查、本場直播、本場摘要、待處理也是格線裡的區塊，比功能磚寬，內容直接顯示在首頁；開播前、直播中、下播後各有一組排列，跟著直播狀態切換，清單與順序存在 `settings.json`（「沒存過」與「已清空」要能區分），會一併備份還原。介面文字不能反白選取，像桌面程式；只有會拿去複製的內容可以：聊天的名稱與訊息（含置頂訊息與聊天紀錄）、配對碼與登入碼、網址與 `code`、錯誤訊息與通知（toast）、問題排解的診斷資訊與效能數值、版本號、輸入框；事件動態、紀錄、提示橫幅、歌名、頁首的狀態文字都不能選。反白用主題強調色（遙控台只開放聊天、錯誤訊息與輸入框；桌面置頂聊天室只有聊天內容可以） |
| 抽屜元件 | 自製：Vue `Teleport` 在並排的 `<aside>`（視窗 > 900px）與 modal 的原生 `<dialog>`（≤ 900px，高 75vh 的底部面板）之間移動同一份內容，不重新掛載；不用 OpenVue Drawer（只有覆蓋模式）；抽屜內的 OpenVue 浮層元件設 `appendTo="self"`；換位置前記下焦點與各捲動容器的 `scrollTop`，換完還原 |
| 視覺風格 | 藍紫灰基底（OKLCH 色相 278°、彩度 0.028）＋薰衣草強調色 `#d8b7ff`（以色相 300°、彩度 0.13 為目標，裁切進 sRGB）；平面：不用光暈、漸層、半透明面板，圓角 6px；字型用系統字（Segoe UI＋微軟正黑體），不打包文字字型（OpenIcons 的圖示字型除外）；8 套主題，分成 4 組深淺配對（靜默、靜謐石板／日光、錄音室暖灰／暖紙、高對比），預設靜默深灰，色票在 `apps/web/src/admin/themes.ts`，每套都達 WCAG AA；在設定「一般」切換，也可以隨系統切換（靜默深灰／淺灰），存在 `settings.json`，會一併備份還原；文字大小可在設定「一般」調整（90–150%，每格 10%），存在 `settings.json`，會一併備份還原 |

## 套件
| 用途 | 套件 |
|---|---|
| Domain event 分派 | 自寫 outbox dispatcher：事件與業務資料同一個交易寫入 outbox 表，背景分派、每個訂閱者各自追蹤投遞狀態、失敗重試並顯示在 UI、重啟後補送；停用模組時實況主選「暫停」（事件保留、重新啟用後補送）或「關閉」（先警告，略過停用期間的事件）；重試超過上限移入 dead-letter；投遞完成的事件定期清除；訂閱者以 inbox 表依事件 ID 去除重複（細節見 architecture.md） |
| Migration | 各模組自己的目錄，檔名用時間戳版本（全域唯一）；啟動時由 host 合併成單一 SQLx Migrator；規則與開發指令見 architecture.md |
| 錯誤處理 | `thiserror`（domain／application，對應錯誤碼）；錯誤碼格式 `<區域>.<原因>`（例：`twitch.sign_in_required`），API 回 `{"code": …}`，UI 以資源鍵 `errors.<錯誤碼>` 顯示，記錄檔欄位也叫 `code` |
| 時間 | `jiff`（時區資料內建在程式裡；只有打卡時區的預設值讀 Windows 的時區設定）；儲存與傳出的時間是 UTC、結尾 `Z` 的 RFC 3339，格式集中在 `toolkit_core::time` |
| ID | UUID v7（`uuid`）；外部 ID（如 Twitch 兌換 ID）另存欄位 |
| 亂數 | `fastrand`：背景音樂的隨機播放順序、隨機點歌、機器人的隨機變數與虛擬形象的隨機互動，不用在任何安全用途 |
| Twitch | 自寫 serde 型別（只定義用到的 Helix、OAuth 與 EventSub 欄位）＋自寫 EventSub WebSocket 連線（`tokio-tungstenite`）；聊天走 EventSub `channel.chat.message`，特效的追隨、訂閱、小奇點、揪團也走 EventSub（訂閱清單見 architecture.md） |
| 對外 HTTPS | `hyper-util`＋`hyper-rustls`＋`rustls`（`ring`）＋`rustls-platform-verifier`：憑證走 Windows 憑證庫；EventSub 的 `wss://` 共用同一組 TLS 設定 |
| OBS | `obws`；已接上，讀取場景、物件、輸入與輸出的狀態，可切換場景、顯示或隱藏物件、鎖定物件 |
| VTuber Plus | 已在 `integrations` 的 `tokio-tungstenite` 連 VTuber Plus 自己的 WebSocket 伺服器（`ws://localhost:4430/vtplus`，只接受本機位址），不加新依賴；訊息是純文字指令，一則一個、參數用 `:` 分隔，VTuber Plus 不回應，所以只能顯示「已連線」與「已送出」 |
| 憑證 | `keyring-core`＋`windows-native-keyring-store`（keyring 4 建議 app 直接連結的組合），只在 Windows 編譯；不會落到 mock 儲存 |
| 機密值 | `secrecy`：Token 用 `SecretString` 包起來，永不寫進記錄檔 |
| 記錄檔 | `tracing`＋`tracing-subscriber`（JSON）＋`tracing-appender`（按日輪替，保留 14 天）；寫在資料夾的 `logs/`，`RUST_LOG` 可調整等級；輸出層遮蔽只當備援 |
| 內嵌前端 | `rust-embed`（啟用 `debug-embed`） |
| 備份檔 | `zip`（只開 deflate：`flate2`＋`zlib-rs`）＋`sha2`；格式見 architecture.md §6「備份檔」 |
| 效能監看 | `sysinfo`（MIT，只開 `system`）：本機與本工具處理程序的 CPU、記憶體 |
| 圖片尺寸 | `image`（MIT/Apache-2.0，只開 PNG、JPEG、GIF、WebP）縮放；`oxipng`（MIT，關掉預設功能）無失真壓縮 PNG；`color_quant`（MIT）減成 256 色。不用 `libimagequant`（GPL-3） |
| 歌單匯入 | `calamine`（MIT，關掉預設功能）讀 `.xlsx`；`csv`（MIT/Unlicense）讀 CSV |
| 點歌模糊比對 | `strsim`（MIT）算編輯距離；`wana_kana`（MIT，關掉預設功能）把假名換成羅馬拼音 |
| OpenAPI | `utoipa` |
| 前端 API 型別 | `openapi-typescript`＋`openapi-fetch`；WS 事件型別也放進 OpenAPI components |
| 架構測試 | 自寫 Rust 測試：`cargo_metadata` 檢查 crate 相依性，掃描 `domain/` 內任何 `sqlx`／`axum` 字樣（含 derive 與完整路徑） |
| 前端結構 | `apps/web` 單一 Vite 專案、多入口（管理 UI＋各 Overlay＋port 修改小頁面）；Overlay 不載入 UI 元件庫 |
| UI 元件庫 | OpenVue 1.2.0（`@openvue/themes` 1.2.0），PrimeVue 4.5.5 的 MIT fork，API 相同；Aura preset 只用深色配色；用 `definePreset` 覆寫 primary 與 surface 色階；其他主題在 `<html>` 覆寫 OpenVue 的色彩變數，淺色主題把 surface 色階反過來排；版本寫死（不用 `^`／`~`）；不換回 PrimeVue 5（改為專有授權） |
| 圖示 | OpenIcons（`@openvue/openicons` 1.4.0，版本寫死），透過它的 `primeicons.css` 相容層沿用 `pi pi-*` 類別名稱，codepoint 與 PrimeIcons 7.0.0 相同；不換回 PrimeIcons 8（改為專有授權） |
| 前端路由 | vue-router（history 模式，base `/admin/`）；dev 版管理視窗載入 `admin/`（不是 `admin/index.html`，否則路由對不上），Vite 加深層路徑 fallback |
| 前端狀態 | 不用狀態管理套件：共用狀態放在各自的 TS 模組，只匯出 `readonly()` 或 `computed`，只能經由該模組的函式修改（`readOnlyState.test.ts` 檢查 `src/admin`） |
| 前端測試 | Vitest＋Vue Test Utils；UI E2E 用 Playwright（`@playwright/test`，Apache-2.0，只當開發相依套件）＋Chromium（與 WebView2 同引擎） |
| 前端 lint | ESLint（flat config＋`eslint-plugin-vue`＋`@vue/eslint-config-typescript`），只用正確性規則，不含排版規則 |
| UI 字串 | `vue-i18n`＋`@intlify/unplugin-vue-i18n`：資源檔在建置時預先編譯，執行期不需要 `unsafe-eval` |
| 單一實例 | `tauri-plugin-single-instance` |
| 全域快速鍵 | `tauri-plugin-global-shortcut`（MIT/Apache-2.0），只在 Rust 端註冊與處理，不授權任何視窗它的指令；快速鍵清單（`settings.json`）與桌面置頂聊天室的解鎖鍵（只在視窗開著且滑鼠穿透開啟時註冊） |
| 開啟外部網址 | `tauri-plugin-opener`，只在 Rust 端呼叫，於系統瀏覽器開外部網址：管理視窗要開的每個外部網址（Twitch 驗證頁、新版下載頁等）各做一個指令，網址寫死在 Rust 端；需要帶的值（Twitch 帳號、登入代碼）只收格式驗證過的那一段，格式不對就不開，絕不收網址；缺少 WebView2 時由啟動流程直接開微軟下載頁。不做接受網址參數的通用指令，也不授予任何視窗 opener plugin 的權限 |
| 散布 | 只出可攜版 zip（`tauri build --no-bundle` 產生執行檔，再打包成 zip），不出安裝檔；程式不簽章，說明文件附 SmartScreen「仍要執行」與 zip「解除封鎖」的步驟；更新：正式版啟動時與之後每 24 小時查 GitHub Releases 的最新正式版（`releases/latest`，不含草稿與 pre-release；固定的 User-Agent、不帶使用者資料、有逾時，失敗時不提示也不顯示錯誤），比目前版本新就在管理 UI 首頁提示，並附按鈕開啟下載頁（網址寫死的指令，不使用回應裡的任何網址），使用者自己解壓縮覆蓋；「這版先不要」記在 `settings.json`，到更新的版本才再提示；設定「一般」可關掉檢查，關掉後不連線；zip 絕不包含 `data` 資料夾，覆蓋時不會動到資料；只能升級，舊版程式遇到較新的資料時拒絕開啟 |
| WebView2 | 使用系統的 Evergreen WebView2 Runtime（Windows 11 內建）；啟動時偵測，缺少就顯示說明並開啟微軟下載頁，Host、Overlay 與系統匣照常運作；不隨附固定版；所有視窗用同一個滾軸樣式：Tauri 的 `ScrollBarStyle::FluentOverlay`，不佔寬度的浮動滾軸；WebView2 Runtime 125.0.2535.41 之前的版本沒有效果，滾軸照舊佔寬度 |
| 開發工具 | `@tauri-apps/cli` 與 `lefthook` 為 pnpm devDependencies，版本由 lockfile 鎖定，不需全域安裝；sccache 可選，由開發者自己安裝並設定環境變數，repo 不設定 |
| 套件管理 | Node 24 LTS（寫在 `.nvmrc`）；pnpm 用 `npm i -g pnpm` 安裝一次，之後依 `package.json` 的 `packageManager` 自動切換版本；不依賴 Corepack |

## 採用時機
| 時機 | 項目 |
|---|---|
| **Skeleton 就建立** | 模組啟用／停用開關（停用保留資料；停用期間記憶體事件直接丟棄）、port 被佔用時的修改小頁面、結構化記錄＋錯誤碼、事件模擬器（`source=simulation`）、資料夾規劃（程式與資料分開，見上方「資料夾」）、UI 字串資源鍵（vue-i18n，先只有 `zh-TW`）、a11y 基準（定義見 dev.md）、Token 存 Windows Credential Manager、CI、架構測試、`cargo-deny` 授權與安全公告檢查、本機 API 安全（管理 token、Host 與 Origin 檢查、API 不開 CORS）、Twitch app 註冊引導與 Device Code Flow 登入、Token 自動刷新 |
| **用到的切片再做** | SQLite 與 migration 前自動備份（兌換紀錄切片，第一張資料表；切片 3 已建立）、outbox 與停用時的「暫停／關閉」（打卡簽到切片；切片 4 已建立）、可攜備份格式 `.stbackup`（備份還原切片；切片 6 已建立）、release workflow 與 `THIRD_PARTY_LICENSES`（可攜版切片；切片 7 已建立） |
| **之後** | macOS 安裝檔、PostgreSQL／NAS 儲存（Storage Port）、外掛 SDK、Mutation Testing、開放簡體中文、英文與日文介面（切換機制與譯文初稿已完成，校對後開放）、手機遙控（區網；同一台電腦上的遙控台已完成）、可攜版自動更新（下載後驗證 ed25519 簽章，使用者按下才替換）、Overlay 自訂 JS 沙箱、DPI 驗證 |
| **不做** | 輕量 Harness（只保留「不得放寬驗收」規則，寫在 dev.md）、微服務、GraphQL／gRPC、WebSocket RPC、通用規則引擎、Linux、原生手機 App |

## 變更紀錄
| 日期 | 改了什麼 | 為什麼 |
|---|---|---|
| 2026-11-13 | Node 26 LTS 改為 Node 24 LTS | 開發機已安裝、支援到 2028-04；pnpm 自管版本不依賴 Corepack，26 的優勢對本專案不重要 |
| 2026-11-13 | Tauri CLI 與 lefthook 改為 pnpm devDependencies | 版本由 lockfile 鎖定，不改動系統 |
| 2026-11-13 | Twitch 型別由 `twitch_api` crate 改為自寫 serde 型別 | MVP 只用到少數事件；少一大串相依套件，欄位與 `unknown` 等值的處理完全自己掌握 |
| 2026-11-13 | 資料目錄改為「資料夾」模式（`--data-dir`、可攜版、每個資料夾一份） | 測試與升級時要多份並存；NSIS 同一產品只能登記一份安裝，所以改用可攜版與 `--data-dir` |
| 2026-11-13 | SQLite 與 migration 前自動備份延到兌換紀錄切片 | skeleton 還沒有任何資料表；到時再用真實資料測試備份 |
| 2026-11-13 | 前端 lint 選 ESLint | Vue SFC 的支援最完整 |
| 2026-11-13 | 錯誤碼統一為 `<區域>.<原因>` | API、UI 資源鍵與記錄檔共用同一個碼 |
| 2026-11-13 | core crate 的 package 名稱定為 `toolkit-core` | `core` 會與 Rust 內建的 crate 撞名 |
| 2026-11-13 | MVP 只出 Windows 可攜版，不出安裝檔；資料固定放在執行檔旁（或 `--data-dir`） | 不購買程式碼簽章，未簽章的安裝檔較容易被防毒與 SmartScreen 擋下；可攜版也符合資料夾模式 |
| 2026-11-13 | 程式不簽章 | 不購買憑證；Azure Artifact Signing 只開放美國與加拿大的個人；接受 SmartScreen 警告，說明文件附操作步驟 |
| 2026-11-13 | 缺少 WebView2 時偵測並引導安裝 | Windows 11 內建、Windows 10 絕大多數已有；固定版 Runtime 不會自動更新安全修補，所以不隨附 |
| 2026-11-13 | 可攜版改為「新版提醒＋手動替換」，自動更新延到 MVP 之後 | Tauri updater 在 Windows 只支援安裝檔；直播中不能讓程式自己換掉，手動替換最安全也最簡單 |
| 2026-11-14 | 新增管理 UI 版面、抽屜元件、視覺風格、前端路由、圖示；UI 元件庫定為 Aura preset（固定深色、`definePreset` 覆寫色階）；開啟外部網址限定為網址寫死的指令；管理視窗開啟縮放快速鍵並設最小尺寸 | UI／UX 規劃定案：側欄＋卡片網格太像通用的後台管理系統，改用功能磚；PrimeVue Drawer 不能並排，所以自製抽屜；能帶網址參數的指令在管理視窗被注入腳本時可開任意網址或自訂通訊協定；縮放快速鍵讓使用者能放大（WCAG 1.4.4） |
| 2026-11-14 | PrimeVue 固定在 4.5.5、`@primeuix/themes` 2.0.3、PrimeIcons 7.0.0（版本寫死） | PrimeVue 5、`@primeuix/themes` 3、PrimeIcons 8 改用專有的 PrimeUI License（需授權金鑰、不得拆出原始碼），不在允許清單內；以上是最後的 MIT 版本。v4 不會再有修正，出現安全問題時重新評估 |
| 2026-11-14 | 開發模式的 proxy port 改為每個請求從 dev 資料夾（`target\debug\data\`）的 `settings.json` 讀取；Vite `server.fs.deny` 另加 Cargo 的 `target` 資料夾 | Vite 比 app 先啟動，資料夾第一次啟動可能自動換 port，port 修改小頁面也可能存下新的 port，只在啟動時讀一次會對不上；`null` origin 讀得到 Vite 提供的檔案，而 dev 資料夾（設定、記錄檔、WebView2 資料）在 `target` 裡 |
| 2026-11-15 | UI E2E 從 MVP 之後移進 MVP，用 Playwright＋Chromium；dev.md 人工檢查清單只留自動化做不到的項目 | 抽屜、對話框與版面的手動檢查每個切片都要重走一遍，jsdom 又測不了；Chromium 與 WebView2 同引擎，結果可信。真的 Twitch／OBS 連線、原生視窗 ✕、系統匣與 OBS 實際畫面，仍得人工確認 |
| 2026-11-15 | pre-push 依推送的檔案，跳過不受影響的檢查；Rust 編譯可選用 sccache | 每個 worktree 有自己的 `target\`，第一次編譯很慢，只改文件或前端也要等完整的 Rust 檢查；CI 每次仍跑完整檢查 |
| 2026-11-15 | 聊天室樣板改為從內建款式選擇（預設、精簡單行、泡泡），資料夾樣板變成手動指定的 `custom`，不再自動複製預設樣板 | 多數實況主不會寫 HTML；資料夾裡一直有一份有效樣板時，選擇器會沒有作用 |
| 2026-11-15 | 合併方式由 squash 改為 rebase-merge；每個 issue 固定一個 commit，一個 PR 可放多個獨立 issue；太大的 issue 拆成 sub-issue | `main` 保持一條直線，每個 issue 一個 commit，同時減少 PR 數量 |
| 2026-11-16 | Twitch scope 加上 `bits:read` | 切片 2 的特效包含小奇點；舊登入會提示重新登入一次 |
| 2026-11-16 | 特效的預設音效由 `scripts/generate-chime.mjs` 用 Node 內建模組合成 | 不必找可再散布的音檔，授權單純（本專案 MIT）；腳本與產物一起 commit，測試確認兩者一致 |
| 2026-11-16 | SQLite 與 migration 前自動備份在切片 3 建立：單一資料庫檔 `toolkit.db`、只開一條連線、備份用 `VACUUM INTO` 且不自動刪除 | 單一連線就是唯一的 writer，不會遇到 `SQLITE_BUSY`；備份只在升級時產生，數量少，自動刪除反而可能丟掉唯一能還原的那份 |
| 2026-11-16 | outbox 與停用時的「暫停／關閉」從兌換紀錄切片延到打卡簽到切片；兌換紀錄先不發布 `RedemptionRecorded` | 兌換紀錄切片還沒有任何訂閱者，打卡簽到才是第一個；沒有訂閱者時做出來無法用真實情境測試 |
| 2026-11-16 | outbox 在切片 4 建立：表與 migration 屬於 core；重試共 5 次（間隔 1、2、4、8 秒）後移入 dead-letter；投遞完成的事件每 10 分鐘清除 | 重試期間依序擋住同一個訂閱者，打卡才不會亂序；上限讓一筆壞事件最多擋 15 秒左右 |
| 2026-11-17 | `.stbackup` 在切片 6 建立：zip（`zip` crate，只開 deflate）＋`manifest.json`（每個檔案的大小與 SHA-256）；另存新檔用 WebView 的 `showSaveFilePicker`，不加 Tauri dialog plugin | 不必多一個 plugin 與它的 capability；zip 用一般工具就能打開檢查 |
| 2026-11-17 | 還原在重新啟動後、開資料庫前套用：先把目前的資料存成 `backups/before-restore-*.stbackup`，再以改名整份換掉，失敗就放回原本的資料 | 資料庫開著時無法安全替換；改名在同一個資料夾內，失敗時能完整放回，還原前的備份也能用同一個畫面還原回去 |
| 2026-11-17 | UI E2E 移出 PR 的 CI 與 pre-push，改成手動觸發與發布前跑；合併進 `main` 不再重跑 CI | E2E 是最慢的一步（約 5.5 分鐘中的 77 秒），改動又進得快；守住資料規則的 Rust 與前端單元、整合測試仍是每個 PR 的必要檢查；rebase-merge 合併的就是 PR 已檢查過的 commit |
| 2026-11-17 | `THIRD_PARTY_LICENSES` 在切片 7 建立：只在發布建置時產生、不 commit，前端建置時內嵌，設定頁「關於」以純文字顯示 | 永遠和當次建置的 lockfile 一致；PR 不必多一步檢查，開發者也不必為了改套件安裝 `cargo-about` |
| 2026-11-17 | release workflow 在切片 7 建立：推 `v*` tag 後先跑 UI E2E 與版本檢查，再建置 zip，只建立草稿 release；拿掉用不到的 `bundle.targets` | 發布前由人下載草稿檢查；三處版本一致，程式顯示的版本才會和 tag 相同；`--no-bundle` 不產生安裝檔 |
| 2026-11-17 | 新版提示在切片 7 建立：Host 查 GitHub 的 `releases/latest`，共用現有的 HTTPS client；dev 版不查 | dev 版本編號沒有發布版的意義；只有正式版管理視窗能用下載頁的指令 |
| 2026-11-18 | 管理 UI 版面改成固定頂部＋上方群組分頁（最多兩層），首頁維持功能磚＋抽屜 | 功能變多後只靠首頁磚找不到功能；分頁讓每個頁面點一下就到，固定頂部讓連線狀態一直看得到 |
| 2026-11-18 | 放棄 MVP，改以原型的完整功能為目標分階段做；issue label 改依階段；Twitch 權限改成在功能第一次開啟時才申請 | MVP 的功能和原型設計落差太大，單獨發布沒有意義；一次申請全部權限，只用少數功能的人，也得同意多餘權限 |
| 2026-11-21 | 管理 UI 對齊原型：頁面改滿版（上限 120rem）、常駐聊天室預設開啟、功能磚顯示大數字、首頁不分組並直接在格線上編輯、階段卡與佇列成為格線裡的區塊、小磚點一下就地展開、三個階段各一組首頁、完整頁共用頁首列、還沒做的功能用灰色磚、小磚一樣高、模擬事件視窗 | 原型的版面才是目標；窄欄在寬視窗留下大片空白，聊天室在直播時幾乎都開著 |
| 2026-11-22 | 管理 UI 的導覽改成三層：群組、分類、頁面分頁 | 子分頁太多時很難馬上點到；分類讓第二排維持幾個就好 |
| 2026-11-25 | 開發模式下還沒做的頁面可以點，後端完成前先照原型做出前端畫面 | 用真的元件補齊畫面，能提早發現共用元件與樣式的落差；正式版仍是灰色，使用者不會看到不能用的頁面 |
| 2026-11-26 | dev 建置只開自己建立的資料夾（`dev-folder` 標記），新資料夾預設 port `47811` | 正式版資料庫被開發中的 migration 套用過後，正式版會拒絕開啟；dev 建置佔用 `47810` 時，OBS 會顯示開發中的畫面 |
| 2026-11-26 | 新增測試用假服務 `crates/fakes`，不連 OBS 與 Twitch 也能跑完整流程 | 模擬事件（`source=simulation`）不寫入正式紀錄，測不到連線、兌換紀錄與去除重複；假服務走真的連線流程 |
| 2026-11-29 | Twitch 權限改成登入前在一份清單裡勾選，登入一次就授權全部 | 原本每開一個缺權限的頁面就要重新登入一次，無法一次開通；Twitch 的授權頁不能個別取消，所以清單做在工具裡 |
| 2026-11-30 | 功能權限加上 `user:read:follows` | 揪團頁要列出追隨中正在直播的頻道（Helix Get Followed Streams）；跟著揪團一起在權限清單勾選 |
| 2026-12-02 | 加入 `tauri-plugin-global-shortcut` | 桌面置頂聊天室開著滑鼠穿透時點不到視窗，要在遊戲裡按一組鍵暫時解鎖；從系統匣或管理頁解鎖都得先離開遊戲 |
| 2026-12-03 | CI 的 Rust 測試改用 `cargo-nextest` | 每個測試一個 process，互不干擾；本機實測比 `cargo test` 快約 2 倍（約 25 秒對 52 秒） |
| 2026-12-05 | 管理介面加入 10 套主題（5 深、5 淺） | 原型定案的主題；淺色主題把 surface 色階反過來排，PrimeVue 深色配色的語意（文字、卡片、邊框）不變，頁面不用另寫主題樣式；對比度由單元測試依色票驗算 |
| 2026-12-05 | 抽屜改依原型：標題圖示、固定的底部列，900px 以下為底部面板 | 內容很長時「開啟完整頁」不用捲到底；平板寬度的右側 modal 蓋住大半畫面，底部面板和手機一致 |
| 2026-12-08 | PrimeVue 4.5.5 換成 OpenVue 1.2.0、`@primeuix/themes` 換成 `@openvue/themes` 1.2.0、PrimeIcons 7.0.0 換成 `@openvue/openicons` 1.4.0 | PrimeVue 4 不會再有修正；OpenVue 是它仍在維護的 MIT fork，API 相同，只換套件名稱，之後的錯誤與安全修正能跟著升級。圖示用相容層保留 `pi` 類別名稱，換回原套件只要改回名稱 |
| 2026-12-09 | 頁面標題列固定的條件由「高至少 560px」改成「高至少是文字基準大小的 42 倍」；大字級、一列放不下時頂部的程式名稱只留圖示 | 文字大小 150% 或 800×600 時，固定在頂端的列吃掉超過一半的畫面 |
| 2026-12-10 | 桌面視窗改用浮動滾軸：三個視窗都設 Tauri 的 `ScrollBarStyle::FluentOverlay`（WebView2 的正式選項），管理介面只設 `scrollbar-color`，不設 `scrollbar-width` | 窄視窗時佔寬的滾軸看起來不像手機介面；CSS 已無法讓滾軸疊在內容上（`overflow: overlay` 已移除）。同一天先用過 Chromium 的 `FluentOverlayScrollbar` 啟動參數，後來改用正式選項：那是沒寫進文件的旗標，而且自訂啟動參數會整組取代 wry 的預設參數；Edge 的 `msOverlayScrollbarWinStyle` 在 WebView2 158 沒有效果 |
| 2026-12-10 | VTuber Plus 安裝資料夾的「選擇」加 `tauri-plugin-dialog`：只在 Rust 端使用，包在沒有參數的 `pick_vtuber_plus_folder` 指令後面，不授權 plugin 自己的 `dialog:*` 指令 | Host 要讀那個資料夾，網頁的 `showDirectoryPicker` 拿不到完整路徑；2026-11-17「不加 Tauri dialog plugin」只為這個用途改變，另存新檔仍用 `showSaveFilePicker` |
| 2026-12-11 | 介面原型逐頁改成分化的 Vue 原型 app（`apps/web/prototype/`）：沒改的頁面直接用 app 的程式，改到哪頁才複製哪頁，Host 用假的；單檔 `prototype/ui-v2.html` 的畫面已全部搬進原型 app，單檔只在每個畫面確認兩邊一致後才標明「已移到原型 app」，標明之後只改原型 app | 一頁一個資料夾，平行開發少衝突；定稿後同一套 Vue 程式移回 app，不用重畫 |
| 2026-12-13 | 單檔原型 `prototype/ui-v2.html` 凍結：開頭標明所有畫面已搬到原型 app，之後不再修改，設計只改原型 app | 畫面已逐一對照過；逐畫面標記沒有額外價值，兩份並存只會讓人改錯邊 |
| 2026-12-18 | 本機 `pre-push` 的前端、原型、Rust 三條線同時跑，線內依序；Rust 測試有裝 nextest 就用它；`accept.mjs` 的路由走訪分給 4 個瀏覽器 context | 整輪從約 464 秒降到約 185 秒，檢查項目一個沒少；Rust 線內仍依序，因為 cargo 共用 `target/` 的鎖，原型的建置與瀏覽器檢查共用 `prototype/dist`，也不能同時跑 |
| 2026-12-19 | 主題收斂成 4 組深淺配對（8 套），預設靜默深灰 | 原型比較後定案；靜默去掉正常狀態的顏色，只留琥珀與紅；拿掉色偏最重、容易和警告色撞色的櫻花，其餘舊主題由新配對取代；尚未發布，不保留舊名稱 |
| 2026-12-25 | 管理 UI 的外殼對齊原型：桌面的兩排分頁換成路徑列，分頁列只留在手機，拿掉「放在上方／下方」；頂部列放得下就只有一排；頁面最寬從 120rem 改成 72rem；頁面標題不再固定，長清單的搜尋與分頁列緊貼頂部；加 Ctrl+K 頁面搜尋 | 兩排分頁和固定的標題佔掉太多高度；路徑同時說明現在在哪裡。跨群組換頁多按一兩下，由 Ctrl+K 補上。窄一點的頁面，開關右側的聊天室時內容不移動 |
