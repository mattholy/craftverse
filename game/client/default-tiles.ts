import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import type { Connect, Plugin } from 'vite'
import { contentName } from './src/contentId.ts'

const resources = resolve(import.meta.dirname, '../content/resources')
type Rect = [number, number, number, number]
type Oriented = { side: string; top: string; front: string; litFront: string }
type Properties = Record<string, string>
type Sources = {
  stateFaces?: Record<string, Record<string, [string, string, string]>>
  blocks: Record<string, null | string | string[] | Oriented | { texture: string; uv: Rect[] }>
  items: Record<string, string>
  itemOverlays?: Record<string, { texture: string; tint: string }>
  gui: Record<string, string>
  celestial?: string[]
  clouds?: string
  tints?: Record<string, string>
}
function oriented(v: Sources['blocks'][string]): v is Oriented {
  return !!v && typeof v === 'object' && 'front' in v
}
function json(file: string) {
  return JSON.parse(readFileSync(file, 'utf8'))
}
function pathName(value: string) {
  if (!/^[a-z0-9_-]+(?:\/[a-z0-9_-]+)*$/.test(value)) throw new Error('Invalid resource: ' + value)
  return value
}
// Java model and texture files use namespaced resource paths. Keep those
// paths separate from block and item identities in the source mapping.
function resourcePath(id: string) {
  if (!id.startsWith('craftverse:')) throw new Error('Invalid namespace: ' + id)
  return pathName(id.slice('craftverse:'.length))
}
function local(id: string, type: 'block' | 'item') {
  const name = contentName(id, type, 'craftverse')
  if (!name) throw new Error('Invalid ' + type + ' ID: ' + id)
  return name
}
function write(file: string, data: string | Buffer) {
  if (existsSync(file) && readFileSync(file).equals(Buffer.from(data))) return
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(file, data)
}
const stateModel = (base: string, key: string) =>
  base + '_' + pathName(key.replaceAll('=', '_').replaceAll(',', '_'))
const guiPath = (name: string) =>
  /^(gui|item|misc|entity)\//.test(name) ? name : 'gui/sprites/' + name
const sha = (data: Buffer) => createHash('sha256').update(data).digest('hex')

// Only this local preparation step knows about the source pack. Never decode or encode PNGs here.
export function preparePack(root = resources, missingOnly = false) {
  const pack = resolve(root, 'default')
  const source = resolve(root, '.mc/assets/minecraft/textures')
  const target = resolve(pack, 'assets/craftverse')
  const spec: Sources = json(resolve(pack, 'sources.json'))
  const items: { id: string; places?: { id: string } }[] = json(
    resolve(root, '../data/workshop.json'),
  ).items
  const blocks = readdirSync(resolve(root, '../data/blocks')).filter((f) => f.endsWith('.json'))
  if (
    blocks.length !== Object.keys(spec.blocks).length ||
    blocks.some((f) => !Object.hasOwn(spec.blocks, 'craftverse:block:' + f.slice(0, -5)))
  )
    throw new Error('Block mapping mismatch')
  let images = 0,
    metadata = 0
  const files = new Map<string, Buffer>()
  function texture(from: string, to: string) {
    const input = resolve(source, pathName(from) + '.png')
    const output = resolve(target, 'textures', pathName(to) + '.png')
    const png = readFileSync(input)
    if (png.length < 33 || png.readUInt32BE(0) !== 0x89504e47)
      throw new Error('Invalid PNG: ' + input)
    files.set(output, png)
    images++
    if (existsSync(input + '.mcmeta')) {
      files.set(output + '.mcmeta', readFileSync(input + '.mcmeta'))
      metadata++
    }
    return 'craftverse:' + to
  }
  const upgrades = new Set<string>()
  const encode = (data: unknown) => Buffer.from(JSON.stringify(data, null, 2) + '\n')
  function model(file: string, data: unknown, previous: unknown[] = []) {
    const path = resolve(target, file + '.json')
    files.set(path, encode(data))
    // Only refresh an exact match for old generated metadata. Never replace
    // edited models or textures when bootstrapping an existing preview.
    if (
      missingOnly &&
      existsSync(path) &&
      previous.some((v) => readFileSync(path).equals(encode(v)))
    )
      upgrades.add(path)
  }
  for (const [id, value] of Object.entries(spec.blocks)) {
    const name = local(id, 'block')
    const base = 'block/' + name
    const ref = 'craftverse:' + base
    if (value === null) {
      model('blockstates/' + name, { variants: {} })
      continue
    }
    const def = json(resolve(root, '../data/blocks', name + '.json')).definition
    const shape = def?.model ?? 'cube'
    const variants = Object.fromEntries(
      (def?.states ?? [{ properties: {} }]).map(
        ({ properties }: { properties: Record<string, string> }) => [
          Object.entries(properties)
            .map(([k, v]) => k + '=' + v)
            .join(','),
          { model: ref },
        ],
      ),
    )
    if (oriented(value)) {
      const states = Object.fromEntries(
        def.states.map(({ properties }: { properties: Properties }) => {
          const y = ['north', 'east', 'south', 'west'].indexOf(properties.facing!) * 90
          if (y < 0 || !['true', 'false'].includes(properties.lit!))
            throw new Error('Invalid orientation: ' + id)
          return [
            Object.entries(properties)
              .map(([k, v]) => k + '=' + v)
              .join(','),
            {
              model: properties.lit === 'true' ? ref + '_on' : ref,
              y,
            },
          ]
        }),
      )
      model('blockstates/' + name, { variants: states }, [
        { variants },
        { variants: { '': { model: ref } } },
      ])
      const parent = 'minecraft:block/orientable'
      const side = texture('block/' + value.side, base + '_wall')
      const top = texture('block/' + value.top, base + '_top')
      const front = texture('block/' + value.front, base + '_front')
      const on = texture('block/' + value.litFront, base + '_front_on')
      model('models/' + base, { parent, textures: { side, top, front } }, [
        {
          parent: 'minecraft:block/cube_bottom_top',
          textures: { side: ref + '_side', top: ref + '_top', bottom: ref + '_bottom' },
        },
      ])
      model('models/' + base + '_on', { parent, textures: { side, top, front: on } })
      continue
    }
    const door = shape === 'door' || shape === 'signal_door'
    // Upgrade only byte-identical metadata for the former fixed panels.
    const oldVariants = door
      ? [
          ['north', 'east', 'south', 'west'].map((v) => 'facing=' + v),
          ['lower', 'upper'].flatMap((h) =>
            ['false', 'true'].map((v) => 'half=' + h + ',open=' + v),
          ),
        ].map((keys) => ({
          variants: Object.fromEntries(keys.map((key) => [key, { model: ref }])),
        }))
      : []
    const overrides = spec.stateFaces?.[id]
    if (overrides) {
      // Accept only the unmodified state tables from earlier generated cube models.
      for (const keys of [
        [''],
        ['up', 'north', 'east', 'south', 'west', 'down'].map((v) => 'facing=' + v),
        Object.keys(variants),
      ]) {
        oldVariants.push({ variants: Object.fromEntries(keys.map((key) => [key, { model: ref }])) })
      }
      for (const [key, faces] of Object.entries(overrides)) {
        if (shape !== 'cube' || !Object.hasOwn(variants, key) || faces.length !== 3)
          throw new Error('Invalid cube state: ' + id + ' ' + key)
        const path = stateModel(base, key)
        const textures = Object.fromEntries(
          ['side', 'top', 'bottom'].map((face, i) => [
            face,
            texture('block/' + faces[i], path + '_' + face),
          ]),
        )
        model('models/' + path, { parent: 'minecraft:block/cube_bottom_top', textures })
        variants[key] = { model: 'craftverse:' + path }
      }
    }
    model('blockstates/' + name, { variants }, oldVariants)
    const parent = shape === 'cube' ? undefined : 'craftverse:block/' + shape
    const elements = def?.elements?.map((p: number[]) => ({ from: p.slice(0, 3), to: p.slice(3) }))
    if (Array.isArray(value)) {
      if (value.length !== 3) throw new Error('Invalid faces: ' + id)
      const textures = Object.fromEntries(
        ['side', 'top', 'bottom'].map((face, i) => [
          face,
          texture('block/' + value[i], base + '_' + face),
        ]),
      )
      const panel = [{ from: [0, 0, 0], to: [16, 16, 3] }]
      model(
        'models/' + base,
        {
          parent: parent ?? 'minecraft:block/cube_bottom_top',
          textures,
          elements,
        },
        door
          ? [
              { parent: 'craftverse:block/elements', textures, elements: panel },
              { parent: 'craftverse:block/elements', elements: panel, textures: { all: ref } },
            ]
          : [],
      )
    } else {
      const atlas = typeof value !== 'string'
      const all = texture(atlas ? value.texture : 'block/' + value, base)
      model('models/' + base, {
        parent: parent ?? 'minecraft:block/cube_all',
        elements,
        textures: { all },
        craftverse_uv: atlas ? value.uv : undefined,
      })
    }
  }
  for (const { id, places } of items) {
    const name = local(id, 'item')
    const sprite = spec.items[id]
    const base = 'item/' + name
    model('items/' + name, { model: { type: 'minecraft:model', model: 'craftverse:' + base } })
    if (sprite) {
      const parent = 'minecraft:item/generated'
      const layer0 = texture(sprite, base)
      const overlay = spec.itemOverlays?.[id]
      const layer1 = overlay && texture(overlay.texture, base + '_overlay')
      const previous: unknown[] = []
      if (places) previous.push({ parent: 'craftverse:block/' + local(places.id, 'block') })
      if (overlay) previous.push({ parent, textures: { layer0 } })
      model('models/' + base, { parent, textures: { layer0, layer1 } }, previous)
    } else {
      if (!places || !spec.blocks[places.id]) throw new Error('Missing item: ' + id)
      model('models/' + base, { parent: 'craftverse:block/' + local(places.id, 'block') })
    }
  }
  if (spec.clouds) texture(spec.clouds, spec.clouds)
  for (const path of spec.celestial ?? []) texture(path, path)
  for (const [key, sprite] of Object.entries(spec.gui)) {
    const path = pathName(guiPath(sprite))
    // Earlier packs may lack individual workstation sheets or progress sprites.
    if (key.startsWith('panel_') && !existsSync(resolve(source, path + '.png'))) continue
    texture(path, path)
  }
  for (const [path, bytes] of files) {
    if (missingOnly && existsSync(path) && !upgrades.has(path)) continue
    write(path, bytes)
    if (sha(readFileSync(path)) !== sha(bytes))
      throw new Error('Resource verification failed: ' + path)
  }
  return {
    blocks: blocks.length,
    items: items.length,
    gui: Object.keys(spec.gui).length,
    images,
    metadata,
  }
}

if (import.meta.main) console.log(JSON.stringify(preparePack()))

// Resolve the subset of Java resource models understood by the current three-face renderer.
export function readPack(root = resources) {
  const pack = resolve(root, 'default')
  const assets = resolve(pack, 'assets/craftverse')
  if (!existsSync(assets)) return
  if (!json(resolve(pack, 'pack.mcmeta')).pack) throw new Error('Invalid pack.mcmeta')
  const spec: Sources = json(resolve(pack, 'sources.json'))
  const model = (ref: string) => json(resolve(assets, 'models', resourcePath(ref) + '.json'))
  const png = (path: string) =>
    readFileSync(resolve(assets, 'textures', pathName(path) + '.png')).toString('base64')
  const stateFaces: { state: { id: string; properties: Properties }; faces: { png: string }[] }[] =
    []
  const oriented: {
    state: { id: string; properties: Properties }
    rotation: number
    front: { png: string }
  }[] = []
  const blocks = Object.fromEntries(
    Object.keys(spec.blocks)
      .filter((id) => spec.blocks[id] !== null)
      .map((id) => {
        const state = json(resolve(assets, 'blockstates', local(id, 'block') + '.json'))
        const { textures: t, craftverse_uv: uv } = model(
          state.variants[Object.keys(state.variants)[0]!].model,
        )
        if (t.front) {
          for (const [key, variant] of Object.entries(
            state.variants as Record<string, { model: string; y?: number }>,
          )) {
            const front = model(variant.model).textures.front
            const properties = Object.fromEntries(key.split(',').map((pair) => pair.split('=')))
            oriented.push({
              state: { id, properties },
              rotation: variant.y ?? 0,
              front: { png: png(resourcePath(front)) },
            })
          }
        }
        for (const key of Object.keys(spec.stateFaces?.[id] ?? {})) {
          const variant = state.variants[key]
          if (!variant) continue
          const { side, top, bottom } = model(variant.model).textures
          stateFaces.push({
            state: {
              id,
              properties: Object.fromEntries(key.split(',').map((pair) => pair.split('='))),
            },
            faces: [side, top, bottom].map((ref) => ({ png: png(resourcePath(ref)) })),
          })
        }
        const faces: string[] = t.all ? [t.all, t.all, t.all] : [t.side, t.top, t.bottom ?? t.top]
        const source = spec.blocks[id]
        return [
          id,
          faces.map((ref, i) => {
            const name = Array.isArray(source) ? source[i] : source
            const tint = typeof name === 'string' ? spec.tints?.[name] : undefined
            return { png: png(resourcePath(ref)), uv: uv?.[i], tint }
          }),
        ]
      }),
  )
  const items: Record<string, string> = {}
  const itemOverlays: Record<string, { png: string; tint: string }> = {}
  const catalog: { id: string }[] = json(resolve(root, '../data/workshop.json')).items
  for (const { id } of catalog) {
    const file = local(id, 'item') + '.json'
    const ref = json(resolve(assets, 'items', file)).model.model
    const item = model(ref)
    items[id] = item.textures ? png(resourcePath(item.textures.layer0)) : item.parent
    const overlay = spec.itemOverlays?.[id]
    if (overlay && item.textures?.layer1)
      itemOverlays[id] = { png: png(resourcePath(item.textures.layer1)), tint: overlay.tint }
  }
  const gui: Record<string, string> = {}
  for (const [key, sprite] of Object.entries(spec.gui)) {
    const path = pathName(guiPath(sprite))
    if (key.startsWith('panel_') && !existsSync(resolve(assets, 'textures', path + '.png')))
      continue
    gui[key] = png(path)
  }
  return {
    blocks,
    stateFaces,
    oriented,
    items,
    itemOverlays,
    gui,
    celestial: spec.celestial?.map(png),
    clouds: spec.clouds && png(spec.clouds),
  }
}

// Only the checked-in mapping and pack description belong in static builds.
export function defaultPackInfo() {
  const pack = resolve(resources, 'default')
  const { description, min_format } = json(resolve(pack, 'pack.mcmeta')).pack
  const spec: Sources = json(resolve(pack, 'sources.json'))
  return {
    name: description,
    format: min_format.join('.'),
    blocks: Object.values(spec.blocks).filter((v) => v !== null).length,
    items: Object.keys(spec.items).length,
    gui: Object.keys(spec.gui).length,
  }
}

export function previewPack(root = resources) {
  // Bootstrap once. Restarting the server must not overwrite local edits to the base pack.
  const source = resolve(root, '.mc/assets/minecraft/textures')
  if (existsSync(source)) {
    const spec: Sources = json(resolve(root, 'default/sources.json'))
    const target = resolve(root, 'default/assets/craftverse')
    const missingBlock = Object.entries(spec.blocks).some(([id, value]) => {
      const name = local(id, 'block')
      return (
        !existsSync(resolve(target, 'blockstates', name + '.json')) ||
        Object.keys(spec.stateFaces?.[id] ?? {}).some((key) => {
          const path = stateModel(name, key)
          return (
            !existsSync(resolve(target, 'models/block/' + path + '.json')) ||
            ['side', 'top', 'bottom'].some(
              (face) =>
                !existsSync(resolve(target, 'textures/block/' + path + '_' + face + '.png')),
            )
          )
        }) ||
        (Array.isArray(value) &&
          !existsSync(resolve(target, 'textures/block/' + name + '_top.png'))) ||
        (oriented(value) &&
          [
            'models/block/' + name + '_on.json',
            ...['wall', 'front', 'front_on', 'top'].map(
              (face) => 'textures/block/' + name + '_' + face + '.png',
            ),
          ].some((file) => !existsSync(resolve(target, file))))
      )
    })
    const catalog: { id: string }[] = json(resolve(root, '../data/workshop.json')).items
    const missingItem = catalog.some(({ id }) => {
      const name = local(id, 'item')
      return (
        !existsSync(resolve(target, 'items', name + '.json')) ||
        !existsSync(resolve(target, 'models/item', name + '.json')) ||
        (spec.items[id] && !existsSync(resolve(target, 'textures/item', name + '.png'))) ||
        (spec.itemOverlays?.[id] &&
          !existsSync(resolve(target, 'textures/item', name + '_overlay.png')))
      )
    })
    const missingGui = Object.entries(spec.gui).some(([key, sprite]) => {
      const image = pathName(guiPath(sprite)) + '.png'
      return (
        !existsSync(resolve(target, 'textures', image)) &&
        (!key.startsWith('panel_') || existsSync(resolve(source, image)))
      )
    })
    const missingSky = spec.celestial?.some(
      (path) => !existsSync(resolve(target, 'textures', pathName(path) + '.png')),
    )
    const missingClouds =
      spec.clouds && !existsSync(resolve(target, 'textures', pathName(spec.clouds) + '.png'))
    if (missingBlock || missingItem || missingGui || missingSky || missingClouds)
      preparePack(root, true)
  }
  return readPack(root)
}

export function defaultTiles(): Plugin {
  function serve(server: { middlewares: Connect.Server; config: { base: string } }) {
    if (process.env.CV_LOCAL_PACK === '0') return
    const data = JSON.stringify(previewPack() ?? null)
    server.middlewares.use(server.config.base + '__cv_local_pack.json', (req, res) => {
      res.setHeader('Cache-Control', 'no-store')
      res.setHeader('Cross-Origin-Resource-Policy', 'same-origin')
      if (
        !['127.0.0.1', '::1', '::ffff:127.0.0.1'].includes(req.socket.remoteAddress ?? '') ||
        !/^(localhost|127\.0\.0\.1|\[::1\])(:\d+)?$/.test(req.headers.host ?? '')
      ) {
        res.statusCode = 403
        res.end()
        return
      }
      res.setHeader('Content-Type', 'application/json')
      res.end(data)
    })
  }
  return { name: 'cv-local-pack', configureServer: serve, configurePreviewServer: serve }
}
