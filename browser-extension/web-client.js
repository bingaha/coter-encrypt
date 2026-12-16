/**
 * Robot Cookie Bridge 网页端调用封装。
 *
 * 使用前提：
 * 1. 浏览器已安装并启用 Robot Cookie Bridge（固定 ID 见下方）。
 * 2. 当前页面来源已加入扩展设置页的“允许直接调用的网页来源”。
 *
 * 用法：
 *   await RobotCookieBridge.openWithCookies({
 *     targetUrl: 'https://example.com/',
 *     cookies: [{ name: 'SESSION', value: '...', domain: 'example.com' }],
 *     storageItems: [{ storage: 'sessionStorage', key: 'token', value: '...' }]
 *   })
 */
(function (global) {
  'use strict'

  const EXTENSION_ID = 'kiimpmmmlfdnlemajkknpbmhiaaijdjm'
  const RESPONSE_TIMEOUT_MS = 45000

  function getRuntime() {
    if (typeof chrome === 'undefined'
      || !chrome.runtime
      || typeof chrome.runtime.sendMessage !== 'function') {
      throw new Error('未检测到 Robot Cookie Bridge 扩展。请确认扩展已安装并启用，且当前网页来源已加入扩展设置。')
    }
    return chrome.runtime
  }

  function createRequestId() {
    if (global.crypto?.randomUUID) {
      return `web-${global.crypto.randomUUID()}`
    }
    return `web-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
  }

  function send(message) {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        reject(new Error('等待扩展响应超时'))
      }, RESPONSE_TIMEOUT_MS)

      try {
        getRuntime().sendMessage(EXTENSION_ID, message, (response) => {
          clearTimeout(timer)
          const runtimeError = chrome.runtime.lastError

          if (runtimeError) {
            const text = runtimeError.message || String(runtimeError)
            if (/Receiving end does not exist|Could not establish connection/i.test(text)) {
              reject(new Error('未连接到 Robot Cookie Bridge：请确认扩展已安装并启用，且当前网页来源已在扩展设置中授权。'))
              return
            }
            reject(new Error(text))
            return
          }

          if (!response) {
            reject(new Error('扩展没有返回结果'))
            return
          }

          resolve(response)
        })
      } catch (error) {
        clearTimeout(timer)
        reject(error)
      }
    })
  }

  function ping() {
    return send({ type: 'ping' })
  }

  async function isAvailable() {
    try {
      const result = await ping()
      return Boolean(result?.ok)
    } catch {
      return false
    }
  }

  function openWithCookies(options = {}) {
    const targetUrl = String(options.targetUrl || '')
    if (!targetUrl.startsWith('http://') && !targetUrl.startsWith('https://')) {
      return Promise.reject(new Error('targetUrl 必须是 http/https 地址'))
    }

    return send({
      type: 'openWithCookies',
      requestId: options.requestId || createRequestId(),
      targetUrl,
      cookies: Array.isArray(options.cookies) ? options.cookies : [],
      storageItems: Array.isArray(options.storageItems) ? options.storageItems : [],
      token: options.token || ''
    })
  }

  global.RobotCookieBridge = {
    extensionId: EXTENSION_ID,
    ping,
    isAvailable,
    openWithCookies
  }
})(typeof window !== 'undefined' ? window : globalThis)
