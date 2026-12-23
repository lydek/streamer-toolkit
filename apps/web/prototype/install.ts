// Imported first by every entry: the fakes are in place before any app module is evaluated. So a page's fake.ts
// imports only ../../world, ../../contract and types, never app code (but for a pure app module that imports nothing
// itself: prototype.test.ts).
import { installFakes } from './fake'
import { type PageFake, register } from './world'

register(import.meta.glob<PageFake>('./pages/*/fake.ts', { eager: true }))
installFakes()
