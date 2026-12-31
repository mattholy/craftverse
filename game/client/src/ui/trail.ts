import manifest from '../../../../mod_sdk/examples/trail/manifest.json'
import panels from '../../../../mod_sdk/examples/trail/ui/panels.json?raw'
import zh from '../../../../mod_sdk/examples/trail/localization/zh-CN.json'
import en from '../../../../mod_sdk/examples/trail/localization/en-US.json'
import { ref } from 'vue'
import { localizedLabels } from './labels'
import type { UiRegistry } from './registry'

// Explicit host policy for the bundled example. Pack files provide only
// data. No package code receives the registry or the workshop controller.
export function installTrail(registry: UiRegistry, capacity: () => number) {
  const expanded = ref(false)
  const labels = localizedLabels(zh, en)
  const details = labels.details
  if (!details) throw new Error('cv:uiInvalid')
  registry.register(panels, {
    owner: manifest.id,
    replaceBackpack: true,
    targets: {
      menu: { labels },
      hud: { labels, progress: { capacity } },
      inventory: { labels, slots: { backpack: 'backpack' } },
      container: {
        labels: {
          ...labels,
          details: () => (expanded.value ? details() : ''),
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
