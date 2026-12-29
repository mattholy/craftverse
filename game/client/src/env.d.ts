declare const __SHA__: string
declare const __DIRTY__: boolean
declare const __BUILD__: string
declare module '*/generated/engine.js' {
  export function load(): Promise<string>
}
declare module '*/generated/gpu.js' {
  export default function init(options: { module_or_path: string }): Promise<unknown>
  export class Island {
    illuminate(lit: boolean): void
    free(): void
  }
  export interface Scene {
    on_lost(notify: (detail: string) => void): void
    upload(world: Island): void
    draw(width: number, height: number, degrees: number): void
    dependencies(): string
    free(): void
  }
  export function open_scene(canvas: HTMLCanvasElement): Promise<Scene>
}
