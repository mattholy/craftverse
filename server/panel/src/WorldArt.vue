<script setup lang="ts">
// Isometric island built from three visible faces per voxel. All geometry is decorative.
const biomes = {
  grass: ['#9ccc67', '#5f9450', '#417448'],
  hill: ['#b5d971', '#7ba64f', '#4d8051'],
  mud: ['#ab805a', '#95694d', '#684f40'],
  rock: ['#94a6a2', '#748580', '#495f61'],
  shale: ['#79948f', '#57706a', '#3e5356'],
  water: ['#78d5dc', '#53b8c6', '#3696a8'],
  foam: ['#b7f1de', '#78d5dc', '#55bac4'],
  pine: ['#56a769', '#24815d', '#1a6049'],
  leaf: ['#77b65e', '#459556', '#27754d'],
  bark: ['#865a40', '#865a40', '#603b31'],
  gold: ['#ffe697', '#e6ad47', '#c38434'],
}
type Block = keyof typeof biomes
function layout() {
  const blocks: { transform: string; color: string[] }[] = []
  function cube(x: number, z: number, h: number, type: Block, s = 1) {
    blocks.push({
      transform:
        'translate(' + (x - z) * 18 + ' ' + ((x + z) * 9 - 20 * h) + ') scale(' + s + ' ' + s + ')',
      color: biomes[type]!,
    })
  }
  const cells = [
    '  33222  ',
    ' 3333221 ',
    '233322211',
    '222211111',
    '221111111',
    '111111111',
    '111111111',
    ' 1111111 ',
    '  11111  ',
  ]
  for (let d = 0; d <= 16; d++)
    for (let x = 0; x < 9; x++) {
      const z = d - x,
        h = Number(cells[z]?.[x])
      if (!h) continue
      const edge = Math.max(Math.abs(x - 4), Math.abs(z - 4))
      const n = (x * 13 + z * 7) % 11
      for (let j = -5 + Math.floor(0.85 * edge) + (n % 2); j < h; j++) {
        if (
          x < 8 &&
          z < 8 &&
          j < Number(cells[z + 1]?.[x] || '') - 1 &&
          j < Number(cells[z]?.[x + 1] || '') - 1 &&
          j >= 0 &&
          j < h - 1
        )
          continue
        cube(x, z, j, j >= h - 2 ? 'mud' : n % 3 === 0 || j === -3 ? 'rock' : 'shale')
      }
      const stream = (x === 5 && z >= 5) || (z === 5 && x > 5)
      cube(x, z, h, stream ? (n % 3 ? 'water' : 'foam') : n % 4 ? 'grass' : 'hill')
      if (stream && z === 8) {
        for (let k = 0; k < 5; k++) cube(x, z + 0.045, h - k, 'water')
        cube(x + 0.13, z + 0.24, h - 5.2, 'foam', 0.36)
        cube(x - 0.2, z + 0.19, h - 4.7, 'foam', 0.21)
      }
      if (stream) continue
      const tree =
        x === 2 && z === 2
          ? 1.28
          : x === 6 && z === 2
            ? 0.9
            : x === 2 && z === 6
              ? 0.75
              : x === 7 && z === 4
                ? 0.62
                : 0
      if (tree) {
        cube(x, z, h + 0.6 * tree, 'bark', 0.6 * tree)
        cube(x, z, h + 1.15 * tree, 'pine', 1.6 * tree)
        cube(x, z, h + 2.1 * tree, 'pine', 1.24 * tree)
        cube(x, z, h + 3 * tree, 'leaf', 0.83 * tree)
        cube(x, z, h + 3.65 * tree, 'leaf', 0.47 * tree)
      } else if (n === 2 || n === 5) cube(x, z, h + 0.22, 'gold', 0.22)
      else if (n === 8) cube(x, z, h + 0.42, 'leaf', 0.42)
    }
  return blocks
}
const blocks = layout()
</script>
<template>
  <svg class="island" viewBox="0 0 440 390" aria-hidden="true" fill="none">
    <circle cx="316" cy="100" r="51" fill="#fff6ca" />
    <path
      d="M27 114H58V96H84V81H122V96H140V112H162V121H27Z M281 129H299V115H345V99H379V116H402V130H281Z"
      fill="white"
      opacity=".84"
    />
    <path
      d="M16 231h24v-27h25v-36h29v-16h25v29h27v-15h31v82H16Zm240 2v-71h21v21h24v-42h24v-15h18v9h18v18h15v34h19v13h29v33Z"
      fill="#c0ded1"
    />
    <path
      d="M16 231h24v-14h29v-20h27v-22h32v33h47v34H16Zm224 6v-32h72v-27h30v-21h16v35h32v21h13v24Z"
      fill="#a5d0c2"
    />
    <path
      d="M5 235H59V215H92V203H147V218H205V238H244V212H330V196H362V211H401V229H430V252H5Z"
      fill="#eff8ee"
    />
    <ellipse cx="220" cy="339" rx="97" ry="17" fill="#4d977c" opacity=".12" />
    <g transform="translate(220 137)" stroke-linejoin="round" stroke-width="0.8">
      <g v-for="(b, i) in blocks" :key="i" :transform="b.transform">
        <path d="M-18 0L0 9V29L-18 20Z" :fill="b.color[1]" :stroke="b.color[1]" />
        <path d="M18 0L0 9V29L18 20Z" :fill="b.color[2]" :stroke="b.color[2]" />
        <path d="M0-9L18 0L0 9L-18 0Z" :fill="b.color[0]" :stroke="b.color[0]" />
      </g>
    </g>
  </svg>
</template>
