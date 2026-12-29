// 打包安裝檔：先做出 NSIS 安裝檔，再包進自己畫的安裝程式（src-tauri/crates/setup）。
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

export const ROOT = path.join(import.meta.dirname, '..')
const TAURI = path.join(ROOT, 'node_modules/@tauri-apps/cli/tauri.js')

export function run(command, args, options = {}) {
  const { status, error } = spawnSync(command, args, { cwd: ROOT, stdio: 'inherit', ...options })
  if (error) throw error
  if (status !== 0) throw new Error(`${path.basename(command)} ${args[0]} 失敗（代碼 ${status}）`)
}

export const tauri = (args, options) => run(process.execPath, [TAURI, ...args], options)

/** 回傳安裝檔的位置 */
export function build(env = process.env) {
  const { version } = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'))
  const target = path.join(ROOT, 'src-tauri/target/release')
  tauri(['build', '--', '--locked'], { env })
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
