import { ref, shallowRef } from 'vue'
import type { Backpack, PersonalItems } from '../checkpoint'
import { failure, t } from '../i18n'
import official from '../../../content/ui.json?raw'
import { installTrail } from './trail'
import { UiRegistry } from './registry'

export type Stack = NonNullable<Backpack[number]>
export interface View {
  items: PersonalItems
  nearby: number[]
  full: boolean
  progress: number
  output: Stack | null
}

export function createUi(trail = false) {
  const registry = new UiRegistry()
  // Only the mounted workshop owns these values. No Play, storage handle
  // or raw command dispatcher is made available to a panel.
  const active = shallowRef<{
    read: () => View
    describe: (item: Stack) => string
    send: (action: 'craft' | 'collect') => void
  }>()
  const recipes = ref(false)
  const hint = (key: 'recipe' | 'stone' | 'grass' | 'lamp') => () =>
    recipes.value ? t(`bag.${key}`) : ''
  registry.register(official, {
    owner: 'craftverse',
    targets: {
      inventory: {
        labels: {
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
          recipe: hint('recipe'),
          stone: hint('stone'),
          grass: hint('grass'),
          lamp: hint('lamp'),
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
      container: {
        labels: {
          kiln: () => t('bag.kiln'),
          instructions: () => t('bag.instructions'),
          firing: () => {
            const view = active.value?.read()
            return view?.full ? t('bag.full') : t('bag.firing', { percent: view?.progress ?? 0 })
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
      },
    },
  })
  const capacity = ref(0)
  let problem
  if (trail) {
    try {
      installTrail(registry, () => capacity.value)
    } catch (error) {
      problem = failure(error)
    }
  }
  return {
    registry,
    problem,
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
