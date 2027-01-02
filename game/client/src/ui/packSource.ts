import { archive } from '../../../../shared/cvpack/archive'
import { github, local } from '../../../../shared/cvpack/source'
import { fromDocuments, manifest, type Files } from './packs'
import builtinIcon from '../../../builtin/trail/icon.png?inline'

export async function localPack(file: File) {
  return fromDocuments(await local([file]))
}
export async function githubPack(input: string, signal: AbortSignal, current?: string) {
  return fromDocuments(await github(input, signal, fetch, current))
}

export function exportPack(files: Files) {
  if (files.source) return archive(files.source)
  const m = manifest(files)
  const icon = 'assets/' + m.id + '/icon.png'
  const docs: Record<string, string> = {
    'manifest.cv.json': JSON.stringify({
      ...m,
      type: [m.type],
      version: m.version.split('.').map(Number),
      icon,
      short_desc: files['localization/zh-CN.json']?.intro ?? m.name,
      ...(m.type === 'resource' ? { resources: ['theme'] } : {}),
    }),
    [icon]: builtinIcon.split(',')[1]!,
  }
  for (const [key, value] of Object.entries(files)) {
    if (key !== 'manifest.json')
      docs[key === 'ui/theme.json' ? 'resources/' + key : key] = JSON.stringify(value)
  }
  return archive(docs)
}
