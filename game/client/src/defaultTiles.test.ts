import { describe, expect, it } from 'vitest'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, resolve } from 'node:path'
import { preparePack, previewPack, readPack } from '../default-tiles'
import sources from '../../content/resources/default/sources.json'

describe('local base resource pack', () => {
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
