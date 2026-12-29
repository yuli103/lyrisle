// 打包安裝檔：先做出 NSIS 安裝檔，再包進自己畫的安裝程式（src-tauri/crates/setup）。
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { writeLicenses } from './licenses.js'

export const ROOT = path.join(import.meta.dirname, '..')
const TAURI = path.join(ROOT, 'node_modules/@tauri-apps/cli/tauri.js')

export function run(command, args, options = {}) {
  const { status, error } = spawnSync(command, args, { cwd: ROOT, stdio: 'inherit', ...options })
  if (error) throw error
  if (status !== 0) throw new Error(`${path.basename(command)} ${args[0]} 失敗（代碼 ${status}）`)
}

export const tauri = (args, options) => run(process.execPath, [TAURI, ...args], options)

/** 安裝檔裡附的授權說明，裝好後在安裝資料夾的 licenses 裡。路徑從 src-tauri 算起 */
export const NOTICES = {
  '../LICENSE': 'licenses/LICENSE.txt',
  '../THIRD_PARTY_NOTICES.md': 'licenses/THIRD_PARTY_NOTICES.md',
  '../FONTS.md': 'licenses/FONTS.md',
  'target/licenses/RUST-PACKAGES.txt': 'licenses/RUST-PACKAGES.txt',
}

/** 回傳安裝檔的位置 */
export function build(env = process.env) {
  const { version } = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'))
  const target = path.join(ROOT, 'src-tauri/target/release')
  const { missing } = writeLicenses(path.join(ROOT, 'src-tauri/target/licenses/RUST-PACKAGES.txt'))
  for (const m of missing) console.warn(`沒有附授權全文的套件：${m.title}`)
  // 授權檔打包時才產生，所以不寫在 tauri.conf.json，平常開發才不會找不到檔案
  const extra = path.join(ROOT, 'src-tauri/target/licenses/bundle.json')
  fs.writeFileSync(extra, JSON.stringify({ bundle: { resources: { 'fonts/*': 'fonts/', ...NOTICES } } }))
  tauri(['build', '--config', extra, '--', '--locked'], { env })
  const payload = path.join(target, `bundle/nsis/Lyrisle_${version}_x64-setup.exe`)
  run('cargo', ['build', '--release', '--locked', '-p', 'setup'], {
    cwd: path.join(ROOT, 'src-tauri'),
    env: { ...env, SETUP_PAYLOAD: payload },
  })
  const folder = path.join(target, 'installer')
  const file = path.join(folder, `lyrisle_${version}_x64-setup.exe`)
  fs.mkdirSync(folder, { recursive: true })
  fs.copyFileSync(path.join(target, 'setup.exe'), file)
  return file
}

if (process.argv[1] === fileURLToPath(import.meta.url)) console.log(`\n安裝檔：${build()}`)
