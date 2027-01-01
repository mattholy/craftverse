import { shallowRef } from 'vue'
export function validChat(text: unknown): text is string {
  return typeof text === 'string' && text.length <= 160 && !!text.trim() && !/\p{Cc}/u.test(text)
}
type Line = { name: string; id: string; text: string; system?: boolean }
export class Chat {
  lines = shallowRef<Line[]>([])
  send?: (text: string) => void
  receive(line: Line) {
    if (
      typeof line.name === 'string' &&
      line.name.length <= 32 &&
      typeof line.id === 'string' &&
      validChat(line.text)
    )
      this.lines.value = [...this.lines.value.slice(-11), line]
  }
}
