import { ref, shallowRef } from 'vue'
import type { Backpack, PersonalItems } from '../checkpoint'
import { failure, t } from '../i18n'
import type { presentation } from '../games'
import { registerMod } from './mod'
import type { Files } from './packs'
import { UiRegistry } from './registry'

export type Stack = NonNullable<Backpack[number]>
export interface Recipe {
  id: string
  output: Stack
  inputs: ({ items: string[]; count: number } | null)[]
  available: boolean
  category: 'building' | 'equipment' | 'misc'
}
export interface View {
  cursorLimit: number
  armorSlot?: number | null
  canEat: boolean
  canEquip: boolean
  growth: number | null
  experienceOnly: boolean
  vitals: Partial<Record<'health' | 'stamina' | 'hunger' | 'air', [number, number]>> | null
  wearable: boolean[]
  edible: boolean[]
  mining: number
  items: PersonalItems
  nearby: number[]
  full: boolean
  progress: number
  output: Stack | null
}

export function createUi(
  mods: Files[],
  pack: ReturnType<typeof presentation> | null,
  portable = false,
) {
  const registry = new UiRegistry()
  // Only the mounted workshop owns these values. No Play, storage handle
  // or raw command dispatcher is made available to a panel.
  const active = shallowRef<{
    read: () => View
    describe: (item: Stack) => string
    send: (action: 'craft' | 'collect') => void
  }>()
  const recipes = ref(false)
  const hints = Object.fromEntries(
    Object.entries(pack?.labels ?? {}).map(([k, text]) => [k, () => (recipes.value ? text() : '')]),
  )
  if (pack)
    registry.register(pack.raw, {
      owner: pack.owner,
      required: true,
      targets: {
        inventory: {
          labels: {
            ...hints,
            backpack: () => t('bag.backpack'),
            chest: () => t('bag.chest'),
            grid: () => t('bag.grid'),
            product: () => {
              const item = active.value?.read().output
              return item && active.value
                ? t('bag.craft', { item: active.value.describe(item) })
                : t('bag.noRecipe')
            },
            recipes: () => t('bag.recipes'),
          },
          slots: { backpack: 'backpack', chest: 'chest', grid: 'grid' },
          actions: {
            craft: {
              run: () => active.value?.send('craft'),
              enabled: () => !!active.value?.read().output,
            },
            recipes: {
              run: () => {
                recipes.value = !recipes.value
              },
              expanded: () => recipes.value,
            },
          },
        },
        container: portable
          ? {
              labels: {
                ...pack.labels,
                firing: () => {
                  const view = active.value?.read()
                  return view?.full
                    ? t('bag.full')
                    : t('bag.firing', { percent: view?.progress ?? 0 })
                },
                output: () => {
                  const item = active.value?.read().items.workshop.kiln.output
                  return item && active.value
                    ? t('bag.collect', { item: active.value.describe(item) })
                    : t('bag.output')
                },
              },
              slots: { kiln: 'kiln' },
              progress: { progress: () => active.value?.read().progress ?? 0 },
              actions: {
                collect: {
                  run: () => active.value?.send('collect'),
                  enabled: () => !!active.value?.read().items.workshop.kiln.output,
                },
              },
            }
          : { labels: {} },
      },
    })
  if (pack) {
    const groups = [...registry.list('inventory'), ...registry.list('container')].flatMap((panel) =>
      panel.children.flatMap((w) => (w.type === 'slots' ? [w.group] : [])),
    )
    if (groups.sort().join(',') !== (portable ? 'backpack,chest,grid,kiln' : 'backpack,grid'))
      throw new Error('cv:uiDenied')
  }
  const capacity = ref(0)
  let problem
  for (const mod of mods) {
    try {
      if (mod['manifest.json'].id === pack?.owner) throw new Error('cv:uiConflict')
      registerMod(registry, mod, () => capacity.value)
    } catch (error) {
      problem = failure(error)
    }
  }
  return {
    registry,
    tabs: pack?.tabs ?? [],
    catalogIcons: pack?.catalogIcons ?? {},
    portable,
    problem,
    dimension: pack?.dimension ?? ((id: string) => id),
    effect: pack?.effect ?? ((id: string) => id),
    name: pack?.name ?? ((id: string) => t('bag.unknown', { id })),
    slotLabel: (index: number) => pack?.labels[`slot_${index + 1}`]?.() ?? t('bag.input'),
    extraHints: () => (recipes.value ? Object.values(pack?.hints ?? {}).map((read) => read()) : []),
    updateCapacity(bag: Backpack) {
      capacity.value = bag.length ? Math.round((100 * bag.filter(Boolean).length) / bag.length) : 0
    },
    attach(workshop: NonNullable<typeof active.value>) {
      active.value = workshop
      recipes.value = false
      return () => {
        if (active.value === workshop) active.value = undefined
      }
    },
  }
}
export type UiHost = ReturnType<typeof createUi>
