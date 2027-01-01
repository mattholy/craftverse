import { archive } from '../../../../shared/cvpack/archive'
import { github, local, type Files as Documents } from '../../../../shared/cvpack/source'
import { limit, section, validatePack, type Files } from './packs'

// The common .cvpack reader handles the container. UI extensions keep their
// narrower file allowlist, decoded size limit and host-specific validation.
function read(documents: Documents): Files {
  if (!documents['manifest.json'] || new Blob(Object.values(documents)).size > limit)
    throw new Error('cv:uiInvalid')
  const files = Object.fromEntries(
    Object.entries(documents).map(([path, text]) => [path, JSON.parse(text)]),
  ) as Files
  if (!files['manifest.json']) throw new Error('cv:uiInvalid')
  validatePack(files, section(files))
  return files
}

export async function localPack(file: File) {
  return read(await local([file]))
}

export async function githubPack(input: string, signal: AbortSignal) {
  return read(await github(input, signal))
}

export function exportPack(files: Files) {
  return archive(
    Object.fromEntries(Object.entries(files).map(([path, doc]) => [path, JSON.stringify(doc)])),
  )
}
