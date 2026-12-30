<!-- source: docs/design/overlay-templates.md source-sha256: d8b6d11af63027e629c854cd4c019dba188072d495500396c3f90e0b1fd35755 -->
[繁體中文](../../design/overlay-templates.md) | **English**

# Overlay templates: click to adjust, drag to lay out, and share

Status: design settled (2026-12-06; changed to layer-based editing on 2026-12-07), being built: the prototype (section 12, segment 1) and the template folders' checks and read-only routes (part of segment 2) are done; the admin API, the editor and 「套用到 OBS」 are not, so OBS does not use templates in the new format yet. The current rules are in [architecture.md](../architecture.md), "User templates" and the section of each overlay; building this rewrites those sections too. The security rules in `AGENTS.md` do not change.

## 1. Goal and scope

Every overlay that goes into OBS and shows something uses one template system: chat, alerts, the check-in card, song requests, counters, leaderboards, polls, the break card, the marathon timer, credits and warnings. In the admin window's editor the streamer clicks a part or layer to adjust its properties, drags things to lay them out and adds images and text of their own; pressing "Apply to OBS" takes effect at once. Templates can also be exported and imported as zip files to share them. Advanced users edit the local template folder in their own editor.

Editing happens only in the local admin window; there is no cloud website ([scope.md](../scope.md) lists that as not doing). The console (the OBS dock or a paired browser) cannot edit templates, because the console never touches settings or file import.

Out of scope:

- The sound and background music overlays: `overlay/bgm/main.ts` only plays audio and shows nothing; a "now playing" card would be a separate feature.
- The shoutout clip player: it embeds the Twitch player.
- The desktop chat window: a separate Vue component with its own settings that only imitates the built-in chat looks with its own CSS and does not load chat templates; this phase leaves it alone.
- A code editor inside the admin window.

## 2. Current state

| Overlay | How its look is changed today |
|---|---|
| Chat | 3 built-in templates (`default`/`compact`/`bubble`) plus the folder template `templates/chat/`; the folder template has no UI entry, so `settings.json` must be edited by hand and the app restarted; the Host scans every second and reloads it live |
| Alerts | 3 built-in templates (`default`/`banner`/`text`); no custom templates |
| Check-in card | Built-in styles `simple`/`journal` plus a form (colors, images, slots per row, title, animation) plus animation pack zip uploads (an HTML/CSS template that may include allowlisted images, fonts and sounds; no scripts) |
| Others | Fixed Vue components; most follow "Overlay appearance" (3 themes plus text size), and some have look data of their own, such as the credits background images; each is kept when it moves to templates |

The OBS chat shows only chat messages: follows, subscriptions, raids and channel point redemptions appear only in the admin window's chat log. Messages carry the sender's roles (`badges`), first chat and Bits, but none of it reaches the rendered elements, so a template cannot style by role. The alert title text is fixed in the UI language files (`alerts.text.<kind>`), and the streamer cannot change it.

There are three template parsers: `overlay/chat/template.ts` (`clean`, `parseTemplate`), `overlay/alerts/` and `overlay/checkin/pack.ts` (`parsePack`, `fillPack`). The Host's zip checks are in `crates/host/src/card_packs.rs`, with tests and sample assets in `crates/host/src/card_packs/`.

## 3. One template, five ways to change it

All five ways change the same template folder:

1. Click to adjust properties: click a part or a layer on the canvas or in the layer list, and the panel on the right shows only its properties; clicking empty space shows "Whole template".
2. Drag to lay out: drag movable parts and layers on the canvas, resize them, align them or reset their position (see section 5).
3. Custom layers: add decorative images or text with "+ Image" and "+ Text" (see "Layers" in section 5).
4. Extra CSS: a folded plain-text box under "Whole template", saved as `custom.css`, for people who want to paste a few lines of CSS. The panel of a part or layer has "Write this part in extra CSS", which adds its selector to the end of the extra CSS with the cursor inside the braces.
5. Local folder: press "Open template folder" and edit `template.html` and `style.css` in VS Code or another editor; saving updates the preview.

Entry: each feature page keeps its own "Templates" section, and all of them open the same editor. A template menu at the top left of the editor switches to another template of the same kind without going back to the library; each template keeps its own draft.

Copying and creating both result in a new template of the streamer's own:

- "Copy" on a template card: copies the template's current draft (variables, layout, advanced styles, layers, extra CSS, assets), without its version history; the name is "<original name> 的副本" ("copy of <original name>").
- "New template" in the library: enter a name and choose which built-in template of that kind to start from, or "Blank" (the default template's structure with a transparent background and the optional parts hidden, for people who want to lay it out from scratch).
- "Save as new template" in the editor: after a name is entered, saves the current draft as a new template and switches to it; the original template does not change.

Other editor actions:

- The top bar holds only "⋯" and "Apply to OBS". The "⋯" menu has versions, rename, save as new template, copy OBS URL, export and discard unapplied changes; built-in templates have no versions or rename.
- Undo/redo: the buttons above the canvas, or `Ctrl+Z` and `Ctrl+Y` (`Ctrl+Shift+Z`). Each template keeps its last 50 steps; a pause of 0.4 seconds closes a step, so a whole drag or a run of typing is one step. While the focus is in a text box, the text box keeps its own undo. A version restore and a discard are each one step and can be undone. The undo history lives only while the editor is open and is not saved.
- Discard unapplied changes: the draft goes back to the version applied last; with no version yet, it goes back to what it was when created.
- The canvas background switches between a dark and a light checkerboard, to make dark text on a transparent background easier to see; a screenshot of the streamer's own stream can also serve as a reference image, to see how translucency, glow and outlines look over the real picture, with a switch back to the checkerboard at any time. It affects only the preview (see section 11).

### Editor layout

- Left: the layer list. On top are the core parts (the `parts` the template declares), which can be shown or hidden but not deleted; below are the custom layers, which can be added, given another image, moved forward or back, shown or hidden, and deleted.
- Middle: the canvas (it stays on screen while scrolling down), the sample data switch, undo/redo and the canvas background switch (dark checkerboard, light checkerboard, reference image).
- Right: the property panel, which shows the properties of one thing at a time:
  - Nothing selected (click empty space): "Whole template", meaning the variables not tied to a part, such as the background (plain color, background image, opacity), the overall font (uploaded fonts included), corner radius, and the effects of the whole template (see "Effects" in section 5); "Assets", "Extra CSS" and "Open template folder" are folded below, and chat also has "Role styles". "Assets" lists the template's images and fonts, and those not in use can be deleted.
  - A core part: that part's variables and effects, plus position and size for a movable part. The alert "Title" and the chat "Event text" also show the current display text and "Edit" (see "Display text" below).
  - With a part or layer selected, "Advanced style" (see section 5) is folded below, followed by "Write this part in extra CSS".
  - An image layer: replace image, position, width and height, opacity, corner radius, effects.
  - A text layer: content, font, font size, color, outline or shadow, position and box width, effects.

### Roles and events in chat

- The sample data gains a "Roles and events" set: messages from the broadcaster, a moderator, a VIP, a subscriber, custom roles, a first chat and Bits, plus event lines. Clicking any of them selects its part.
- "Role styles" (phase one): pick a role (broadcaster, moderator, VIP, subscriber, each custom role) to change its name color, text color, background and background opacity, and to add an icon before the name. Only the fields switched on override the template, and "Reset this role" clears them all. The role menu is in priority order, highest first. While it is open, the canvas switches to the "Roles and events" sample and dims the messages that do not have this role. The values follow the draft and can be undone; see "Role styles" in section 5 for how they are stored.
- When a message has several roles, the styles stack and conflicting fields follow this priority, lowest first: subscriber, custom roles (higher on the roles page wins), VIP, moderator, broadcaster.
- Full variants come in phase two: overriding every variable and advanced style per part, also for states such as first chat, highlighted messages and Bits, and for each event kind. Until then, people who write CSS can use the attributes in section 7 in the extra CSS.
- Event lines (follow, subscription, raid, channel point redemption) have these parts: event box, event icon, event text, and the name in the event. Whether the OBS chat shows each kind is switched in the chat settings under "Events", all off by default to avoid repeating the alerts. The switches are not in the template, so changing or importing a template does not touch them.
- Bits are a chat message already, not an event: they show as usual, with `data-bits`.
- Custom roles belong to the viewer feature (done) and can be clicked in the editor like any other role.

### Display text

The alert titles and the chat event lines are content, not appearance, so their text is stored in each feature's settings and not in the template: changing templates, or copying or importing someone else's, never changes the streamer's wording. The check-in card title already stays in the check-in settings, so the rule is the same.

- The alerts settings page has "Display text", one field per event kind; under "Events" on the chat settings page, each kind has a switch and a text field. Left empty, the built-in text is used, and it follows the UI language. Chat is narrow and its lines are short, so chat and alerts each have their own set.
- In the editor, selecting the alert "Title" or the chat "Event text" shows the current text and "Edit" in the property panel; double-clicking a title on the canvas does the same. For alerts it edits the kind of the current sample; for chat, the event that was clicked, and the kind can also be switched in the panel. The chat panel also has a "Show in OBS" switch; it is the same setting as the "Events" switch in the chat settings, takes effect at once and is not a draft change. Event lines that are switched off are dimmed on the canvas.
- "Edit" opens a dialog with a text field, buttons that insert fields, "Use built-in text", Cancel and Save, and the note "Shared by every alert template; takes effect once saved" ("every chat template" for chat). The dialog saves straight into the feature settings: it is not a draft change, not an undo step, and does not trigger the automatic copy of a built-in template. The preview and OBS switch to the new text at once.
- The syntax is `{…}`, as in the chat bot, and accepts field names in Chinese or English (`{觀眾}`/`{user}`); at most 100 characters. A field the kind does not have is shown as typed; the dialog points it out but does not block saving.
- The check-in card works the same way: selecting "Title" or "Description" lets you edit the text (fields are written `#觀眾#`), and selecting "Stamps" sets how many go in a row. These three are edited only in the editor and are no longer on the "Card style" page; every card template shares them, a change takes effect at once, is not a draft change, and does not trigger the automatic copy of a built-in template. "When already checked in today" is about when the card shows, so it stays on the "Card style" page.
- Each feature defines the fields its kinds can use; templates do not declare them:

| Alert | Fields | Chat event | Fields |
|---|---|---|---|
| Follow | `{觀眾}` | Follow | `{觀眾}` |
| New subscription | `{觀眾}` `{方案}` | Subscription | `{觀眾}` `{方案}` `{月數}` |
| Resubscription | `{觀眾}` `{月數}` | Raid | `{觀眾}` `{人數}` |
| Gift subscriptions | `{觀眾}` `{數量}` | Channel point redemption | `{觀眾}` `{獎勵}` |
| Bits | `{觀眾}` `{數量}` | | |
| Raid | `{觀眾}` `{人數}` | | |
| Hype Train | `{等級}` | | |

  (The English field names are `{user}`, `{tier}`, `{months}`, `{count}`, `{viewers}`, `{reward}` and `{level}`.)
- Today's `AlertPayload` has only `userName`, `months`, `count`, `bits` and `viewers`. The tier, the Hype Train level and the redeemed reward's name must be added to the event formats first; until then the dialog does not list those fields.

## 4. Template folder

`templates/<kind>/<UUID>/`:

- `template.json`: `name`, `kind`, `base` (the built-in template it was copied from), `format` (version), `parts` (part declarations), `vars` (variable declarations), `layers` (custom layers, see section 5), `effects` (see section 5)
- `vars.json`: variable values
- `template.html`: an HTML fragment using the kind's binding markers and `data-part`
- `layout.json`: structured data for drag positions and advanced styles, from which the Host generates `layout.css` (see section 5)
- `style.css`, `layout.css` (generated by the Host, not edited by hand), `custom.css` (extra CSS, at most 64 KB)
- Images, fonts (`.woff2`/`.woff`/`.ttf`/`.otf`) and sounds (the animation pack allowlist); every kind of overlay can upload images and fonts. Templates and animation packs cannot load images, fonts, styles or pages from outside (the overlay and template CSPs allow only the Host and `data:`, and outside images only from Twitch's image CDN), so any font they use is bundled in the template
- Asset store: assets saved by content hash on apply, for the snapshot and history versions (see section 10)

Built-in templates use the same format. Their sources are in `apps/web/src/overlay/<kind>/templates/<id>/`, embedded in the executable and read-only. The first time the streamer adjusts details or drags parts on a built-in template, it is copied to "My templates" first and the copy is changed, with a one-time notice on screen; the name is "<built-in name> 的副本" ("copy of <built-in name>").

## 5. Named parts (`data-part`)

Editable elements are marked in `template.html` with `data-part="<key>"` (for example `card`, `avatar`, `title`, `message`, `name`); `parts` in `template.json` declares each part's `label`, which `vars` it uses, whether it can be dragged (`movable`, `resizable`), and which font size or size variable the resize handle changes (`size`).

- Parts are located only by name, never by DOM index, so they stay put when a user changes the HTML structure locally.
- A template without `data-part` still shows; it just cannot be clicked or dragged, and the admin UI says so.
- A part key accepts only `^[a-z0-9-]{1,40}$` and must be declared in `parts`; a `data-part` in the HTML without a declaration is reported as an error by the check. The exception is a runtime part the Toolkit declares for the kind (for now only `title-name` in alerts and chat, see section 7): the runtime creates it and it is not in `template.html`; a template that declares it in `parts` or writes a part of the same name in its HTML is reported as an error.
- There are two kinds of canvas, decided by the OBS source size:
  - Component (chat, the check-in card, song requests, counters, leaderboards, polls, the marathon timer and other sources that are not 1920×1080): the canvas is the overlay itself and the component fills it; its position and size are left to the OBS browser source, with no frame position of its own. On the canvas only parts declared movable and custom layers can be dragged.
  - Full screen (alerts, the break card, warnings and other 1920×1080 sources): the frame is a movable part, dragged into place like custom layers, with 9-point alignment.
- The parts within a list row (avatar, name, body) cannot be dragged; they can only be clicked to adjust their style and shown or hidden, so a scrolling list cannot be broken by dragging.
- What is selected and what is dragged are the same thing: a drag always moves the thing that was pressed; a part that cannot move only gets selected and never drags its container.
- Text is never sized with CSS `scale`: text changes size through its font size and box width, images and icons through width and height; the resize handle changes exactly these values, so text does not blur or stop wrapping.
- Layout choices such as "avatar on the left or right" are `select` variables declared by the template author; the CSS switches on the variable.
- Avatars (check-in card, chat) and the stamps of the check-in card can have a shape (circle, rounded, square) and an uploaded frame image; every stamp cell shows the frame, stamped or not. The shape decides the outline of the whole cell, and the picture and the circles the layout draws follow it. A frame image with a transparent middle is laid over the whole cell; one with an opaque middle shows only a ring around the edge, with both edges cut to the shape, so it never covers the avatar or the stamp. The frame is centred on the avatar or cell and is 100–200% of its size; this setting appears only once an image is chosen, and with a frame image the layout's own border is not shown. The stamps of the "thin bars" layout are a row of thin bars, with no frame image and no number per row.

### Layers

Custom layers live in `layers` in `template.json`; the shared runtime draws them above the template content without changing `template.html`:

- Each layer: `id` (`^[a-z0-9-]{1,40}$`, not the same as a part key), `type` (`image` or `text`), position and size (`x`, `y`, `w`, `h`, relative to the canvas), `z` (stacking order), `visible`, and the properties of its type.
- Image layer: `file` (an image file name in the template folder, with the same rules as `image` in section 6), `opacity`, `radius`. The runtime builds the URL.
- Text layer: `text` (filled in only through `textContent`, at most 200 characters), `font`, `size`, `color`, `stroke` (none/outline/shadow).
- A template has at most 20 custom layers. The Host validates them against these rules on save and on load; a layer that fails is skipped as a whole and listed in the errors.

### Advanced style

For people who want fine control but cannot or would rather not write CSS. Each kind of data is stored in one place only:

- `layout.json`: `parts.<key>` holds a core part's position (`x`, `y`, `w`, `h` for a movable part) or offset (`dx`, `dy`), `hidden` (for a part without a show variable) and `style` (advanced style); `layers.<id>` holds only a layer's `style`. Deleting a layer deletes its data too.
- A layer's position, size, stacking order and `visible` live only in `layers` in `template.json`; whether a part with a show variable (for example the avatar) is shown is decided by `vars.json`.

- Advanced style (structured fields): padding (vertical, horizontal), border (width, color, solid/dashed/dotted), shadow (X, Y, blur, color), letter spacing, line height, text alignment (unchanged/left/center/right), rotation (−180 to 180 degrees), opacity (0 to 100%). The Host validates them: numbers must be finite and are clamped to each field's range, colors accept only `#rrggbb`, and choices accept only the listed values; a field that fails is dropped and the other fields still apply. "Reset style" clears all advanced style of that part or layer at once.
- People who write CSS use the extra CSS; there is no separate CSS box per part: "Write this part in extra CSS" adds `[data-part="<key>"] { }` (for a layer, `[data-layer="<id>"]`) to the end of the extra CSS.
- The Host generates `layout.css` from `layout.json`: one `[data-part="<key>"]` block per part, holding position and advanced style in that order, and one `[data-layer="<id>"]` block per layer, holding advanced style (the runtime draws layer positions from `layers`). Everything in it comes from validated structured values, with no CSS text written by the user. `custom.css` loads after it and can override it.
- The Host always regenerates `layout.css`: a `layout.css` from an imported zip or edited locally is not used, and it is rewritten from `layout.json` on save, apply and import.

### Role styles

Chat role styles are also stored in `layout.json`, under `variants`:

```json
"variants": {
  "role:moderator": { "vars": { "nameColor": "#22c55e", "msgBg": "#14532d", "msgAlpha": 80 }, "icon": "sword.png" }
}
```

- Keys accept only `role:broadcaster`, `role:moderator`, `role:vip`, `role:subscriber` or `role:role-<id>`. A custom role's `<id>` accepts only `^[a-z0-9-]{1,40}$`: the Host turns the viewer module's role ID into this format, and a role it cannot turn gets no attribute and no rules; the runtime sets `data-roles` with `setAttribute`, and only the Host builds CSS selectors, from validated values. In phase one `vars` accepts only `nameColor`, `textColor`, `msgBg` (`#rrggbb`) and `msgAlpha` (0–100). Invalid keys or fields are dropped and the rest is used.
- `icon` is an image file name in the template folder, under the same rules as the `image` type in section 6 (file names match only `^[A-Za-z0-9._-]{1,100}$`, the file exists, images only). The runtime builds the URL and inserts it before the name; it is never put into CSS. An image used as an `icon` counts as in use and cannot be deleted.
- The Host turns `variants` into rules in `layout.css`, with the role attribute plus the part as the selector, for example `[data-roles~="moderator"] [data-part="name"] { color: #22c55e; }`. The runtime puts `data-roles` on each message's root element, and the selectors also cover a part that is the root element itself. The rules are written in the priority order from section 3, lowest first, so the higher role wins when they stack. Each role writes only the fields it sets: the name color and text color as `color` on the `name` and `text` parts; the background and opacity as `--role-msg-bg` and `--role-msg-alpha`, which one rule then combines into the background (an unset one uses the template's value). So a higher role overrides only the fields it sets, and an opacity on its own also works.
- Role rules are more specific than a plain `[data-part]`, so extra CSS that should override one must include the role attribute in its selector too ("Write this part in extra CSS" still writes only the part).

### Effects

Parts, layers and the whole template can have effects, stored in `effects` in `template.json`:

- There are four moments: entrance (`enter`), loop (`loop`), stamp (`stamp`) and exit (`leave`). Only the stamps of the check-in card have the stamp moment; a stamp has no entrance of its own, as the whole grid comes in with the card. Only the outermost things have an exit: the whole template for the check-in card, and the card and the layers for alerts (the layers are not inside the card). The parts and layers of the check-in card and the parts in the alert card leave with the card, since an exit of their own would only leave a hole in it. The chat is always on screen, so its messages and events have only an entrance, its layers only a loop, and its other parts and the whole template none. The alert's card is itself a part, so alerts have no effects on the whole template either.
- Each moment has at most one effect: `effects.<target>.<moment>` holds `use` (the effect ID), `ms` (its length, 100 to 10000 milliseconds) and `delay` (0 to 5000 milliseconds). `<target>` is `p:<part key>`, `l:<layer id>` or `whole` (the whole template).
- The whole template includes the template content and the custom layers, which move together.
- An effect is plain data, with no CSS and no scripts: `id`, `name`, `for` (the moments it can be used at), `ms`, `ease` and `frames`. Each frame has `at` (a percentage of the time) and may add a shift (`x`, `y`, as percentages of the target's own size), scale, rotation, opacity, blur and brightness. The last frame always returns to the target's own look; an exit plays the effect backwards.
- The runtime plays them with the Web Animations API and leaves a part's offset (`translate`) and the rotation of its advanced style (`rotate`) alone. Nothing plays when the system is set to reduce motion.
- For a stamp, its slot shows empty until the stamp lands, and only then does the count go up by one; on a full card, 「集滿」 (full) appears only after the last stamp has landed.
- The Host validates them on save and on load: the target, the moment and the effect ID must exist, and the effect must be usable at that moment; an entry that fails is dropped and the others still apply. Times are clamped to their range. Deleting a layer deletes its effects too.
- One set of effects, 「基本」 (basic), is built in; style packs can bring others (see the next section).

### Style packs

A style pack holds part styles (for the avatar and the stamps) and effects that someone else made; once imported, every template can use them. The prototype has the screens, with a faked import; the file format of the zip and its size limits will be decided when the import is built.

- A style pack only draws what is inside a part. The part's place, size and data, and the moment a stamp lands, are still up to the template. A style has settings of its own, with the types and validation of section 6.
- An avatar style must have a `<slot>`, the place for the avatar; without one it cannot be imported.
- A template keeps its own copy of what it uses, so removing a style pack only takes it off the lists, and the templates that use it are not affected.
- Effects are plain data, under the same rules as "Effects" above.
- The HTML and CSS are cleaned by the rules in section 8; a pack with a script is refused as a whole, with the file name and line listed. Each style is drawn in a shadow root of its own: its CSS cannot reach the template, and extra CSS cannot reach into it.
- The HTML and the CSS must go into the shadow root separately: the CSS through a `CSSStyleSheet` or the `textContent` of a `<style>`, never joined with the HTML into one string that is then parsed. Otherwise CSS containing `</style></template>` would let what follows it out of the shadow root. The prototype only has sample packs of its own, so it does join them; the real one must not copy that.

The prototype's four built-in check-in cards pick their layout with a variable, `design`; that is only how the prototype does it. A real template has its layout in its own `template.html` and `style.css`, without this variable.

## 6. Variables

Each item in `vars` has `key`, `type`, `label` and `default`. The only types are:

- `color`, `number` (`min`/`max`/`step`/`unit`), `select` (a list of options), `toggle`, `font` (built-in fonts plus font files in the template), `image` (an image in the template), `text` (only filled into a `data-field` as text, never into CSS)

Values are validated by type before they become `--v-<key>`, which blocks CSS injection:

- Colors accept only `#rrggbb[aa]`; numbers are checked against their range and step.
- An `image` or `font` value must be the name of a file that exists in the template folder, and file names accept only `^[A-Za-z0-9._-]{1,100}$` (blocking `)`, `"`, `'`, `;`, `\` and spaces); the runtime builds `url("…")` and `@font-face` itself and never pastes user strings in. Built-in fonts come from a fixed list.
- `select` accepts only the declared options.

Values are stored in the template folder's `vars.json`, so they travel with the draft, the snapshot, the 10-version history, exports and backups; the Host validates them against the declarations in `template.json` both when saving and when loading, and an invalid value falls back to `default`. `settings.json` keeps only each kind's default template ID.

## 7. Binding

Each kind has one contract, and all kinds share one minimal set of markers; this does not grow into a template language:

- `data-field="<name>"`: filled with `textContent` or an image attribute
- `data-list` plus `<template data-item>`: lists (chat messages, leaderboard ranks, the song request queue, poll options)
- `data-part="<key>"`: an editable part (see section 5)
- `data-state` and `data-kind` on the root element: for CSS to style each state
- CSS variables carry numbers: `--progress` (goal bars, poll shares), `--duration`, `--index`

Chat and alerts also have:

- In the chat list, each message's root element carries `data-roles` (space-separated: `broadcaster`, `moderator`, `vip`, `subscriber`, `role-<id>`; custom roles use their ID, not their name, so names never reach a selector), plus `data-first`, `data-bits` and `data-highlighted`. A role's name is filled into the role tag (the `role-tag` part) only through `textContent`.
- Event lines are written in `<template data-item data-kind="event">`, and each one's root element carries `data-kind` (`follow`, `sub`, `raid`, `redeem`); a template without an event line uses the Toolkit's built-in one. Text typed with a redemption and subscription messages are filled in only through `textContent`.
- Display text: the alert `data-field="title"` and the chat event line's `data-field="eventTitle"` are filled from the feature settings' text (see "Display text" in section 3). The runtime splits the text into pieces, fills field values only through `textContent`, and wraps `{觀眾}` in `<span data-part="title-name">`.
- `title-name` is a part the runtime creates and the Toolkit declares; it does not need to appear in `template.html`. When the Host compares `parts` with `template.html`, it does not count it as missing, and a template cannot declare a part with the same name.
- People who write CSS can use these attributes to select particular roles, states or events in the extra CSS.

Timing, scrolling, queuing and other logic stay in our JS; templates hold only markup and CSS. Each kind documents its fields, lists, parts and states, and comes with sample data for the preview.

## 8. Shared overlay runtime

`apps/web/src/overlay/template/`: fetch, parse with `DOMParser`, clean (`script`, `iframe`, `on*`, URLs other than http(s)/data), rewrite relative paths, swap only after the stylesheets load, apply variables, fill fields and lists, and load `layout.css` and `custom.css`. Chat, alerts and check-in switch to it, and the three duplicate parsers are deleted.

- The template's `style.css` is loaded inside `@layer template`, while `layout.css` and `custom.css` are unlayered, so advanced styles and role styles win however specific the template's selectors are; between those two, load order and selector specificity decide. `!important` reverses the layer order and `style` attributes are not affected by layers, so `!important` in a template's `style.css` and `style` attributes on part elements in `template.html` are both reported as errors.
- It also fills in display text, splits out `title-name`, inserts role icons from `variants`, and inserts event lines into the chat list.

## 9. Host

- A new templates module: template storage, `template.json` validation (including `parts`), each kind's default, and version history. The zip and file checks move out of `card_packs` to be shared (allowlist, magic bytes, size, rejecting script and `on*`, path checks); the rules are not loosened.
- One allowlist, the animation pack's, and no SVG (done): the chat folder template no longer serves `.svg`, `.avif` or `.ico`.
- Routes:
  - `GET /templates/<kind>/{id}/{*path}` is for OBS and serves the applied snapshot.
  - `GET /templates/draft/<kind>/{id}/{*path}` is for the preview and serves the working folder; `draft` comes before the kind, so a `draft/` subfolder inside a template cannot collide, and relative paths resolve correctly under both routes.
  - Both keep the template CSP, `nosniff`, `no-store` and `Access-Control-Allow-Origin: *`.
- Admin API: list, copy, create (from a built-in template or blank), rename, save variables and extra CSS, save layers and effects, save `layout.json` (it accepts only structured positions, advanced styles and role styles; the Host validates them and generates `layout.css` itself), upload assets, delete assets, delete templates, set the default, apply, restore a version, import, export.
- "Open template folder": a new Tauri IPC command that accepts only a template UUID; the Host resolves it to `templates/<kind>/<UUID>/` and opens that in File Explorer; it never accepts an arbitrary path. Only the admin window's capability gets it.
- Live reload: the per-second scan covers only `templates/chat/` today; it extends to the working folder of every user template. On a change the Host re-checks the template and publishes a draft update for the preview (to the admin window only); OBS is not affected.
- Every "Apply" publishes `template.changed` (with the kind and the template ID), and the existing live reload follows it.
- The chat overlay (`/ws/overlay?kind=chat`) also receives the events switched on in the chat settings (follow, subscription, raid, channel point redemption), in the same list as the chat messages and under the same message limit; `chat.removed` removes only chat messages. Simulated events still show, since an overlay is not a business record.
- Custom roles: the chat module does not read the viewer module's tables; the Host adds `customRoles: [{ id, name, color }]` to the messages sent to the overlay through a public query of the viewer module.
- Display text and the chat event switches are stored in each feature's settings, not in the template folder, and do not follow export, copy or versions; the API accepts only known event kinds, with text of at most 100 characters. A change publishes a settings update, and OBS and the preview switch at once.

### No migration from the old formats

Nothing has been released and there are no existing users, so the new format simply replaces the old ones:

- The style fields of `chat_template`, `alert_template` and `checkin.card`, the folder template `templates/chat/` and the animation pack format (`pack.json`, `index.html`, `data-card-stage`) are removed; no migration code is written.
- The built-in templates and the sample animation pack (`crates/host/src/card_packs/sample/`) are rewritten in the new format with the new markers.
- Old data on a development machine that cannot be read falls back to the default, as the current rules already do.

### A different template per scene

The OBS URL takes `?template=<id>` (only a built-in ID or a UUID); without it the kind's default is used.

- Settings store each kind's default; a template card can copy that template's OBS URL.
- Alerts can also choose a template for single events on the "Each event" page; one with no choice is "Same as the default template". A scene whose URL has `?template=` uses that template for everything and ignores the choices per event; without the parameter the event's choice comes first, then the default. A preview at the top of that page follows the row in use and draws the template OBS uses for it; changing the template or the sound, or pressing the preview button, plays the picture and the sound together from the beginning. "Test" goes to OBS, which plays the sound, so the page plays only the picture and nobody hears it twice.
- A template with no version at all (it could not be applied when it was created, see the rule on creating, copying and importing below) cannot be chosen for an event. When a template is deleted, the events using it go back to "Same as the default template", and the delete dialog lists those events.
- On apply, `template.changed` carries the template ID, and every overlay that loaded that template reloads; changing the default reloads only those without the parameter.
- When the template named in a URL is deleted, the kind's default is used instead.
- When a template is created, copied or imported and passes the checks, it is saved as its first version snapshot automatically, so it can be made the default at once and its OBS URL works at once; no OBS source uses it yet, so the stream is not affected. For the copy made by the first edit of a built-in template, the first version is the built-in template as it was. A template that cannot be applied (broken files, extra CSS that is too large, text outside the canvas; see section 10) has no first version, and the list shows why: until it is fixed and applied it cannot be the default, and copying its OBS URL tells the streamer to fix it first.
- Before deleting, the admin UI lists the scenes that still use it:
  - `/ws/overlay` records only `kind` today (`OverlayKind` in `overlay.rs`); it also records the `template` parameter and reports the connection count of each template.
  - Connections show only sources that are open; while OBS is connected, the Host also reads the URLs of every browser source over OBS WebSocket and compares them, which covers scenes that are not live. Without OBS, the delete dialog notes "OBS is not connected, so scenes that are not open cannot be checked".

## 10. Draft and apply

A mistake during a stream must not go straight into OBS:

- The working folder is the draft: the detail form, drag layout, extra CSS and a local editor all change it, and the preview updates at once; only "Apply to OBS" saves it as the snapshot OBS reads.
- Each template keeps its last 10 applies, and one press restores any of them; while the draft has changes, the version OBS is using can be restored too. Assets in the working folder can be changed and deleted; that affects only the draft. An asset that a variable or a layer is using cannot be deleted until it is replaced.
- On apply, assets are saved into the template's asset store by content hash (identical content is stored once and never rewritten), and the snapshot and history versions record only which hash each file name maps to; so overwriting an image of the same name locally does not change OBS before an apply, and a restore brings back the assets of that time.
- HTML and CSS in a snapshot may refer to the template's own assets only by relative paths. Apply checks the resource references: a reference to `/templates/draft/` is an error and blocks the apply, so OBS never reads a draft file changed later.
- A file in the asset store is removed automatically once neither the applied snapshot nor any kept version uses it.
- Backups (`backup.rs` packs all of `templates/`): drafts, history and the asset store go into `.stbackup` as usual, with no exception, so a restore does not lose versions; assets are stored once per hash, so the size does not multiply with the number of versions.
- A draft with errors (missing binding markers, undeclared parts, blocked content) cannot be applied; the errors list the file name, line and column. It cannot be applied either when its extra CSS is too large or a text layer reaches outside the canvas.
- Display text and the chat event switches are feature settings, not part of the draft: they take effect once saved, are not part of template versions, and restoring a template version does not change them.

## 11. Preview

The existing rules stay: a `sandbox="allow-scripts"` iframe, `?preview`, and messages accepted only from the same-origin parent window. The editor's preview reads the working folder's (draft's) route. The previews in the template list and on the "Card style" page read the snapshot, the same as OBS shows once it is the default; a row whose draft is not applied yet is marked "Has unapplied changes", or with the reason it cannot be applied ("File error", "Extra CSS too large", "Text outside the canvas"). A template with no version is not drawn: the preview says there is no version OBS can show yet. Variable values and unsaved drag positions are sent in with `postMessage`, and the preview page uses the same cleaning pipeline. The sample data can be switched (for example chat with 3 or 20 messages, long names, emotes, roles and events; one set per alert kind; a poll running or ended). The preview uses the display text currently in the feature settings.

The reference image stays in the admin window: PNG, JPG, GIF or WebP up to 20 MB, read into a `data:` URL (the `/admin` CSP's `img-src` already allows `data:`, so no `blob:` is needed) and laid behind the preview iframe, which stays transparent. The image is never sent into the iframe, uploaded to the Host or saved in the template folder, and never reaches OBS or backups; it is gone when the editor closes.

The `frame-src` of the `/admin` CSP lists only `/overlay/chat/`, `/overlay/alerts/` and `/overlay/checkin/` today (`PageCsp` in the Host's `crates/host/src/lib.rs`, Vite's `apps/web/dev-server.ts`, tested in `dev-server.test.ts`). When an overlay gets a preview, both places and the test add its path together.

### Click and drag messages

- In `?preview&edit` mode, our own overlay code (not the template) handles clicks, dragging, resize handles and alignment guides on the preview page.
- Each time the preview loads (opening the editor, switching templates, reloading), the admin window creates a new preview session ID and sends it into the preview with `postMessage`.
- It sends back only `{ session, part }` or `{ session, layer }` (a click), or those plus `x, y, w, h` (a drag, relative to the frame).
- When the clicked element is inside an event line or alert that carries `data-kind`, the click message also carries `kind`, which the admin window uses to choose whose text the property panel shows. Double-clicking a title sends `{ session, action: "edit-text", part, kind }`, and the admin window opens the display text dialog. `kind` must be a kind the feature knows; for `edit-text`, `part` accepts only a part with display text (the alert `title`, the chat `event-title`) or `title-name`; otherwise the whole message is ignored.
- Resizing text still sends `w, h`: for a part that declares `size`, the admin window converts the change in width into a new value for that variable in proportion, clamps it to the variable's range and saves it like any variable; a text layer's handle changes only its box width, and its font size is set in the property panel.
- The admin window accepts only messages where `event.source === iframe.contentWindow` and `session` equals the current session ID; the same iframe keeps its `contentWindow` across navigations, so the session ID is what stops delayed messages from an old page. It treats their content as untrusted: `part` must be declared in `parts` or be a runtime part the Toolkit declares for the current kind (`title-name`), `layer` must be an existing custom layer, and the target must allow the action; numbers must be finite, and the rectangle made of the position and size must lie entirely within the frame, otherwise the whole message is ignored; HTML and selector strings are never accepted. The preview's drag code keeps positions within the frame itself first; the Host applies the same validation when it saves structured positions.
- The Host generates `layout.css` from `layout.json` (see "Advanced style" in section 5), and layer positions are stored in `layers`; the API that saves `layout.json` accepts only structured data, never a selector or any CSS text. Extra CSS goes through its own API, which accepts a whole stylesheet (at most 64 KB) that takes effect only in the overlay page and the preview iframe, never in the admin window.

No new dependencies; dragging uses native Pointer Events.

## 12. Stages and verification

The screens are settled in the prototype first, then split into issues (label `phase-10`). Each stage is one sub-issue and one commit:

1. Prototype: the template library (copy, new template), the editor (template switch, the "⋯" menu, layer list, canvas click plus drag, property panel on the right with "Whole template", advanced style, role styles, chat event lines, the display text dialog, custom layers, assets, extra CSS, open folder, undo/redo, dark/light background), the draft/apply bar, the error list, version restore, import and export; "Display text" in the alerts settings and "Events" in the chat settings.
2. Host: the module, folder format, shared checks and routes; defaults, `?template=<id>`, template tracking on `/ws/overlay` and the OBS source URL comparison (two sub-issues).
3. The shared overlay runtime; chat, alerts and check-in switch to it and get `data-part` and part declarations.
4. Click a part to adjust its details: part selection and the variable form, effects, advanced style, extra CSS; copy, new template, save as new template, rename; draft/apply/restore/discard, undo/redo, asset upload and the deletion rules; the open-folder IPC command and live reload of working folders; the check-in card's look moves into variables (six sub-issues).
5. Drag layout and custom layers: dragging, resizing, aligning and resetting on the canvas, writing `layout.css`; "+ Image" and "+ Text" layers and the layer list (two sub-issues).
6. Roles, events and display text: role and state attributes on chat messages, event lines and their switches; role styles (`variants`); display text and its dialog for alerts and chat (three sub-issues). Custom roles use the viewer feature (done).
7. Zip import and export, replacing animation pack uploads.
8. The other overlays move to templates one by one: song requests, counters, leaderboards, polls, the break card, the marathon timer, credits, warnings; each gets its contract and parts, its current look as the built-in `default`, sample data, and its `frame-src`. Once all of them are templates, the "Overlay appearance" page is removed; until then it affects only the overlays not yet on templates.

Once stage 3 is done, each overlay's own contract, templates and rendering in stage 8 can run in parallel groups; changes to shared files such as `lib.rs`, `dev-server.ts` and `dev-server.test.ts` are made in sequence on one branch. Whether stages 4 to 6 conflict with stage 8 depends on the files they actually change.

Later (when there is a need): full variants, see "Roles and events in chat" in section 3.

What to verify:

- The preview iframe calling `invoke` is refused; undeclared `part` values, non-finite numbers and values outside the frame sent by the preview are ignored.
- A variable value with `;`, `}`, `)`, quotes or a file name that does not exist is not written into CSS, and `default` is used.
- A `template.html` with `script`, `on*` or `javascript:` cannot be applied, and the error names the file, line and column; SVG and files outside the allowlist are refused on upload and import.
- "Open template folder" with something other than a UUID, or a template that does not exist, is refused and opens no path.
- Changing the draft does not affect OBS; after apply OBS shows the new template; after a restore OBS shows that version.
- `?template=<id>` pointing at a deleted template uses the default; before deleting, the scenes that use it are listed.
- After an apply, overwriting an image of the same name locally leaves OBS unchanged until the next apply; restoring an old version brings back the image of that time.
- After a backup restore, the templates, drafts, the 10-version history, the asset store and `vars.json` are all there.
- A layer whose image file name does not exist or is outside the allowlist, whose text is over the limit, or beyond the 20-layer limit is not drawn and is listed in the errors; HTML in a text layer's content shows as plain text.
- Advanced style numbers out of range are clamped back into range, and colors other than `#rrggbb` and choices not in the list are dropped; a `layout.json` carrying CSS text or a selector is rejected.
- Copy and save as new template take the draft (hidden parts included), layers and assets along, and the original template does not change; changing the copy does not affect the original.
- A message from the preview whose `event.source` is not the current preview iframe, or whose `session` is not the current session (including an old page from before switching templates), is ignored; a drag or resize sent for a part that cannot move or resize is ignored.
- A snapshot whose HTML or CSS refers to `/templates/draft/` cannot be applied.
- A template that was created, copied or imported can be set as the default without applying it first; one that cannot be applied (broken files, extra CSS that is too large, text outside the canvas) and has no version yet cannot.
- While a draft is changed but not applied, the preview in the template list stays the same; it changes after an apply.
- An asset a variable or layer is using cannot be deleted; deleting an asset affects only the draft, and the applied snapshot and history versions still show it.
- While the focus is in a text box, the editor does not take `Ctrl+Z`; a version restore and a discard can both be undone.
- A `layout.css` from an imported zip or edited locally is not used; after save and apply, `layout.css` matches `layout.json`.
- An `image` field accepts only images and a `font` field only fonts; putting a font file in an image field (or the reverse) is rejected.
- HTML in viewer names, role names, redemption text, subscription messages and display text is shown only as text; a display text field that does not exist is shown as typed, and text over 100 characters is rejected.
- A `variants` key not in the list, `vars` outside the phase-one list, or an `icon` file name that is invalid or missing is dropped; a message with several roles stacks them in priority order.
- Changing display text does not change the draft, adds no undo step and does not trigger the automatic copy of a built-in template, and OBS switches at once; changing or importing a template does not change display text or event switches.
- Chat events are hidden by default and appear in the OBS chat only once switched on in the chat settings; `chat.removed` does not remove event lines.
- However specific the selectors in a template's `style.css`, advanced styles and role styles in `layout.css` still apply.
- A template that declares a `title-name` part is an error; a `template.html` without `title-name` is not reported as missing.
- A custom role ID with quotes, backslashes, spaces or control characters does not go into `data-roles` and produces no CSS rule.
- A `kind` from the preview that is not a known kind, or an `edit-text` whose `part` has no display text, is ignored.
- `!important` in a template's `style.css`, or a `style` attribute on a part element, is reported as an error.
- A role style that sets only the opacity still applies; a higher role overrides only the fields it sets.
- Switching an event's "Show in OBS" in the editor also switches it in the chat settings, and the other way round; it is not marked as a draft change.

## 13. Decided (2026-12-06)

- Editing: both clicking parts to adjust details and drag layout, with named parts via `data-part`; code editing becomes "Open template folder" plus "Extra CSS".
- Scope: chat, the check-in card, alerts and the other overlays that show something; background music shows nothing and is out of scope.
- Sharing: zip export and import.
- Entry: each feature page keeps its own "Templates" section, and all of them open the same editor.
- A different template per scene (`?template=<id>`).
- Check-in card: the look (colors, images, animation) moves into the template; the content (title, description, slots per row, repeated check-ins) stays in the check-in settings.
- Schedule: [scope.md](../scope.md) gets phase 10, run early; the labels of phases 0–9 are not renumbered.
- Nothing has been released, so there is no migration from the old formats; the new format simply replaces them.
- This document lives in `docs/design/` because it spans modules and changes the security rules for templates.
- Layer-based editing (2026-12-07): a layer list on the left (core parts plus custom image and text layers), a property panel on the right that shows only the selected thing, and "Whole template" when nothing is selected; component canvases have no frame position, and only full-screen canvases drag the frame; text is never sized with CSS `scale`; every kind of overlay can upload images and fonts; the editor can switch templates; the "Overlay appearance" page retires with phase 10. The security rules do not change.
- Copying and fine control (2026-12-07): template cards can be copied, the library can create a new template (from a built-in template or blank), and the editor can save as a new template and rename; every part and layer has structured "Advanced style" fields, stored in `layout.json`, which the Host validates and turns into `layout.css`. People who write CSS use the extra CSS, with no separate per-part CSS, to avoid a second set of CSS validation and override order. The editor also has undo/redo, discarding unapplied changes, deleting assets and a dark/light preview background.
- Roles, events and display text (2026-12-07): the OBS chat can show follows, subscriptions, raids and channel point redemptions, each switched on separately, with the switches and text in the chat settings; Bits count as chat messages. Messages carry role and state attributes. Role styles come in two phases: in phase one each role changes only its name color, text color, background, background opacity and icon, and a message with several roles stacks them. The alert titles and chat event lines are content, stored in each feature's settings and not in templates; the editor changes them through a dialog that takes effect once saved and is not part of the draft. The check-in title's `#觀眾#` syntax will be unified to `{觀眾}` in a separate issue.
