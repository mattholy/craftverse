// The Mill valley palette. Draw at native resolution without any source bitmaps.
import { crc32, deflateSync } from 'node:zlib'
import { mkdirSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'

const root = resolve(
  import.meta.dirname,
  '../game/content/resources/default/assets/craftverse/textures/block',
)
mkdirSync(root, { recursive: true })
function word(n) {
  const bytes = Buffer.alloc(4)
  bytes.writeUInt32BE(n)
  return bytes
}
function chunk(name, data) {
  const bytes = Buffer.concat([Buffer.from(name), data])
  return Buffer.concat([word(data.length), bytes, word(crc32(bytes))])
}
function paint(name, base, pattern = () => {}, grain = 14) {
  let seed = crc32(name)
  function noise() {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
    return seed / 4294967296
  }
  const data = Buffer.alloc(16 * 49)
  function rect(x, y, w, h, color, shade = 0) {
    for (let j = y; j < y + h; j++)
      for (let i = x; i < x + w; i++) {
        const delta = shade + (noise() + noise() - 1) * grain * 1.7
        const p = ((j + 16) % 16) * 49 + 1 + ((i + 16) % 16) * 3
        for (let k = 0; k < 3; k++)
          data[p + k] = Math.max(0, Math.min(255, ((color >> (16 - 8 * k)) & 255) + delta))
      }
  }
  rect(0, 0, 16, 16, base)
  pattern(rect, noise, base)
  const header = Buffer.from([0, 0, 0, 16, 0, 0, 0, 16, 8, 2, 0, 0, 0])
  const png = Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(data)),
    chunk('IEND', Buffer.alloc(0)),
  ])
  writeFileSync(
    name === 'granite'
      ? resolve(import.meta.dirname, '../game/client/src/granite.png')
      : resolve(root, name + '.png'),
    png,
  )
}

function flecks(count, width, height, contrast) {
  return (r, n, base) => {
    for (let i = 0; i < count; i++)
      r(
        Math.floor(n() * 16),
        Math.floor(n() * 16),
        1 + Math.floor(width * n()),
        1 + Math.floor(height * n()),
        base,
        (n() - 0.5) * contrast,
      )
  }
}
for (const [name, color, w, h, contrast] of [
  ['stone', 0x85828a, 4, 2, 34],
  ['dirt', 0x885b40, 3, 2, 50],
  ['sand', 0xf6d592, 3, 1, 24],
  ['snow', 0xe7f6ff, 5, 2, 14],
  ['grass_block_top', 0x77ae44, 2, 2, 43],
  ['oak_leaves', 0x397438, 3, 3, 80],
  ['water_still', 0x398dd1, 6, 1, 49],
  ['ice', 0x90daf5, 3, 3, 55],
  ['lava_still', 0xff6818, 4, 3, 116],
  ['gravel', 0x968780, 2, 2, 72],
  ['clay', 0xaba8b6, 5, 1, 20],
  ['moss_block', 0x668b33, 3, 3, 55],
  ['calcite', 0xe4dcd6, 4, 3, 32],
  ['amethyst_block', 0x925ecd, 3, 3, 114],
  ['podzol_top', 0x97562e, 3, 1, 76],
  ['mycelium_top', 0x946d91, 2, 1, 68],
  ['netherrack', 0x903632, 3, 3, 65],
  ['soul_sand', 0x62483e, 2, 3, 46],
  ['end_stone', 0xdacf93, 3, 2, 35],
  ['red_sandstone', 0xc96b39, 6, 1, 46],
  ['red_sandstone_bottom', 0xad4c30, 3, 2, 40],
  ['red_sandstone_top', 0xe58b46, 3, 2, 30],
  ['basalt_side', 0x504959, 2, 7, 46],
  ['basalt_top', 0x625969, 3, 3, 40],
  ['deepslate', 0x423e50, 5, 2, 47],
  ['deepslate_top', 0x565269, 4, 3, 40],
  ['spruce_log', 0x71452c, 2, 8, 58],
  ['furnace_top', 0x655f63, 4, 2, 35],
  ['hopper_outside', 0x45485a, 6, 1, 26],
])
  paint(name, color, flecks(60, w, h, contrast))
for (const [name, color] of [
  ['grass_block', 0x78ac41],
  ['mycelium', 0x946d91],
  ['podzol', 0x97562e],
]) {
  paint(name + '_side', 0x885b40, (r, n, base) => {
    flecks(35, 3, 2, 54)(r, n, base)
    for (let i = 0; i < 16; i++) {
      const h = 3 + Math.floor(n() * 4)
      r(i, h, 1, 1, 0x593627)
      r(i, 0, 1, h, color)
      r(i, 0, 1, 2, color, 20)
    }
  })
}
function rings(r, _, base) {
  for (let i = 1; i < 8; i++) r(i, i, 16 - 2 * i, 16 - 2 * i, base, i % 2 ? 25 : -18)
}
paint('spruce_log_top', 0xac7746, rings)
paint('bricks', 0x6f4940, (r, n) => {
  for (let y = 0; y < 16; y += 4)
    for (let x = 0; x < 16; x += 8) {
      r(x + y, y, 7, 3, 0xc45639, n() * 30 - 15)
      r(x + y, y, 7, 1, 0xe07b52)
    }
})
for (const name of ['barrel_top', 'barrel_bottom', 'barrel_side', 'oak_door_bottom']) {
  paint(name, 0x613c2a, (r) => {
    for (let x = 0; x < 16; x += 4) {
      r(x, 0, 3, 16, 0xae703b)
      r(x, 0, 1, 16, 0xd69754)
    }
    for (const y of [2, 12]) {
      r(0, y, 16, 2, 0x49434a)
      r(0, y, 16, 1, 0x837b75)
      if (name !== 'barrel_side') for (const x of [1, 13]) r(x, y, 2, 2, 0xe3af60)
    }
    if (name === 'barrel_top') r(6, 6, 4, 4, 0x57392c)
    if (name === 'oak_door_bottom') r(11, 6, 3, 3, 0xf9be43)
  })
}
for (const on of [false, true])
  paint(on ? 'redstone_lamp_on' : 'redstone_lamp', 0x57302a, (r) => {
    for (let i = 1; i < 8; i++) {
      r(i, 8 - i, 16 - i * 2, i * 2, on ? 0xffb329 : 0x996040)
      if (i > 3) r(i, 8 - i, 16 - i * 2, i * 2, on ? 0xfffaba : 0x734231)
    }
  })
paint('hopper_top', 0x494958, (r) => {
  r(2, 2, 12, 12, 0x73717b)
  r(3, 3, 10, 10, 0x212431)
})
paint('furnace_front', 0x716b6f, (r) => {
  r(2, 2, 12, 4, 0x332e36)
  r(1, 8, 14, 7, 0xa29a91)
  r(2, 9, 12, 5, 0x221d27)
  r(4, 12, 8, 1, 0xd35927)
})
paint('lever', 0x625e59, (r) => {
  r(3, 9, 10, 5, 0x272836)
  r(7, 3, 3, 9, 0xc58042)
  r(6, 2, 5, 3, 0xf1b966)
})
paint('redstone_dust_dot', 0x734437, (r) => {
  r(6, 0, 4, 16, 0xbd2324)
  r(0, 6, 16, 4, 0xbd2324)
  r(5, 5, 6, 6, 0xff6035)
})
paint('repeater', 0xccbbb1, (r) => {
  r(7, 0, 2, 16, 0x92322c)
  for (const y of [2, 10]) r(6, y, 4, 4, 0xea4621)
})
paint('redstone_torch', 0x613634, (r) => {
  r(7, 5, 2, 11, 0xe49043)
  r(5, 2, 6, 6, 0xff4321)
  r(6, 3, 4, 4, 0xffdf68)
})

paint('granite', 0x77767d, flecks(44, 3, 2, 18), 9)
