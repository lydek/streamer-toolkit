// The two packs the prototype's faked import finds, in the form an imported zip would have: markup, CSS, settings and
// effects as plain data, no scripts. Their names are the pack author's words, so they are not in zh-TW.json.
import type { Pack } from './packs'

const CAT: Pack = {
  id: 'cat',
  name: '貓咪派對',
  looks: [
    {
      id: 'ears',
      name: '貓耳',
      for: 'avatar',
      vars: [
        { k: 'ear', type: 'color', label: '耳朵顏色', def: '#f472b6' },
        { k: 'inner', type: 'color', label: '內耳顏色', def: '#fde2f0' },
        { k: 'wiggle', type: 'toggle', label: '耳朵會動', def: true },
      ],
      html: { avatar: '<div class="ear left"></div><div class="ear right"></div><div class="rim"><div class="face"><slot></slot></div></div>' },
      css: `
.ear{position:absolute;top:-16%;width:44%;height:52%;background:var(--v-ear);clip-path:polygon(12% 0,100% 62%,40% 100%,0 100%);transform-origin:50% 100%;animation:wiggle 3s ease-in-out infinite}
.ear::after{content:'';position:absolute;inset:18% 26% 18% 12%;background:var(--v-inner);clip-path:inherit}
.left{left:0}
.right{right:0;scale:-1 1;animation-delay:.12s}
.rim{position:absolute;inset:0;padding:6%;border-radius:50%;background:var(--v-ear)}
.face{position:relative;width:100%;height:100%;overflow:hidden;border-radius:50%}
@keyframes wiggle{0%,80%,100%{rotate:0deg}86%{rotate:calc(-13deg*var(--v-wiggle))}92%{rotate:calc(7deg*var(--v-wiggle))}}`,
    },
    {
      id: 'paws',
      name: '肉球',
      for: 'stamps',
      vars: [{ k: 'number', type: 'toggle', label: '空格顯示數字', def: true }],
      html: {
        empty: '<div class="paw empty"><b></b><b></b><b></b><b></b><b></b></div><div class="number"><slot></slot></div>',
        stamp: '<div class="paw"><b></b><b></b><b></b><b></b><b></b></div>',
      },
      css: `
.paw{position:absolute;inset:4%;color:var(--stamp)}
.empty{color:inherit;opacity:.28}
b{position:absolute;width:23%;height:30%;border-radius:50%;background:currentColor}
b:nth-child(1){left:0;top:30%;rotate:-24deg}
b:nth-child(2){left:23%;top:4%;rotate:-8deg}
b:nth-child(3){right:23%;top:4%;rotate:8deg}
b:nth-child(4){right:0;top:30%;rotate:24deg}
b:nth-child(5){left:19%;top:44%;width:62%;height:52%;border-radius:50% 50% 44% 44%}
.number{position:absolute;inset:44% 0 4%;display:grid;place-items:center;opacity:var(--v-number)}`,
    },
  ],
  effects: [
    { id: 'hop', name: '貓跳', for: ['enter', 'stamp'], ms: 700, ease: 'ease-out', frames: [{ at: 0, y: -70, scale: 0.8, opacity: 0 }, { at: 45, y: 0, scale: 1.1 }, { at: 65, y: -18 }, { at: 82, y: 0, scale: 1.04 }, { at: 100 }] },
  ],
}

const SPACE: Pack = {
  id: 'space',
  name: '星空',
  looks: [
    {
      id: 'planet',
      name: '星環',
      for: 'avatar',
      vars: [
        { k: 'ring', type: 'color', label: '星環顏色', def: '#fde68a' },
        { k: 'tilt', type: 'range', label: '傾斜', min: -45, max: 45, unit: 'deg', def: -18 },
      ],
      html: { avatar: '<div class="ring"></div><div class="face"><slot></slot></div><div class="ring front"></div><div class="orbit"><i></i></div>' },
      css: `
.face{position:absolute;inset:6%;overflow:hidden;border-radius:50%}
.ring{position:absolute;inset:34% -20%;border:.13em solid var(--v-ring);border-radius:50%;rotate:var(--v-tilt)}
.front{clip-path:inset(50% -10% -10%)}
.orbit{position:absolute;inset:-4%;animation:turn 6s linear infinite}
.orbit i{position:absolute;top:0;left:50%;width:12%;height:12%;border-radius:50%;background:#fff;box-shadow:0 0 .3em #fff}
@keyframes turn{to{rotate:360deg}}`,
    },
    {
      id: 'crystal',
      name: '水晶',
      for: 'stamps',
      vars: [{ k: 'glow', type: 'range', label: '發光', min: 0, max: 100, unit: '%', def: 60 }],
      html: { empty: '<div class="gem empty"></div><div class="number"><slot></slot></div>', stamp: '<div class="glow"></div><div class="gem"><i></i></div>' },
      css: `
.gem{position:absolute;inset:2%;overflow:hidden;background:linear-gradient(150deg,#fff,var(--stamp) 42%,color-mix(in srgb,var(--stamp) 55%,#000));clip-path:polygon(50% 0,94% 25%,94% 75%,50% 100%,6% 75%,6% 25%)}
.empty{background:currentColor;opacity:.22}
.glow{position:absolute;inset:0;border-radius:50%;background:var(--stamp);filter:blur(.35em);opacity:var(--v-glow)}
.gem i{position:absolute;inset:0;background:linear-gradient(115deg,transparent 42%,#fffc 50%,transparent 58%);translate:-100%;animation:shine 3.2s ease-in-out infinite}
.number{position:absolute;inset:0;display:grid;place-items:center}
@keyframes shine{0%,55%{translate:-100%}90%,100%{translate:100%}}`,
    },
  ],
  effects: [
    { id: 'warp', name: '躍遷', for: ['enter', 'leave'], ms: 600, ease: 'ease-out', frames: [{ at: 0, scale: 0.2, blur: 10, brightness: 2.5, opacity: 0 }, { at: 70, scale: 1.05, brightness: 1.3 }, { at: 100 }] },
  ],
}

export const SAMPLE_PACKS = [CAT, SPACE]
