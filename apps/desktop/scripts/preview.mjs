import { execFile } from 'node:child_process'
import { createServer } from 'vite'

const host = '127.0.0.1'
const port = Number(process.env.CLUMSIES_PREVIEW_PORT ?? 1421)
const bridge = process.env.CLUMSIES_PREVIEW_BRIDGE
if (!bridge || !process.env.CLUMSIES_PREVIEW_HOME) throw new Error('Run bun run preview:desktop')

function memory(req, res) {
  const address = `${host}:${port}`
  if (
    req.method !== 'POST' ||
    req.headers.host !== address ||
    req.headers.origin !== `http://${address}` ||
    req.headers['content-type'] !== 'application/json'
  ) {
    res.writeHead(403).end()
    return
  }
  const size = Number(req.headers['content-length'])
  if (!Number.isSafeInteger(size) || size <= 0 || size > 64 * 1024) {
    res.writeHead(413).end()
    return
  }
  const child = execFile(bridge, { maxBuffer: 8 * 1024 * 1024, timeout: 30000 }, (err, result) => {
    if (err) res.writeHead(400).end()
    else
      res
        .writeHead(200, { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' })
        .end(result)
  })
  child.stdin.on('error', () => child.kill())
  req.pipe(child.stdin)
}

const server = await createServer({
  cacheDir: 'node_modules/.vite-preview',
  optimizeDeps: { include: ['@tauri-apps/api/mocks', '@antv/g-svg'] },
  server: { host, port, strictPort: true, cors: false },
  plugins: [
    {
      name: 'desktop-preview',
      configureServer(vite) {
        vite.middlewares.use('/__preview/memory', memory)
      },
      transformIndexHtml() {
        return [
          {
            tag: 'script',
            attrs: { type: 'module', src: '/scripts/preview-client.js' },
            injectTo: 'head',
          },
        ]
      },
    },
  ],
})
await server.listen()
server.printUrls()
