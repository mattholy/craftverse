import type { Play } from './generated/gpu.js'

export function openPlay(
  gpu: { Play: typeof Play },
  world: { seed: string | number; mode: string; peak?: boolean },
) {
  const name = new URLSearchParams(location.search).get('profile') ?? 'default'
  const game = Object.hasOwn(__GAMES__, name) && __GAMES__[name]
  const host =
    !!game &&
    gpu.Play.open(BigInt(world.seed), world.mode === 'creative', !!world.peak, JSON.stringify(game))
  if (!host) throw new Error('cv:dependency')
  return host
}
