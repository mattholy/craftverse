import manifest from '../../../../mod_sdk/examples/trail/manifest.json'
import panels from '../../../../mod_sdk/examples/trail/ui/panels.json'
import zh from '../../../../mod_sdk/examples/trail/localization/zh-CN.json'
import en from '../../../../mod_sdk/examples/trail/localization/en-US.json'
import { ref } from 'vue'
import { localizedLabels } from './labels'
import type { UiRegistry } from './registry'

export const trail = {
  'manifest.json': manifest,
  'ui/panels.json': panels,
  'localization/zh-CN.json': zh,
  'localization/en-US.json': en,
}

// All declarative mods get the same limited UI ports, including the bundled example.
export function registerMod(
  registry: UiRegistry,
  files: import('./packs').Files,
  capacity: () => number,
) {
  const expanded = ref(false)
  const labels = localizedLabels(
    files['localization/zh-CN.json']!,
    files['localization/en-US.json'] ?? {},
  )
  const details = labels.details
  registry.register(JSON.stringify(files['ui/panels.json']), {
    owner: files['manifest.json'].id,
    replaceBackpack: true,
    targets: {
      menu: { labels },
      hud: { labels, progress: { capacity } },
      inventory: { labels, slots: { backpack: 'backpack' } },
      container: {
        labels: {
          ...labels,
          ...(details ? { details: () => (expanded.value ? details() : '') } : {}),
        },
        actions: {
          toggle: {
            run: () => {
              expanded.value = !expanded.value
            },
            expanded: () => expanded.value,
          },
        },
      },
    },
  })
}
