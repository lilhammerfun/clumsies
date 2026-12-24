import { mockIPC } from '@tauri-apps/api/mocks'

document.title = 'Clumsies 预览'
document.documentElement.dataset.preview = 'true'
mockIPC(async (name, payload) => {
  if (name !== 'memory') throw new Error('请在桌面客户端中使用此功能。')
  if (payload.request.command.op === 'check_model')
    throw new Error('请在桌面客户端中测试模型连接。')
  const response = await fetch('/__preview/memory', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload.request),
  })
  if (!response.ok) throw new Error('无法连接示例库，请重新启动预览。')
  const reply = await response.json()
  if ('Err' in reply) throw reply.Err
  // An already running graph preview may predate the desktop model form.
  if (payload.request.command.op === 'status' && reply.Ok.memory_space)
    return { model: null, ...reply.Ok }
  return reply.Ok
})
