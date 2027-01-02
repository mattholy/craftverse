import { expect, test, vi } from 'vitest'
import { guestIcons } from './guestIcons'
import { decode, icon } from '../defaultTiles'

vi.mock('../defaultTiles', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../defaultTiles')>()),
  loadDefaultPack: async () => ({
    items: {
      'isle:item:kiln': 'isle:block/kiln',
      'isle:item:clay': 'isle:block/clay',
      'isle:item:twig': 'sprite',
    },
    blocks: {
      'isle:block:kiln': [{ png: 'wall' }, { png: 'top' }, { png: 'bottom' }],
      'isle:block:clay': [{ png: 'clay' }, { png: 'clay' }, { png: 'clay' }],
    },
    oriented: ['true', 'false'].map((lit) => ({
      state: { id: 'isle:block:kiln', properties: { lit } },
      front: { png: lit === 'true' ? 'burning' : 'idle' },
    })),
  }),
  decode: vi.fn(async ({ png }: { png: string }) => ({ canvas: png })),
  icon: vi.fn((side, top, _preview, front) => [side, top, front].join('/')),
}))

test('guest inventory projects the inactive front and reuses shared faces from local assets', async () => {
  const icons = await guestIcons()
  expect(icons).toEqual({
    'isle:item:kiln': 'wall/top/idle',
    'isle:item:clay': 'clay/clay/',
    'isle:item:twig': 'url(data:image/png;base64,sprite)',
  })
  expect(await guestIcons()).toBe(icons)
  expect(decode).toHaveBeenCalledTimes(4)
  expect(icon).toHaveBeenCalledTimes(2)
})
