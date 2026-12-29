// The few Node APIs the E2E tests use, declared here instead of adding @types/node, which would also let the app's
// own code use them unnoticed (it has its own tsconfig.json).
declare module 'node:crypto' {
  export function randomUUID(): string
}
declare module 'node:fs' {
  export function mkdirSync(path: string | URL, options?: { recursive?: boolean }): void
  export function readFileSync(path: string | URL, encoding: 'utf8'): string
  export function readdirSync(path: string | URL): string[]
  export function rmSync(path: string, options?: { recursive?: boolean; force?: boolean }): void
  export function writeFileSync(path: string | URL, data: string | Uint8Array): void
}
declare module 'node:os' {
  export function tmpdir(): string
}
declare module 'node:path' {
  export function join(...parts: string[]): string
  export function resolve(...parts: string[]): string
}
declare const process: { env: Record<string, string | undefined> }
interface Buffer extends Uint8Array<ArrayBuffer> {
  write(text: string, offset?: number): number
  writeUInt16LE(value: number, offset?: number): number
  writeUInt32LE(value: number, offset?: number): number
  toString(encoding?: 'utf8' | 'base64'): string
}
declare const Buffer: {
  from(text: string, encoding?: 'utf8' | 'base64'): Buffer
  from(bytes: number[]): Buffer
  alloc(size: number, fill?: number): Buffer
  concat(parts: Uint8Array[]): Buffer
}
