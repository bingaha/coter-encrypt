function cookieUrl(targetUrl, cookie) {
  if (cookie?.url && String(cookie.url).startsWith('http')) {
    return String(cookie.url)
  }

  const target = new URL(targetUrl)
  const path = cookie.path || '/'
  const normalizedPath = path.startsWith('/') ? path : `/${path}`
  // chrome.cookies.set 要求 url 的 host 与 domain 一致；有 domain 时按 domain 构造 url
  const host = cookie.domain
    ? String(cookie.domain).trim().replace(/^\./, '')
    : target.host

  return `${cookie.secure ? 'https:' : target.protocol}//${host}${normalizedPath}`
}

function normalizeHostname(hostname) {
  return String(hostname || '').trim().toLowerCase().replace(/^\./, '')
}

function isIpAddress(hostname) {
  return /^(\d{1,3}\.){3}\d{1,3}$/.test(hostname) || hostname.includes(':')
}

function domainMatchesHostname(cookieDomain, targetHostname) {
  const domain = normalizeHostname(cookieDomain)
  const hostname = normalizeHostname(targetHostname)

  if (!domain || !hostname) {
    return false
  }

  return domain === hostname || hostname.endsWith(`.${domain}`)
}

function hostnameMatchesCookieDomain(hostname, cookieDomain) {
  const normalizedHostname = normalizeHostname(hostname)
  const domain = normalizeHostname(cookieDomain)

  if (!normalizedHostname || !domain) {
    return false
  }

  return normalizedHostname === domain || normalizedHostname.endsWith(`.${domain}`)
}

function candidateCookieUrls(targetUrl) {
  const target = new URL(targetUrl)
  const base = `${target.hostname}${target.port ? `:${target.port}` : ''}`

  return [
    `https://${base}/`,
    `http://${base}/`
  ]
}

function removeCookie(details) {
  return new Promise((resolve, reject) => {
    chrome.cookies.remove(details, (removed) => {
      const runtimeError = chrome.runtime.lastError

      if (runtimeError) {
        reject(new Error(runtimeError.message))
        return
      }

      resolve(removed)
    })
  })
}

async function clearCookiesForTarget(targetUrl) {
  const target = new URL(targetUrl)
  const hostname = normalizeHostname(target.hostname)
  const relatedCookies = new Map()

  for (const url of candidateCookieUrls(targetUrl)) {
    const cookies = await chrome.cookies.getAll({ url })

    for (const cookie of cookies) {
      if (!domainMatchesHostname(cookie.domain, hostname)) {
        continue
      }

      const key = [
        cookie.storeId || '',
        cookie.name,
        cookie.domain,
        cookie.path,
        cookie.secure ? 'secure' : 'plain'
      ].join('\n')
      relatedCookies.set(key, cookie)
    }
  }

  const targetParts = hostname.split('.').filter(Boolean)
  const domainFilters = [hostname]

  if (!isIpAddress(hostname) && targetParts.length > 1) {
    for (let index = 1; index < targetParts.length - 1; index += 1) {
      domainFilters.push(targetParts.slice(index).join('.'))
    }
  }

  for (const domain of domainFilters) {
    const cookies = await chrome.cookies.getAll({ domain })

    for (const cookie of cookies) {
      if (!hostnameMatchesCookieDomain(hostname, cookie.domain)) {
        continue
      }

      const key = [
        cookie.storeId || '',
        cookie.name,
        cookie.domain,
        cookie.path,
        cookie.secure ? 'secure' : 'plain'
      ].join('\n')
      relatedCookies.set(key, cookie)
    }
  }

  const errors = []
  let cleared = 0

  for (const cookie of relatedCookies.values()) {
    try {
      const protocol = cookie.secure ? 'https:' : target.protocol
      const path = cookie.path || '/'
      const normalizedPath = path.startsWith('/') ? path : `/${path}`
      const url = `${protocol}//${target.host}${normalizedPath}`
      const removed = await removeCookie({
        url,
        name: cookie.name,
        storeId: cookie.storeId
      })

      if (removed) {
        cleared += 1
      }
    } catch (error) {
      errors.push(`${cookie.name}: ${error?.message || String(error)}`)
    }
  }

  return { cleared, errors }
}

async function setCookie(targetUrl, cookie) {
  if (!cookie || !cookie.name || cookie.value === undefined) {
    throw new Error('Cookie 缺少 name 或 value')
  }

  const url = cookieUrl(targetUrl, cookie)
  const details = {
    url,
    name: String(cookie.name),
    value: String(cookie.value),
    path: cookie.path || '/',
    secure: cookie.secure !== false,
    httpOnly: Boolean(cookie.httpOnly)
  }

  if (cookie.domain) {
    details.domain = String(cookie.domain).trim().replace(/^\./, '')
  }

  if (cookie.expirationDate !== undefined && cookie.expirationDate !== null) {
    details.expirationDate = Number(cookie.expirationDate)
  }

  if (cookie.sameSite) {
    details.sameSite = cookie.sameSite
  }

  return new Promise((resolve, reject) => {
    chrome.cookies.set(details, (result) => {
      const runtimeError = chrome.runtime.lastError
      if (runtimeError) {
        reject(new Error(`${runtimeError.message} (url=${url}, domain=${details.domain || ''})`))
        return
      }
      if (!result) {
        reject(new Error(`cookies.set 返回空 (url=${url}, domain=${details.domain || ''})`))
        return
      }
      resolve(result)
    })
  })
}

const MAX_COOKIES = 200
const MAX_STORAGE_ITEMS = 100
const MAX_COOKIE_NAME_LENGTH = 256
const MAX_COOKIE_VALUE_LENGTH = 16384
const MAX_STORAGE_KEY_LENGTH = 512
const MAX_STORAGE_VALUE_LENGTH = 512 * 1024
const MAX_REQUEST_BYTES = 2 * 1024 * 1024
// 从未写入 allowedWebOrigins 时使用。本地开发来源不在此列表中。
const DEFAULT_ALLOWED_ORIGINS = [
  'https://work.yunsheng.cn',
  'https://webdaily.yunsheng.cn'
]

function failureResult(requestId, message) {
  return {
    type: 'openWithCookiesResult',
    requestId,
    ok: false,
    written: 0,
    cleared: 0,
    errors: [message]
  }
}

function normalizeOrigin(value) {
  try {
    const url = new URL(String(value))
    if (url.protocol !== 'http:' && url.protocol !== 'https:') {
      return ''
    }
    return url.origin
  } catch {
    return ''
  }
}

function isOriginAllowed(origin, allowedOrigins) {
  const normalized = normalizeOrigin(origin)
  if (!normalized) {
    return false
  }
  return allowedOrigins.some((item) => normalizeOrigin(item) === normalized)
}

function senderOrigin(sender) {
  if (sender?.origin && sender.origin !== 'null') {
    return normalizeOrigin(sender.origin)
  }
  if (sender?.url) {
    return normalizeOrigin(sender.url)
  }
  return ''
}

async function getWebConfig() {
  // 对象参数只在键不存在时填默认值；已保存的空数组会原样返回，不会被默认来源填上。
  const stored = await chrome.storage.local.get({
    allowedWebOrigins: DEFAULT_ALLOWED_ORIGINS,
    webBridgeToken: ''
  })

  return {
    allowedWebOrigins: Array.isArray(stored.allowedWebOrigins)
      ? stored.allowedWebOrigins
      : [],
    webBridgeToken: typeof stored.webBridgeToken === 'string'
      ? stored.webBridgeToken
      : ''
  }
}

function validateRequestPayload(payload) {
  if (payload?.type !== 'openWithCookies') {
    throw new Error('消息类型不支持')
  }

  const targetUrl = String(payload.targetUrl || '')
  if (!targetUrl.startsWith('http://') && !targetUrl.startsWith('https://')) {
    throw new Error('目标地址不合法')
  }

  const cookies = Array.isArray(payload.cookies) ? payload.cookies : []
  const storageItems = Array.isArray(payload.storageItems) ? payload.storageItems : []

  // 只有最终地址时也允许打开。Cookie、存储、查询参数是否至少有一项，由服务端先判断。
  if (cookies.length > MAX_COOKIES) {
    throw new Error(`Cookie 数量超过上限 ${MAX_COOKIES}`)
  }

  if (storageItems.length > MAX_STORAGE_ITEMS) {
    throw new Error(`存储规则数量超过上限 ${MAX_STORAGE_ITEMS}`)
  }

  for (const cookie of cookies) {
    if (!cookie || typeof cookie !== 'object') {
      throw new Error('Cookie 项格式不正确')
    }

    const name = String(cookie.name || '')
    const value = cookie.value === undefined || cookie.value === null
      ? ''
      : String(cookie.value)

    if (!name || name.length > MAX_COOKIE_NAME_LENGTH) {
      throw new Error('Cookie name 为空或过长')
    }
    if (value.length > MAX_COOKIE_VALUE_LENGTH) {
      throw new Error(`Cookie ${name} 的 value 过长`)
    }
  }

  for (const item of storageItems) {
    if (!item || typeof item !== 'object') {
      throw new Error('存储规则格式不正确')
    }
    if (item.storage !== 'sessionStorage' && item.storage !== 'localStorage') {
      throw new Error('存储类型仅支持 sessionStorage / localStorage')
    }
    if (!item.key || String(item.key).length > MAX_STORAGE_KEY_LENGTH) {
      throw new Error('存储 key 为空或过长')
    }
    if (item.value === undefined || item.value === null
      || String(item.value).length > MAX_STORAGE_VALUE_LENGTH) {
      throw new Error('存储 value 为空或过长')
    }
  }

  if (JSON.stringify(payload).length > MAX_REQUEST_BYTES) {
    throw new Error('请求数据过大')
  }
}

async function writeCookiesAndOpen(payload, sender) {
  validateRequestPayload(payload)

  const targetUrl = String(payload.targetUrl)
  const cookies = Array.isArray(payload.cookies) ? payload.cookies : []
  const storageItems = Array.isArray(payload.storageItems) ? payload.storageItems : []

  const errors = []
  let written = 0
  let cleared = 0

  // 1. 先清目标站，再清各 Cookie 声明的写入域（如 gateway.yunsheng.cn）
  const clearUrls = new Set([targetUrl])
  for (const cookie of cookies) {
    const setUrl = cookieUrl(targetUrl, cookie)
    if (setUrl) {
      clearUrls.add(setUrl)
    }
  }

  for (const clearUrl of clearUrls) {
    try {
      const clearResult = await clearCookiesForTarget(clearUrl)
      cleared += clearResult.cleared
      errors.push(...clearResult.errors.map((message) => `清理 Cookie 失败: ${message}`))
    } catch (error) {
      errors.push(`清理 Cookie 失败: ${error?.message || String(error)}`)
    }
  }

  for (const cookie of cookies) {
    try {
      await setCookie(targetUrl, cookie)
      written += 1
    } catch (error) {
      errors.push(`${cookie?.name || 'unknown'}: ${error?.message || String(error)}`)
    }
  }

  if (cookies.length > 0 && written === 0) {
    throw new Error(errors.length ? errors.join('; ') : '没有 Cookie 写入成功')
  }

  // 跳转前记下待办。页面一开始加载时再写入，避免先打开再补存储。
  await dropExpiredPendingStorage()
  if (storageItems.length > 0) {
    await rememberPendingStorage(storageOrigin(targetUrl), storageItems)
  }

  await chrome.tabs.create({ url: targetUrl, active: true })

  return {
    type: 'openWithCookiesResult',
    requestId: payload.requestId,
    ok: errors.length === 0,
    written,
    cleared,
    errors
  }
}

async function handleExternalOpen(message, sender) {
  const requestId = message.requestId
    || `web-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`

  try {
    const origin = senderOrigin(sender)
    if (!origin) {
      throw new Error('无法识别请求来源')
    }

    const config = await getWebConfig()
    if (!isOriginAllowed(origin, config.allowedWebOrigins)) {
      throw new Error(`当前网页来源未授权: ${origin}`)
    }

    if (config.webBridgeToken && String(message.token || '') !== config.webBridgeToken) {
      throw new Error('调用令牌不正确')
    }

    return await writeCookiesAndOpen({ ...message, requestId }, sender)
  } catch (error) {
    return failureResult(requestId, error?.message || String(error))
  }
}

async function handlePing(sender) {
  try {
    const origin = senderOrigin(sender)
    if (!origin) {
      return { ok: false, error: '无法识别请求来源' }
    }

    const config = await getWebConfig()
    if (!isOriginAllowed(origin, config.allowedWebOrigins)) {
      return { ok: false, error: `当前网页来源未授权: ${origin}` }
    }

    return {
      ok: true,
      extensionId: chrome.runtime.id,
      version: chrome.runtime.getManifest().version,
      origin
    }
  } catch (error) {
    return { ok: false, error: error?.message || String(error) }
  }
}

// 场景一：桌面程序通过本地 WebSocket -> content script -> 这里
chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
  if (message?.type !== 'openWithCookies') {
    return false
  }

  writeCookiesAndOpen(message, sender)
    .then((result) => sendResponse(result))
    .catch((error) => {
      sendResponse(failureResult(
        message.requestId,
        error?.message || String(error)
      ))
    })

  return true
})

// 场景二：浏览器页面直接调用 chrome.runtime.sendMessage(扩展ID, ...)
if (chrome.runtime.onMessageExternal) {
  chrome.runtime.onMessageExternal.addListener((message, sender, sendResponse) => {
    if (message?.type === 'ping') {
      handlePing(sender).then((result) => sendResponse(result))
      return true
    }

    if (message?.type !== 'openWithCookies') {
      return false
    }

    handleExternalOpen(message, sender)
      .then((result) => sendResponse(result))
      .catch((error) => {
        sendResponse(failureResult(
          message.requestId,
          error?.message || String(error)
        ))
      })

    return true
  })
}

if (chrome.action?.onClicked) {
  chrome.action.onClicked.addListener(() => {
    chrome.runtime.openOptionsPage()
  })
}

const PENDING_STORAGE_KEY = 'openHallPendingStorage'
const PENDING_STORAGE_TTL = 30000

let pendingStorageChain = Promise.resolve()

function withPendingStorageLock(task) {
  const run = pendingStorageChain.then(task, task)
  pendingStorageChain = run.then(() => undefined, () => undefined)
  return run
}

function storageOrigin(targetUrl) {
  try {
    const url = new URL(targetUrl)
    if (url.protocol !== 'http:' && url.protocol !== 'https:') {
      return ''
    }
    return url.origin
  } catch {
    return ''
  }
}

function pendingStorageFresh(list, now) {
  if (!Array.isArray(list)) {
    return []
  }
  return list.filter((entry) => {
    return entry
      && typeof entry.origin === 'string'
      && typeof entry.createdAt === 'number'
      && now - entry.createdAt <= PENDING_STORAGE_TTL
      && Array.isArray(entry.items)
  })
}

function readPendingStorage() {
  return chrome.storage.session.get(PENDING_STORAGE_KEY).then((data) => data[PENDING_STORAGE_KEY])
}

function writePendingStorage(list) {
  return chrome.storage.session.set({ [PENDING_STORAGE_KEY]: list })
}

function dropExpiredPendingStorage() {
  return withPendingStorageLock(async () => {
    const current = await readPendingStorage()
    const fresh = pendingStorageFresh(current, Date.now())
    const currentLength = Array.isArray(current) ? current.length : 0
    if (fresh.length !== currentLength) {
      await writePendingStorage(fresh)
    }
    return fresh
  })
}

function rememberPendingStorage(origin, items) {
  return withPendingStorageLock(async () => {
    const fresh = pendingStorageFresh(await readPendingStorage(), Date.now())
    const next = fresh.filter((entry) => entry.origin !== origin)
    next.push({
      origin,
      createdAt: Date.now(),
      items
    })
    await writePendingStorage(next)
  })
}

function applyStorageInPage(items) {
  for (const item of items) {
    if (!item || (item.storage !== 'sessionStorage' && item.storage !== 'localStorage')) {
      continue
    }
    const key = item.key == null ? '' : String(item.key)
    if (!key) {
      continue
    }
    const value = item.value == null ? '' : String(item.value)
    if (item.storage === 'sessionStorage') {
      sessionStorage.setItem(key, value)
    } else {
      localStorage.setItem(key, value)
    }
  }
}

function applyPendingStorageForNavigation(details) {
  if (!details || details.frameId !== 0) {
    return
  }
  const origin = storageOrigin(details.url)
  if (!origin) {
    return
  }
  withPendingStorageLock(async () => {
    const current = await readPendingStorage()
    const fresh = pendingStorageFresh(current, Date.now())
    const matched = fresh.find((entry) => entry.origin === origin)
    const rest = fresh.filter((entry) => entry !== matched)
    if (!matched) {
      const currentLength = Array.isArray(current) ? current.length : 0
      if (fresh.length !== currentLength) {
        await writePendingStorage(fresh)
      }
      return
    }
    await chrome.scripting.executeScript({
      target: { tabId: details.tabId },
      world: 'MAIN',
      injectImmediately: true,
      func: applyStorageInPage,
      args: [matched.items]
    })
    await writePendingStorage(rest)
  }).catch(() => undefined)
}

if (chrome.webNavigation?.onCommitted) {
  chrome.webNavigation.onCommitted.addListener(applyPendingStorageForNavigation)
}

dropExpiredPendingStorage().catch(() => undefined)
