// Order matters: the fakes, then the prototype's routes, then the app's own entry, which mounts. Static imports only:
// with a top-level `await import` an iframe's `load` fires before the overlay listens, and the preview data is lost.
import './install'
import './routes'
import '../src/admin/main'
// After the app's own styles, so it wins over its scrollbar rule.
import './scrollbar.css'
import './controls.css'
import './many-switch'
import './look-switch'
