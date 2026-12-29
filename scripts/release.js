// 發布新版（維護者使用）：檢查版本 → 測試 → 打包並簽章 → 上傳到 GitHub Releases。
// 需要登入 GitHub CLI，並用環境變數 LYRISLE_SIGNING_KEY 指定簽章用的私鑰檔，公鑰放在旁邊的 .pub。
// 私鑰有密碼的話放在 TAURI_SIGNING_PRIVATE_KEY_PASSWORD。
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { spawnSync } from 'node:child_process'
import { build, ROOT, run, tauri } from './build.js'

const CONFIG = path.join(ROOT, 'src-tauri/tauri.conf.json')
export const REPO = 'yuli103/lyrisle'

/** 更新內容的三種語言。程式預設顯示 notes，英文和日文版另外找 notes_en、notes_ja */
const CHANGELOGS = { notes: 'CHANGELOG.md', notes_en: 'CHANGELOG.en.md', notes_ja: 'CHANGELOG.ja.md' }

/** 取出更新紀錄裡某一版的內容 */
export function notesFor(changelog, version, file = 'CHANGELOG.md') {
  const sections = changelog.replaceAll('\r\n', '\n').split(/^## /m).slice(1)
  const section = sections.find((s) => s.split('\n', 1)[0].trim() === version)
  const notes = section?.slice(section.indexOf('\n')).trim()
  if (!notes) throw new Error(`${file} 沒有 ${version} 的更新內容`)
  return notes
}

/** a 是否比 b 新，只處理 x.y.z */
export function isNewer(a, b) {
  const [x, y] = [a, b].map((v) => {
    if (!/^\d+\.\d+\.\d+$/.test(v)) throw new Error(`版本號格式不對：${v}`)
    return v.split('.').map(Number)
  })
  const i = x.findIndex((n, k) => n !== y[k])
  return i >= 0 && x[i] > y[i]
}

/** 簽章用的私鑰檔，不放在專案裡 */
export function signingKey(env = process.env) {
  const file = env.LYRISLE_SIGNING_KEY
  if (!file) throw new Error('沒有設定環境變數 LYRISLE_SIGNING_KEY，請指定簽章用的私鑰檔')
  if (!fs.existsSync(file)) throw new Error('LYRISLE_SIGNING_KEY 指定的檔案不存在')
  return file
}

/** 程式只接受用同一把私鑰簽的更新，公鑰一旦發布出去就不能換 */
function checkKey(key) {
  const pubkey = fs.readFileSync(`${key}.pub`, 'utf8').trim()
  const text = fs.readFileSync(CONFIG, 'utf8')
  const current = JSON.parse(text).plugins.updater.pubkey
  if (current === pubkey) return
  if (current) throw new Error('私鑰和 tauri.conf.json 的公鑰不是同一組，已安裝的版本會拒絕這次更新')
  fs.writeFileSync(CONFIG, text.replace('"pubkey": ""', () => `"pubkey": ${JSON.stringify(pubkey)}`))
  console.log('已把公鑰寫進 tauri.conf.json')
}

async function publishedVersion(url) {
  const res = await fetch(url, { cache: 'no-store', signal: AbortSignal.timeout(15000) })
  if (res.status === 404) return null // 第一次發布
  if (!res.ok) throw new Error(`${url} 回應 ${res.status}`)
  return (await res.json()).version
}

/** 安裝檔任何人都能下載，不能帶有這台電腦的使用者路徑或內部網路的位址 */
export function privateText(binary, home) {
  const text = binary.toString('latin1').toLowerCase()
  const paths = [home, home.replaceAll('\\', '/')].filter((p) => text.includes(p.toLowerCase()))
  return [...paths, ...new Set(text.match(/[a-z0-9-]+\.tail[0-9a-f]+\.ts\.net/g))]
}

/** 執行 git，回傳輸出 */
function git(...args) {
  const { status, stdout, stderr } = spawnSync('git', args, { cwd: ROOT, encoding: 'utf8' })
  if (status !== 0) throw new Error(`git ${args[0]} 失敗：${stderr}`)
  return stdout.trim()
}

/** 發布的程式要和 GitHub 上的原始碼一致 */
function checkSource() {
  if (git('status', '--porcelain')) throw new Error('還有沒 commit 的修改')
  git('fetch', 'origin', 'main')
  if (git('rev-parse', 'HEAD') !== git('rev-parse', 'origin/main')) throw new Error('目前的 commit 不是 origin/main，請先合併並更新')
}

async function main() {
  const { version } = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'))
  const cargo = fs.readFileSync(path.join(ROOT, 'src-tauri/Cargo.toml'), 'utf8').match(/^version = "(.+)"/m)[1]
  if (cargo !== version) throw new Error(`版本不一致：package.json 是 ${version}，Cargo.toml 是 ${cargo}`)
  const notes = Object.fromEntries(
    Object.entries(CHANGELOGS).map(([key, file]) => [key, notesFor(fs.readFileSync(path.join(ROOT, file), 'utf8'), version, file)]),
  )
  const key = signingKey()
  checkKey(key)
  checkSource()

  const manifestUrl = JSON.parse(fs.readFileSync(CONFIG, 'utf8')).plugins.updater.endpoints[0]
  const published = await publishedVersion(manifestUrl).catch((e) => {
    throw new Error(`連不到更新網址：${e.message}`)
  })
  if (published && !isNewer(version, published)) throw new Error(`GitHub 上已經是 ${published}，請先提高版本號`)

  run(process.execPath, ['--test'])
  run('cargo', ['test', '--workspace', '--locked'], { cwd: path.join(ROOT, 'src-tauri') })

  // 編譯時會把原始檔的完整路徑寫進執行檔
  const file = build({ ...process.env, RUSTFLAGS: `--remap-path-prefix=${os.homedir()}=home` })
  // 安裝檔裡的程式有壓縮過，要另外檢查
  for (const exe of [path.join(ROOT, 'src-tauri/target/release/lyrisle.exe'), file]) {
    const leaked = privateText(fs.readFileSync(exe), os.homedir())
    if (leaked.length) throw new Error(`${path.basename(exe)} 裡有不該公開的內容：${leaked.join('、')}`)
  }
  fs.rmSync(`${file}.sig`, { force: true }) // 確保等一下讀到的是這次的簽章
  tauri(['signer', 'sign', file], {
    env: {
      TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '', // 沒給這個變數的話會停下來等人輸入
      ...process.env,
      TAURI_SIGNING_PRIVATE_KEY: fs.readFileSync(key, 'utf8').trim(),
    },
  })

  const [folder, name] = [path.dirname(file), path.basename(file)]
  const manifest = {
    version,
    ...notes,
    pub_date: new Date().toISOString(),
    platforms: {
      'windows-x86_64': { signature: fs.readFileSync(`${file}.sig`, 'utf8').trim(), url: `https://github.com/${REPO}/releases/download/v${version}/${name}` },
    },
  }
  fs.writeFileSync(path.join(folder, 'latest.json'), JSON.stringify(manifest, null, 2))

  // gh 會先建草稿，兩個檔案都傳完才公開，客戶端不會抓到傳到一半的檔案
  run('gh', ['release', 'create', `v${version}`, name, 'latest.json', '--repo', REPO, '--title', version, '--notes', Object.values(notes).join('\n\n---\n\n'), '--latest'], { cwd: folder })
  for (let tries = 0; (await publishedVersion(manifestUrl).catch(() => null)) !== version; tries++) { // 斷線一次不算失敗
    if (tries === 6) throw new Error('上傳完成，但更新網址讀到的不是新版本')
    await new Promise((done) => setTimeout(done, 5000)) // 公開後要過一下才讀得到
  }
  console.log(`\n已發布 ${version}\n安裝檔：${manifest.platforms['windows-x86_64'].url}`)
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main().catch((e) => {
    console.error(`\n發布失敗：${e.message}`)
    process.exitCode = 1
  })
}
