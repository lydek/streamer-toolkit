// Tells the page around a preview that the overlay's scripts did load: some browsers block what a sandboxed frame asks
// 127.0.0.1 for, and the frame then stays blank without an error (TemplatePicker.vue draws the template itself).
if (parent !== window) parent.postMessage({ type: 'overlay:ready' }, '*')

export {}
