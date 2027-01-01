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
  constructor(public settings: Settings = defaults) {}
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
  crafting = false
  shortcut?: 'perspective' | 'drop' | 'emote' | 'chat'
  private previousButtons = 0
  private crouched = false
  // A toggled posture survives menu entry and input device changes.
  crawling = false
  private edits: boolean[] = []
  takeEdits() {
    return this.edits.splice(0)
  }
  rise = false
  descend = false
  sprint = false
  // At high refresh rates a tap can begin and end between two 60 Hz steps.
  private taps = 0
  // Play.step_input consumes these flags once per physics step.
  buttons(flight: boolean) {
    const taps = this.taps
    this.taps = 0
    return (
      taps |
      Number(this.rise) |
      (Number(this.descend) << 1) |
      (Number(flight) << 2) |
      (Number(this.sprint) << 3) |
      (Number(this.crawling) << 4)
    )
  }
  private lastJump = -Infinity
  private toggle = false
  private jump(now: number) {
    this.taps |= 1
    this.crawling = false
    if (now - this.lastJump <= 300) {
      this.toggle = true
      this.lastJump = -Infinity
    } else this.lastJump = now
  }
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
    this.taps = 0
    this.rise = this.descend = this.sprint = this.crouched = false
    this.lastJump = -Infinity
    this.held.clear()
    this.dx = this.dy = 0
  }

  reset() {
    this.previousButtons = this.cycle = 0
    this.inventory = this.crafting = false
    this.shortcut = undefined
    this.edits = []
    this.toggle = false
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
    if (
      [
        this.settings.jump,
        this.settings.sprint,
        this.settings.crouch,
        this.settings.crawl,
      ].includes(binding(code))
    ) {
      this.desktop()
      if (down && !this.held.has(code)) {
        if (code === this.settings.jump) this.jump(now)
        else if (code === this.settings.crawl) this.crawling = !this.crawling
        else this.crawling = false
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

  sample(pad?: Pad | null, flying = false, now = performance.now()): Input {
    this.shortcut = undefined
    if (flying) this.crawling = this.crouched = false
    else this.taps &= ~2
    if (pad?.connected && pad.mapping === 'standard') {
      if (this.padIndex !== undefined && this.padIndex !== pad.index) this.reset()
      this.padIndex = pad.index
      const movement: Pair = [this.axis(pad.axes[0]), this.axis(-(pad.axes[1] ?? 0))]
      const look: Pair = this.look(this.axis(pad.axes[2]), this.axis(pad.axes[3]))
      let buttons = 0
      for (let i = 0; i < 16; i++) if (pad.buttons[i]?.pressed) buttons |= 1 << i
      const edges = buttons & ~this.previousButtons
      this.previousButtons = buttons
      const down = (action: PadAction, mask = buttons) => {
        const code = physicalButton(this.settings, this.settings.padBindings[action])
        return code >= 0 && !!(mask & (1 << code))
      }
      this.padActive = !!buttons || movement.some(Boolean) || look.some(Boolean)
      if (!this.padActive) this.waitForRelease = false
      if (!this.waitForRelease && (this.padActive || this.source === 'gamepad')) {
        if (this.source !== 'gamepad') this.releaseDesktop()
        this.source = 'gamepad'
        if (down('previous', edges)) this.cycle--
        if (down('next', edges)) this.cycle++
        if (down('inventory', edges)) this.inventory = true
        if (down('craft', edges)) this.crafting = true
        for (const action of ['perspective', 'drop', 'emote', 'chat'] as const)
          if (down(action, edges)) {
            this.shortcut = action
            break
          }
        if (down('jump', edges)) this.jump(now)
        if (down('sprint', edges)) {
          this.sprint = !this.sprint
          this.crouched = this.crawling = false
        }
        if (!flying && down('crouch', edges)) {
          this.crouched = !this.crouched
          this.sprint = this.crawling = false
        }
        if (!flying && down('crawl', edges)) {
          this.crawling = !this.crawling
          this.sprint = this.crouched = false
        }
        this.rise = down('jump')
        if (flying && down('crouch', edges)) this.taps |= 2
        this.descend = flying ? down('crouch') : this.crouched
        if (down('dig', edges)) this.edits.push(false)
        if (down('place', edges)) this.edits.push(true)
        return { movement, look, dig: down('dig'), place: down('place') }
      }
    } else {
      if (this.source === 'gamepad') this.reset()
      this.previousButtons = 0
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
