import { defaults, directions, type Settings } from './settings'
type Pad = Pick<Gamepad, 'connected' | 'mapping' | 'axes' | 'buttons' | 'index'>
type Pair = [number, number]
export interface Input {
  movement: Pair
  look: Pair
  dig: boolean
  place: boolean
}

function delta(value: number) {
  return Math.max(-32768, Math.min(32767, Math.round(value)))
}

// Poll once per simulation tick. Keyboard and mouse share one held state.
export class Controls {
  constructor(private settings: Settings = defaults) {}
  private axis(value = 0) {
    return Math.abs(value) <= this.settings.deadzone / 100
      ? 0
      : Math.round(Math.sign(value) * Math.min(1, Math.abs(value)) ** this.settings.curve * 100)
  }
  private look(x: number, y: number): Pair {
    const scale = this.settings.sensitivity / 100
    return [delta(x * scale), delta(y * scale * (this.settings.invert ? -1 : 1)) || 0]
  }
  suspend() {
    this.reset()
    this.waitForRelease = true
  }

  source: 'desktop' | 'gamepad' = 'desktop'
  private held = new Set<string>()
  private dx = 0
  private dy = 0
  private padIndex?: number
  private waitForRelease = false
  private padActive = false

  private releaseDesktop() {
    this.held.clear()
    this.dx = this.dy = 0
  }

  reset() {
    this.releaseDesktop()
    this.waitForRelease ||= this.padActive
    this.padActive = false
    this.padIndex = undefined
    this.source = 'desktop'
  }

  private desktop() {
    if (this.padActive) this.waitForRelease = true
    this.source = 'desktop'
  }

  key(code: string, down: boolean) {
    if (![...directions.map((k) => this.settings[k]), 'Mouse0', 'Mouse2'].includes(code)) return
    if (down) {
      this.desktop()
      this.held.add(code)
    } else this.held.delete(code)
  }

  mouse(x: number, y: number) {
    if (!x && !y) return
    this.desktop()
    this.dx += x
    this.dy += y
  }

  poll(device: Navigator): Input {
    let pads
    try {
      pads = device.getGamepads?.() ?? []
    } catch {
      return this.sample()
    }
    const current = this.padIndex === undefined ? null : pads[this.padIndex]
    return this.sample(
      current?.connected ? current : pads.find((p) => p?.connected && p.mapping === 'standard'),
    )
  }

  sample(pad?: Pad | null): Input {
    if (pad?.connected && pad.mapping === 'standard') {
      if (this.padIndex !== undefined && this.padIndex !== pad.index) this.reset()
      this.padIndex = pad.index
      const movement: Pair = [this.axis(pad.axes[0]), this.axis(-(pad.axes[1] ?? 0))]
      const look: Pair = this.look(this.axis(pad.axes[2]), this.axis(pad.axes[3]))
      const dig = !!pad.buttons[this.settings.swap ? 6 : 7]?.pressed
      const place = !!pad.buttons[this.settings.swap ? 7 : 6]?.pressed
      this.padActive = movement.some(Boolean) || look.some(Boolean) || dig || place
      if (!this.padActive) this.waitForRelease = false
      if (this.padActive && !this.waitForRelease) {
        this.releaseDesktop()
        this.source = 'gamepad'
        return { movement, look, dig, place }
      }
    } else {
      if (this.source === 'gamepad') this.reset()
      this.padIndex = undefined
      this.padActive = false
      this.waitForRelease = false
    }
    const value = (code: string) => (this.held.has(code) ? 100 : 0)
    const look: Pair = this.look(this.dx, this.dy)
    this.dx = this.dy = 0
    return {
      movement: [
        value(this.settings.right) - value(this.settings.left),
        value(this.settings.forward) - value(this.settings.back),
      ],
      look,
      dig: this.held.has('Mouse0'),
      place: this.held.has('Mouse2'),
    }
  }
}

// Attach only while gameplay owns the input surface. Dispose on menu entry.
export function bindControls(target: Window, controls: Controls, ownsMouse = () => true) {
  const controller = new AbortController()
  const options = { signal: controller.signal }
  target.addEventListener(
    'keydown',
    (e) => {
      if (!e.repeat) controls.key(e.code, true)
    },
    options,
  )
  target.addEventListener('keyup', (e) => controls.key(e.code, false), options)
  target.addEventListener(
    'mousedown',
    (e) => ownsMouse() && controls.key('Mouse' + e.button, true),
    options,
  )
  target.addEventListener(
    'mouseup',
    (e) => ownsMouse() && controls.key('Mouse' + e.button, false),
    options,
  )
  target.addEventListener(
    'mousemove',
    (e) => ownsMouse() && controls.mouse(e.movementX, e.movementY),
    options,
  )
  target.addEventListener('blur', () => controls.reset(), options)
  return () => {
    controller.abort()
    controls.reset()
  }
}
