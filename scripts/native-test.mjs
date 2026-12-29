import { execFileSync } from 'node:child_process'
const results = execFileSync('cargo', ['test', '--workspace', '--locked'], {
  encoding: 'utf8',
  stdio: ['inherit', 'pipe', 'inherit'],
})
console.log(results)
if (!/test result: ok\. [1-9]\d* passed/.test(results)) throw new Error('No native test passed')
