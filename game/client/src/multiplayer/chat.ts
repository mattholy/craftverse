import { shallowRef } from 'vue'
export function validChat(text: unknown): text is string {
  return typeof text === 'string' && text.length <= 160 && !!text.trim() && !/\p{Cc}/u.test(text)
}
export class Chat {
  lines = shallowRef<{ name: string; id: string; text: string }[]>([])
  send?: (text: string) => void
  receive(line: { name: string; id: string; text: string }) {
    if (
      typeof line.name === 'string' &&
      line.name.length <= 32 &&
      typeof line.id === 'string' &&
      validChat(line.text)
    )
      this.lines.value = [...this.lines.value.slice(-11), line]
  }
}
