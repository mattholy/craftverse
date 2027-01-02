import { effectScope, ref } from 'vue'
import { expect, it, vi } from 'vitest'
import { useGithubVersions } from '../../../../shared/cvpack/useGithubVersions'

it('clears the old version on edit, ignores superseded requests and respects explicit tags', async () => {
  vi.useFakeTimers()
  const scope = effectScope()
  try {
    const input = ref('')
    let finish!: (versions: string[]) => void
    const old = new Promise<string[]>((resolve) => {
      finish = resolve
    })
    const load = vi.fn(async (url: string) => (url.endsWith('/old') ? old : ['1.2.0', '1.1.0']))
    const picker = scope.run(() => useGithubVersions(() => input.value, load))!
    const base = 'https://github.com/test/'
    input.value = base + 'old'
    await vi.advanceTimersByTimeAsync(500)
    input.value = base + 'new?token=secret#local'
    await vi.advanceTimersByTimeAsync(500)
    expect(picker.selected.value).toBe('1.2.0')
    picker.selected.value = '1.1.0'
    finish(['9.9.9'])
    await vi.advanceTimersByTimeAsync(1)
    expect(picker.pinned.value).toBe(base + 'new/releases/tag/v1.1.0')
    input.value = base + 'old'
    expect(picker.pinned.value).toBe('')
    input.value = base + 'other/releases/tag/v1.0.0'
    await vi.advanceTimersByTimeAsync(500)
    expect(picker.versions.value).toEqual(['1.0.0'])
    expect(picker.pinned.value).toBe(input.value)
    expect(load).toHaveBeenCalledTimes(2)
    input.value = base + 'other/blob/main/archive.zip'
    expect(picker.pinned.value).toBe('')
    expect(picker.failure.value?.message).toBe('github')
  } finally {
    scope.stop()
    vi.useRealTimers()
  }
})
