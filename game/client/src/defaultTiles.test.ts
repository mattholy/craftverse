import { describe, expect, it } from 'vitest'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, resolve } from 'node:path'
import { preparePack, previewPack, readPack } from '../default-tiles'
import sources from '../../content/resources/default/sources.json'

describe('local base resource pack', () => {
  it('upgrades generated cube models and keeps user-edited textures across relaunches', () => {
    const dir = mkdtempSync(resolve(tmpdir(), 'cv-facing-'))
    const root = resolve(dir, 'resources')
    const put = (path: string, data: unknown) => {
      const file = resolve(root, path)
      mkdirSync(dirname(file), { recursive: true })
      writeFileSync(file, Buffer.isBuffer(data) ? data : JSON.stringify(data))
    }
    try {
      const id = 'craftverse:block:kiln'
      put('default/pack.mcmeta', { pack: { description: 'test' } })
      const mapping = (value: unknown) =>
        put('default/sources.json', { blocks: { [id]: value }, items: {}, gui: {} })
      mapping(['dark', 'cap', 'cap'])
      put('../data/blocks/kiln.json', {})
      put('../data/workshop.json', { items: [] })
      const png = (n: number) => {
        const data = Buffer.alloc(34, n)
        data.writeUInt32BE(0x89504e47)
        return data
      }
      for (const [i, face] of ['dark', 'glow', 'wall', 'cap'].entries()) {
        put('.mc/assets/minecraft/textures/block/' + face + '.png', png(i))
      }
      preparePack(root)
      const generated = 'default/assets/craftverse/'
      put(generated + 'textures/block/kiln_top.png', png(4))
      const states = ['false', 'true'].flatMap((lit) =>
        ['north', 'east', 'south', 'west'].map((facing) => ({ properties: { facing, lit } })),
      )
      put('../data/blocks/kiln.json', { definition: { states } })
      mapping({ front: 'dark', litFront: 'glow', side: 'wall', top: 'cap' })
      const pack = previewPack(root)!
      expect(pack.blocks[id]!.map((face) => face.png)).toEqual(
        [2, 4, 4].map((i) => png(i).toString('base64')),
      )
      expect(pack.oriented).toEqual(
        states.map(({ properties }, i) => ({
          state: { id, properties },
          rotation: (i % 4) * 90,
          front: { png: png(i < 4 ? 0 : 1).toString('base64') },
        })),
      )
      put(generated + 'textures/block/kiln_front_on.png', png(5))
      rmSync(resolve(root, generated + 'models/block/kiln_on.json'))
      expect(previewPack(root)!.oriented[4]!.front.png).toEqual(png(5).toString('base64'))
      expect(readFileSync(resolve(root, '.mc/assets/minecraft/textures/block/glow.png'))).toEqual(
        png(1),
      )
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  it('resolves block, sprite and GUI IDs without changing source bytes', () => {
    const dir = mkdtempSync(resolve(tmpdir(), 'cv-pack-'))
    const root = resolve(dir, 'resources')
    const put = (path: string, data: unknown) => {
      const file = resolve(root, path)
      mkdirSync(dirname(file), { recursive: true })
      writeFileSync(file, Buffer.isBuffer(data) ? data : JSON.stringify(data))
    }
    try {
      expect(readPack(root)).toBeUndefined()
      const blocks = { 'craftverse:block:loam': ['wall', 'moss', 'soil'] }
      const pickaxe = 'craftverse:item:wooden_pickaxe'
      const items = { [pickaxe]: sources.items[pickaxe] }
      const gui = { button: 'widget/button' }
      put('default/pack.mcmeta', { pack: { description: 'test' } })
      put('default/sources.json', { blocks, items, gui })
      put('../data/blocks/loam.json', {})
      const catalog = [
        { id: pickaxe },
        { id: 'craftverse:item:grass', places: { id: 'craftverse:block:loam' } },
      ]
      put('../data/workshop.json', { items: catalog })
      const source = '.mc/assets/minecraft/textures/'
      const paths = [
        'block/wall',
        'block/moss',
        'block/soil',
        'item/wooden_pickaxe',
        'gui/sprites/widget/button',
      ]
      const images = paths.map((name, i) => {
        const png = Buffer.alloc(34, i)
        png.writeUInt32BE(0x89504e47)
        png.writeUInt32BE(16, 16)
        png.writeUInt32BE(16, 20)
        put(source + name + '.png', png)
        return png.toString('base64')
      })
      put(source + 'block/wall.png.mcmeta', { animation: { frametime: 3 } })
      expect(preparePack(root)).toEqual({ blocks: 1, items: 2, gui: 1, images: 5, metadata: 1 })
      const pack = readPack(root)!
      expect(pack.blocks['craftverse:block:loam']!.map(({ png }) => png)).toEqual(
        images.slice(0, 3),
      )
      expect(pack.items).toEqual({
        'craftverse:item:grass': 'craftverse:block/loam',
        [pickaxe]: images[3],
      })
      expect(pack.gui.button).toBe(images[4])
      const stateFaces = { 'craftverse:block:loam': { 'covered=true': ['soil', 'wall', 'moss'] } }
      const states = ['false', 'true'].map((covered) => ({ properties: { covered } }))
      put('../data/blocks/loam.json', { definition: { model: 'cube', states } })
      put('default/sources.json', { blocks, items, gui, stateFaces })
      const updated = previewPack(root)!
      expect(updated.blocks).toEqual(pack.blocks)
      expect(updated.stateFaces).toEqual([
        {
          state: { id: 'craftverse:block:loam', properties: { covered: 'true' } },
          faces: [2, 0, 1].map((i) => ({ png: images[i] })),
        },
      ])
      const itemOverlays = { [pickaxe]: { texture: 'block/moss', tint: '#1245ee' } }
      put('default/sources.json', { blocks, items, gui, itemOverlays })
      expect(previewPack(root)!.itemOverlays[pickaxe]).toEqual({ png: images[1], tint: '#1245ee' })
      // A new item may be the only change to an already edited local pack.
      const custom = 'default/assets/craftverse/textures/item/wooden_pickaxe.png'
      put(custom, Buffer.from(images[0]!, 'base64'))
      put('../data/workshop.json', {
        items: [...catalog, { id: 'craftverse:item:rod' }],
      })
      put('default/sources.json', {
        blocks,
        items: { ...items, 'craftverse:item:rod': 'item/rod' },
        gui,
      })
      put(source + 'item/rod.png', Buffer.from(images[1]!, 'base64'))
      const expected = {
        ...pack.items,
        [pickaxe]: images[0],
        'craftverse:item:rod': images[1],
      }
      expect(previewPack(root)!.items).toEqual(expected)
      for (const path of ['items/rod.json', 'models/item/rod.json', 'textures/item/rod.png']) {
        rmSync(resolve(root, 'default/assets/craftverse', path))
        expect(previewPack(root)!.items).toEqual(expected)
      }
      put('../data/workshop.json', { items: catalog })
      const panels = {
        ...gui,
        panel_storage: 'gui/container/generic_54',
        panel_progress: 'container/furnace/burn_progress',
        panel_flame: 'container/furnace/lit_progress',
      }
      put('default/sources.json', { blocks, items, gui: panels })
      const storage = 'gui/container/generic_54.png'
      const progress = 'gui/sprites/container/furnace/burn_progress.png'
      put(source + storage, Buffer.from(images[0]!, 'base64'))
      put(source + progress, Buffer.from(images[1]!, 'base64'))
      // Absent flame in the source pack and missing progress in a prepared pack.
      preparePack(root, true)
      expect(readPack(root)!.gui).toEqual({
        ...pack.gui,
        panel_storage: images[0],
        panel_progress: images[1],
      })
      rmSync(resolve(root, 'default/assets/craftverse/textures', progress))
      expect(readPack(root)!.gui).toEqual({ ...pack.gui, panel_storage: images[0] })
      expect(
        readFileSync(
          resolve(root, 'default/assets/craftverse/textures/block/loam_side.png.mcmeta'),
        ),
      ).toEqual(readFileSync(resolve(root, source + 'block/wall.png.mcmeta')))
      put('default/sources.json', { blocks, items, gui: { button: '../escape' } })
      expect(() => preparePack(root)).toThrow('Invalid resource')
      put('default/sources.json', { blocks, items: {}, gui })
      expect(() => preparePack(root)).toThrow('Missing item')
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
