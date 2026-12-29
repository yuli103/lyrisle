// 收集編進執行檔的 Rust 套件的授權全文，由 scripts/build.js 放進安裝檔。
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = path.join(import.meta.dirname, '..')
const TARGET = 'x86_64-pc-windows-msvc'
/** 授權檔的檔名，例如 LICENSE、LICENSE-MIT、license.txt、COPYING、NOTICE */
const LICENSE = /^(licen[cs]es?|copying|notice|unlicense|copyright)([-_.].*)?$/i

function metadata() {
  const args = ['metadata', '--format-version', '1', '--locked', '--filter-platform', TARGET]
  const { status, stdout, stderr, error } = spawnSync('cargo', args, { cwd: path.join(ROOT, 'src-tauri'), encoding: 'utf8', maxBuffer: 1 << 28 })
  if (error) throw error
  if (status !== 0) throw new Error(`cargo metadata 失敗：${stderr}`)
  return JSON.parse(stdout)
}

/** 會編進執行檔的外部套件：從自己的套件開始，沿著一般的相依關係找；只在編譯或測試時用到的不算 */
export function shipped({ packages, workspace_members, resolve }) {
  const nodes = new Map(resolve.nodes.map((n) => [n.id, n]))
  const seen = new Set(workspace_members)
  for (const id of seen) {
    for (const dep of nodes.get(id).deps) {
      if (dep.dep_kinds.some((k) => k.kind === null)) seen.add(dep.pkg)
    }
  }
  const own = new Set(workspace_members)
  return packages
    .filter((p) => seen.has(p.id) && !own.has(p.id))
    .sort((a, b) => a.name.localeCompare(b.name, 'en') || a.version.localeCompare(b.version, 'en'))
}

/** 套件附的授權檔，包含放在 LICENSES 之類的資料夾裡的 */
function texts(pkg) {
  const folder = path.dirname(pkg.manifest_path)
  const files = fs.readdirSync(folder, { withFileTypes: true }).filter((f) => LICENSE.test(f.name))
  const paths = files.flatMap((f) => {
    const at = path.join(folder, f.name)
    return f.isDirectory() ? fs.readdirSync(at).map((n) => path.join(at, n)) : [at]
  })
  if (pkg.license_file) paths.push(path.resolve(folder, pkg.license_file))
  return [...new Set(paths)]
    .filter((p) => fs.statSync(p).isFile())
    .map((p) => fs.readFileSync(p, 'utf8').replaceAll('\r\n', '\n').trim())
    .filter(Boolean)
}

/** 沒有附授權檔、也沒有別的套件可以借的，照套件寫的授權補上標準的全文 */
const MIT = (owner) => `MIT License

Copyright (c) ${owner}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`

/** 補上沒有附授權檔的套件：先找同一個專案的其他套件，再找全文裡沒有著作人的同一種授權 */
export function borrow(list) {
  return list.map((p) => {
    if (p.texts.length) return p
    const same = (key) => list.find((o) => o.texts.length && o.license === p.license && o[key] && o[key] === p[key])
    const from = same('repository') ?? (p.license === 'MPL-2.0' ? same('license') : undefined)
    if (from) return { ...p, texts: from.texts }
    if (p.license === 'MIT') return { ...p, texts: [MIT(`the ${p.name} authors${p.repository ? ` (${p.repository})` : ''}`)] }
    return p
  })
}

const LINE = '='.repeat(80)

/** 相同的授權全文只放一次，前面列出適用的套件 */
export function compose(list) {
  const groups = new Map()
  const missing = []
  for (const { name, version, license, repository, texts } of list) {
    const title = `${name} ${version} (${license ?? 'see text'})`
    if (!texts.length) missing.push({ title, license, repository })
    for (const text of texts) groups.set(text, [...(groups.get(text) ?? []), title])
  }
  const parts = [
    'Lyrisle includes the Rust packages listed below. Each one stays under its own license.',
    ...[...groups].map(([text, titles]) => `${LINE}\n${titles.join('\n')}\n${LINE}\n\n${text}`),
  ]
  if (missing.length) {
    const rows = missing.map((m) => `${m.title}${m.repository ? `\n  ${m.repository}` : ''}`)
    parts.push(`${LINE}\nThese packages do not include a license file. The license each one declares is\nnamed after it, and its source is linked below.\n${LINE}\n\n${rows.join('\n')}`)
  }
  return { text: `${parts.join('\n\n')}\n`, missing }
}

/** 寫出授權檔，回傳有哪些套件沒有附授權全文 */
export function writeLicenses(file) {
  const list = borrow(shipped(metadata()).map((p) => ({ ...p, texts: texts(p) })))
  const { text, missing } = compose(list)
  fs.mkdirSync(path.dirname(file), { recursive: true })
  fs.writeFileSync(file, text)
  return { count: list.length, missing }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const file = path.join(ROOT, 'src-tauri/target/licenses/RUST-PACKAGES.txt')
  const { count, missing } = writeLicenses(file)
  console.log(`${count} 個套件，寫到 ${file}`)
  for (const m of missing) console.log(`沒有附授權全文：${m.title}`)
}
