// 从未写入 allowedWebOrigins 时使用。本地开发来源不在此列表中。
const DEFAULT_ALLOWED_ORIGINS = [
  'https://work.yunsheng.cn',
  'https://webdaily.yunsheng.cn'
]
const DEFAULT_WEB_TOKEN = ''

const extensionIdEl = document.getElementById('extensionId')
const originsEl = document.getElementById('origins')
const tokenEl = document.getElementById('token')
const statusEl = document.getElementById('status')
const saveButton = document.getElementById('save')
const resetButton = document.getElementById('reset')

function setStatus(message, isError = false) {
  statusEl.textContent = message
  statusEl.classList.toggle('error', isError)
}

function normalizeOrigin(value) {
  try {
    const url = new URL(String(value).trim())
    if (url.protocol !== 'http:' && url.protocol !== 'https:') {
      return ''
    }
    return url.origin
  } catch {
    return ''
  }
}

function parseOrigins(text) {
  const origins = []
  const invalid = []

  for (const line of String(text || '').split(/\r?\n/)) {
    const value = line.trim()
    if (!value) {
      continue
    }

    const origin = normalizeOrigin(value)
    if (!origin) {
      invalid.push(value)
      continue
    }

    if (!origins.includes(origin)) {
      origins.push(origin)
    }
  }

  return { origins, invalid }
}

async function loadOptions() {
  extensionIdEl.textContent = chrome.runtime.id

  // 对象参数只在键不存在时填默认值；已保存的空数组会原样返回，不会被默认来源填上。
  const stored = await chrome.storage.local.get({
    allowedWebOrigins: DEFAULT_ALLOWED_ORIGINS,
    webBridgeToken: DEFAULT_WEB_TOKEN
  })

  originsEl.value = Array.isArray(stored.allowedWebOrigins)
    ? stored.allowedWebOrigins.join('\n')
    : ''
  tokenEl.value = typeof stored.webBridgeToken === 'string'
    ? stored.webBridgeToken
    : ''
}

async function saveOptions() {
  const { origins, invalid } = parseOrigins(originsEl.value)

  if (invalid.length > 0) {
    setStatus(`以下来源格式不正确：${invalid.join('、')}`, true)
    return
  }

  await chrome.storage.local.set({
    allowedWebOrigins: origins,
    webBridgeToken: tokenEl.value.trim()
  })

  originsEl.value = origins.join('\n')
  setStatus('已保存。已打开的网页需要刷新后才会使用新配置。')
}

async function resetOptions() {
  await chrome.storage.local.set({
    allowedWebOrigins: DEFAULT_ALLOWED_ORIGINS,
    webBridgeToken: DEFAULT_WEB_TOKEN
  })
  await loadOptions()
  setStatus('已恢复默认：允许 https://work.yunsheng.cn 和 https://webdaily.yunsheng.cn。')
}

saveButton.addEventListener('click', () => {
  saveOptions().catch((error) => {
    setStatus(error?.message || String(error), true)
  })
})

resetButton.addEventListener('click', () => {
  resetOptions().catch((error) => {
    setStatus(error?.message || String(error), true)
  })
})

loadOptions().catch((error) => {
  setStatus(error?.message || String(error), true)
})
