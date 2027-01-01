// Run inside an offline page after loading the real game. Use the same WASM
// module and package as the UI, with a separate host so ticks are deterministic.
export async function offlineShoal({ creative = true, dune } = {}) {
  const assets = [...new Set(performance.getEntriesByType('resource').map((r) => r.name))]
  const gpu = await import(assets.find((url) => /\/gpu-[^/]+\.js$/.test(url)))
  const { Play } = Object.values(gpu).find((module) => module.Play)
  const available = new Map()
  for (const url of assets.filter((url) => url.includes('/_virtual_cv-pack-'))) {
    const { default: pack } = await import(url)
    available.set(JSON.parse(pack.manifest).id, pack)
  }
  const roots = dune ? { shoal: '*', dune: '*' } : { shoal: '*' }
  const packages = Object.keys(roots).map((id) => available.get(id))
  if (packages.includes(undefined)) throw new Error('Missing offline shoal assets')
  if (dune === 'duneReverse') packages.reverse()
  const profile = JSON.stringify({ root: 'shoal', roots, packages })
  const records = new Map()
  // Seed 34 provides a clear 5 x 5 patch of crust around the spawn point.
  const seed = dune ? 42n : 34n
  let play = Play.open(seed, creative, profile)
  function bind() {
    if (!play.bind_world('local:save:replay') || !play.bind_actor('player/observer'))
      throw new Error('Failed to bind offline actor')
    for (let i = 0; play.stream(); i++) {
      if (i > 5000) throw new Error('World did not finish streaming')
    }
  }
  bind()
  function reopen() {
    for (const key of play.take_regions()) records.set(key, play.region(key))
    const items = play.items()
    const player = play.player()
    play.free()
    play = Play.open(seed, creative, profile)
    for (const [key, data] of records) {
      if (!play.restore_region(key, data)) throw new Error('Invalid record ' + key)
    }
    if (!play.restore_items(items) || !play.restore_player(player))
      throw new Error('Invalid checkpoint')
    bind()
  }
  const aim = (x, z, y) => ({
    yaw: Math.atan2(z, x),
    pitch: Math.atan2(y - 1.62, Math.hypot(x, z)),
  })
  const command = (action) => play.command(play.epoch(), JSON.stringify(action))
  const request = (x, z, item, y = -0.01) => {
    const { yaw, pitch } = aim(x, z, y)
    return play.request_edit(yaw, pitch, !!item, item ? 'shoal:item:' + item : '')
  }
  return {
    reopen,
    command,
    request,
    commit: (event) => play.commit_edit(event),
    target: (x, z) => JSON.parse(request(x, z, null, 0.5)).target,
    act: (verb, x, z, slot = 1, y = 0.5) => command({ verb, ...aim(x, z, y), slot }),
    edit(x, z, item, y) {
      const event = request(x, z, item, y)
      if (!event || play.commit_edit(event) !== 'ok')
        throw new Error('Edit rejected ' + JSON.stringify({ x, z, item, y }))
    },
    step(count, yaw = 0, forward = 0) {
      for (let i = 0; i < count; i++) play.step(yaw, 0, forward, false, false, false)
    },
    supplies() {
      const items = JSON.parse(play.items())
      items.backpack.push(
        { item: 'shoal:item:salt', count: 6 },
        { item: 'shoal:item:carrots', count: 8 },
      )
      if (!play.restore_items(JSON.stringify(items))) throw new Error('Invalid starting inventory')
    },
    get sim() {
      return JSON.parse(play.region('simulation')).cycles['shoal:world:inlet']
    },
    get inventory() {
      return JSON.parse(play.inventory_view())
    },
  }
}
