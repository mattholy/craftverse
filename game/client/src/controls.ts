import {
  binding,
  held,
  defaults,
  directions,
  physicalButton,
  type PadAction,
  type Settings,
} from './settings'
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

  cycle = 0
  inventory = false
  private tools = 0
  private edits: boolean[] = []
  private trigger = 0
  takeEdits() {
    return this.edits.splice(0)
  }
  rise = false
  descend = false
  sprint = false
  // Play.step_input uses the same flag bits on the authority.
  buttons(flight: boolean) {
    return (
      Number(this.rise) |
      (Number(this.descend) << 1) |
      (Number(flight) << 2) |
      (Number(this.sprint) << 3)
    )
  }
  private lastJump = -Infinity
  private toggle = false
  private pressed = false
  takeFlight() {
    const value = this.toggle
    this.toggle = false
    return value
  }
  source: 'desktop' | 'gamepad' = 'desktop'
  private held = new Set<string>()
  private dx = 0
  private dy = 0
  private padIndex?: number
  private waitForRelease = false
  private padActive = false

  private releaseDesktop() {
    this.rise = this.descend = this.sprint = false
    this.lastJump = -Infinity
    this.held.clear()
    this.dx = this.dy = 0
  }

  reset() {
    this.tools = this.cycle = 0
    this.inventory = false
    this.edits = []
    this.trigger = 0
    this.pressed = this.toggle = false
    this.releaseDesktop()
    this.waitForRelease ||= this.padActive
    this.padActive = false
    this.padIndex = undefined
    this.source = 'desktop'
  }

  private desktop() {
    if (this.source === 'gamepad') this.releaseDesktop()
    if (this.padActive) this.waitForRelease = true
    this.source = 'desktop'
  }

  moves(code: string) {
    return directions.some((k) => this.settings[k] === code)
  }
  key(code: string, down: boolean, now = performance.now()) {
    if (this.settings.mouse && (code === 'Mouse0' || code === 'Mouse2'))
      code = code === 'Mouse0' ? 'Mouse2' : 'Mouse0'
    if ([this.settings.jump, this.settings.sprint, this.settings.crouch].includes(binding(code))) {
      this.desktop()
      if (down && code === this.settings.jump && !this.held.has(code)) {
        if (now - this.lastJump <= 300) {
          this.toggle = true
          this.lastJump = -Infinity
        } else this.lastJump = now
      }
      if (down) this.held.add(code)
      else this.held.delete(code)
      this.rise = this.held.has(this.settings.jump)
      this.descend = held(this.held, this.settings.crouch)
      this.sprint = held(this.held, this.settings.sprint)
      return
    }
    if (!this.moves(code) && code !== 'Mouse0' && code !== 'Mouse2') return
    if (down) {
      this.desktop()
      if (!this.held.has(code) && (code === 'Mouse0' || code === 'Mouse2'))
        this.edits.push(code === 'Mouse2')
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
      const down = (action: PadAction) =>
        !!pad.buttons[physicalButton(this.settings, this.settings.padBindings[action])]?.pressed
      const dig = down('dig')
      const place = down('place')
      const rise = down('jump')
      const descend = down('crouch')
      const sprint = down('sprint')
      const flight = down('flight')
      const tools =
        Number(down('previous')) + 2 * Number(down('next')) + 4 * Number(down('inventory'))
      const pressed = tools & ~this.tools
      this.tools = tools
      if (!this.waitForRelease) {
        if (pressed & 1) this.cycle--
        if (pressed & 2) this.cycle++
        if (pressed & 4) this.inventory = true
      }
      this.padActive =
        !!tools ||
        rise ||
        descend ||
        sprint ||
        flight ||
        movement.some(Boolean) ||
        look.some(Boolean) ||
        dig ||
        place
      if (!this.padActive) {
        this.waitForRelease = false
        if (this.source === 'gamepad') this.sprint = this.rise = this.descend = false
      }
      if (flight && !this.pressed && !this.waitForRelease) this.toggle = true
      const mask = Number(dig) + 2 * Number(place)
      if (!this.waitForRelease) {
        if (mask & ~this.trigger & 1) this.edits.push(false)
        if (mask & ~this.trigger & 2) this.edits.push(true)
      }
      this.trigger = mask
      this.pressed = flight
      if (this.padActive && !this.waitForRelease) {
        this.releaseDesktop()
        this.sprint = sprint
        this.rise = rise
        this.descend = descend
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
      if (e.ctrlKey && controls.moves(e.code)) e.preventDefault()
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
