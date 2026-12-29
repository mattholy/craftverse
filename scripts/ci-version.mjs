import { ciVersion } from './version.mjs'
const { GITHUB_API_URL, GITHUB_REPOSITORY, GITHUB_RUN_ID, GH_TOKEN } = process.env
async function read(path) {
  const response = await fetch(
    GITHUB_API_URL + '/repos/' + GITHUB_REPOSITORY + '/actions/' + path,
    { headers: { Authorization: 'Bearer ' + GH_TOKEN } },
  )
  if (!response.ok) throw new Error('Workflow history HTTP ' + response.status)
  return response.json()
}
const run = await read('runs/' + GITHUB_RUN_ID)
console.log(
  await ciVersion(
    run,
    async (page) =>
      (await read('workflows/' + run.workflow_id + '/runs?per_page=100&page=' + page))
        .workflow_runs,
  ),
)
