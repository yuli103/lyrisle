import assert from 'node:assert/strict'
import fs from 'node:fs'
import test from 'node:test'
import { NOTICES } from '../scripts/build.js'
import { borrow, compose, shipped } from '../scripts/licenses.js'
import { isNewer, notesFor, privateText, REPO, signingKey } from '../scripts/release.js'

test('更新內容只取這一版，沒寫就不能發布', () => {
  const log = '# 更新紀錄\r\n\r\n## 1.10.0\r\n\r\n- 新的\r\n\r\n## 1.1.0\r\n\r\n- 舊的\r\n\r\n## 1.0.0\r\n'
  assert.equal(notesFor(log, '1.10.0'), '- 新的')
  assert.equal(notesFor(log, '1.1.0'), '- 舊的')
  assert.throws(() => notesFor(log, '1.0.0'))
  assert.throws(() => notesFor(log, '2.0.0'))
})

test('三種語言的更新紀錄寫的是同樣的版本和項目', () => {
  // 少寫一種，那個語言的使用者會看到中文或空白
  const items = (file) => {
    const text = fs.readFileSync(new URL(`../${file}`, import.meta.url), 'utf8')
    return new Map(text.replaceAll('\r\n', '\n').split(/^## /m).slice(1).map((s) => [s.split('\n', 1)[0].trim(), s.match(/^- /gm)?.length]))
  }
  const [zh, en, ja] = ['CHANGELOG.md', 'CHANGELOG.en.md', 'CHANGELOG.ja.md'].map(items)
  assert.ok(en.size > 0)
  assert.deepEqual([...en], [...ja])
  for (const [version, count] of en) assert.equal(zh.get(version), count, version)
})

test('版本號照數字比較，相同或較舊的不能發布', () => {
  // 客戶端只會往上更新，發布較舊的版本等於沒有人收得到
  assert.ok(isNewer('1.10.0', '1.9.9'))
  assert.ok(isNewer('2.0.0', '1.99.0'))
  assert.ok(!isNewer('1.1.0', '1.1.0'))
  assert.ok(!isNewer('1.1.0', '1.1.1'))
  assert.throws(() => isNewer('1.1', '1.0.0'))
})

test('執行檔帶有個人路徑或內部網址就不能發布', () => {
  // 安裝檔一公開就收不回來，所以寧可擋下來
  const home = 'C:\\Users\\someone'
  const check = (text) => privateText(Buffer.from(`\0\0${text}\0`), home)
  assert.equal(check('C:\\Users\\someone\\.cargo\\registry').length, 1)
  assert.equal(check('c:/users/someone/project').length, 1)
  assert.deepEqual(check('https://box.tail12ab34.ts.net/x'), ['box.tail12ab34.ts.net'])
  assert.deepEqual(check('home\\.cargo\\registry https://github.com'), [])
})

test('上傳的地方就是程式檢查更新的地方', () => {
  // 兩邊不一致時發布會成功，但沒有人收得到更新
  const config = JSON.parse(fs.readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
  assert.deepEqual(config.plugins.updater.endpoints, [`https://github.com/${REPO}/releases/latest/download/latest.json`])
})

test('每種語言的說明頁都點得到其他語言，連結的檔案也都在', () => {
  const root = new URL('../', import.meta.url)
  const readmes = fs.readdirSync(root).filter((n) => /^README.*\.md$/.test(n))
  assert.equal(readmes.length, 3)
  for (const name of readmes) {
    const text = fs.readFileSync(new URL(name, root), 'utf8').replaceAll('\r\n', '\n')
    const first = text.split('\n', 1)[0]
    for (const other of readmes) assert.equal(first.includes(`](${other})`), other !== name, `${name} → ${other}`)
    const local = [...text.matchAll(/\]\((?!https?:)([^)]+)\)|<img src="([^"]+)"/g)].map((m) => m[1] ?? m[2])
    for (const file of local) assert.ok(fs.existsSync(new URL(file, root)), `${name} 連到不存在的 ${file}`)
    for (const file of ['LICENSE', 'CONTRIBUTING.md', 'THIRD_PARTY_NOTICES.md']) assert.ok(local.includes(file), `${name} 沒有連到 ${file}`)
    assert.ok(text.includes(`https://github.com/${REPO}/releases`))
  }
})

test('沒指定私鑰就不能發布', () => {
  // 用錯或沒有私鑰，已安裝的版本會拒絕更新
  assert.throws(() => signingKey({}), /LYRISLE_SIGNING_KEY/)
  assert.throws(() => signingKey({ LYRISLE_SIGNING_KEY: 'no-such-file' }), /LYRISLE_SIGNING_KEY/)
})

test('授權全文涵蓋編進執行檔的套件，相同的只放一次', () => {
  const dep = (pkg, kind = null) => ({ pkg, dep_kinds: [{ kind }] })
  const node = (id, ...deps) => ({ id, deps })
  const pkg = (id, license = 'MIT', repository = null) => ({ id, name: id, version: '1.0.0', license, repository })
  const list = shipped({
    workspace_members: ['app'],
    packages: [pkg('app'), pkg('c'), pkg('b'), pkg('a'), pkg('builder'), pkg('tester')],
    resolve: { nodes: [node('app', dep('b'), dep('builder', 'build'), dep('tester', 'dev')), node('b', dep('a'), dep('c')), node('a'), node('c'), node('builder'), node('tester')] },
  })
  assert.deepEqual(list.map((p) => p.name), ['a', 'b', 'c'])

  const filled = borrow([
    { ...pkg('a', 'BSD', 'repo'), texts: ['甲的授權'] },
    { ...pkg('b', 'BSD', 'repo'), texts: [] },
    { ...pkg('c', 'MIT', 'other'), texts: [] },
    { ...pkg('d', 'BSD', 'other'), texts: [] },
  ])
  const { text, missing } = compose(filled)
  assert.equal(text.split('甲的授權').length, 2)
  assert.match(text, /a 1\.0\.0 \(BSD\)\nb 1\.0\.0 \(BSD\)/)
  assert.match(text, /Copyright \(c\) the c authors \(other\)/)
  // 別的專案的 BSD 有別人的著作權聲明，不能拿來用
  assert.deepEqual(missing.map((m) => m.title), ['d 1.0.0 (BSD)'])
})

test('安裝檔附的授權檔案都在', () => {
  for (const file of Object.keys(NOTICES).filter((f) => !f.startsWith('target/'))) {
    assert.ok(fs.existsSync(new URL(`../src-tauri/${file}`, import.meta.url)), file)
  }
})
