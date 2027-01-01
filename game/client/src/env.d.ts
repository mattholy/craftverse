declare module 'virtual:cv-games' {
  type Profile = import('./games').Profile
  export const profiles: Record<string, Omit<Profile, 'packages'> & { packages: string[] }>
  export const loaders: Record<string, () => Promise<Profile['packages'][number]>>
}
declare const __SHA__: string
declare const __DIRTY__: boolean
declare const __RENDER_PROBE__: boolean
declare const __DEFAULT_PACK__: ReturnType<typeof import('../default-tiles').defaultPackInfo>
declare const __BUILD__: string
declare module '*/generated/engine.js' {
  export function load(signal: AbortSignal): Promise<string>
}
declare module '*/generated/gpu.js' {
  export default function init(options: {
    module_or_path: string | ArrayBuffer
  }): Promise<{ memory: WebAssembly.Memory }>
  export interface Bloom {
    free(): void
  }
  export function workload(): Uint32Array
  export class Garden {
    edit(): void
    receipt(): string
    remesh(): number
    free(): void
  }
  export function open_garden(canvas: HTMLCanvasElement): Promise<Scene>
  export class Island {
    static spawn(seed: bigint): Island
    illuminate(lit: boolean): void
    free(): void
  }
  export class Play {
    admit(world: string, key: string, session: string, saved: string, build: boolean): boolean
    set_member_build(key: string, session: string, build: boolean): boolean
    patch_for(key: string, id: string): string | undefined
    order(key: string, id: string, data: string): string
    last_order(key: string, session: string): number | undefined
    party_tick(advance: boolean): boolean
    drive(key: string, id: string, data: string): boolean
    pose_for(key: string, id: string, localYaw: number): string | undefined
    party_records(): string
    depart(key: string, session: string): void
    static network_catalog(selection: string): Uint8Array | undefined
    static open(seed: bigint, creative: boolean, selection: string): Play | undefined
    epoch(): number
    command(epoch: number, action: string): string
    package_lock(): string
    instance(): string
    recipe(): string
    legacy_recipe(): string | undefined
    upgrade_region(data: string): string | undefined
    transfer_realm(
      source: string,
      target: string,
      lock: string,
      bytes: Uint8Array,
    ): Uint8Array | undefined
    check_realm(world: string, lock: string, bytes: Uint8Array): boolean
    items(): string
    restore_items(data: string): boolean
    portable_storage(): boolean
    kiln_progress(): number
    inventory_view(): string
    inventory_action(data: string): boolean
    player(): string
    region(key: string): string | undefined
    take_regions(): string[]
    restore_player(data: string): boolean
    inspect_region(key: string, data: string): boolean
    shared_simulation(data: string): string | undefined
    restore_region(key: string, data: string): boolean
    stream(): boolean
    set_distance(radius: number): boolean
    set_budget(kib: number): boolean
    distance_stats(): Uint32Array
    pressure(): Uint32Array
    close(): Uint32Array
    directory(): string
    colors(): Uint32Array
    item_tiles(): Uint16Array
    eye(): Float32Array
    target(yaw: number, pitch: number): Float32Array
    bind_actor(id: string): boolean
    start_night(): boolean
    bind_world(id: string): boolean
    request_edit(yaw: number, pitch: number, place: boolean, item: string): string | undefined
    commit_edit(event: string): string
    walking_surface(): boolean
    flying(): boolean
    step_input(yaw: number, right: number, forward: number, input: number): boolean
    step(
      yaw: number,
      right: number,
      forward: number,
      rise: boolean,
      descend: boolean,
      toggle: boolean,
    ): boolean
    free(): void
  }
  export interface Scene {
    avatar(faces: Float32Array, rgba: Uint8Array): void
    perspective(view: number): void
    emote(index: number): void
    probe(path: number): void
    play_sky(rgba: Uint8Array): boolean
    play_tiles(host: Play, ids: string, rgba: Uint8Array): number
    first_person(
      w: number,
      h: number,
      world: Play,
      selection: Float32Array,
      yaw: number,
      pitch: number,
    ): Uint32Array
    valley(radius: number, lod: boolean): Uint32Array
    capture(width: number, height: number, frame: number): void
    mesh_bytes(): number
    prepare_effect(json: string): Promise<Bloom>
    set_effect(effect: Bloom): void
    clear_effect(): void
    on_lost(notify: (detail: string) => void): void
    upload(world: Island): void
    shade(garden: Garden, minute: number, cycle: boolean, ao: boolean): void
    draw(width: number, height: number, degrees: number): void
    dependencies(): string
    free(): void
  }
  export function open_play(canvas: HTMLCanvasElement): Promise<Scene>
  export function open_scene(canvas: HTMLCanvasElement): Promise<Scene>
  export class Materials {
    constructor()
    keys(): string
    missing(): string
    replacing(name: string, width: number, height: number, rgba: Uint8Array): Materials
    free(): void
  }
  export interface MaterialUpload {
    free(): void
  }
  export interface MaterialScene {
    on_lost(notify: (detail: string) => void): void
    prepare(world: Materials): Promise<MaterialUpload>
    commit(upload: MaterialUpload): void
    view(degrees: number, tilt: number, extent: number, x: number, y: number, z: number): void
    draw(width: number, height: number): void
    dependencies(): string
    free(): void
  }
  export function open_materials(
    canvas: HTMLCanvasElement,
    world: Materials,
  ): Promise<MaterialScene>
}

declare module 'virtual:cv-ui-schema' {
  export default function validate(input: unknown): boolean
}

declare module 'virtual:cv-theme-schema' {
  export default function validate(input: unknown): boolean
}

declare module 'virtual:cv-manifest-schema' {
  export default function validate(input: unknown): boolean
}
