import { computed, ref } from 'vue'
import { invokeApi } from '@/api/tauriClient'

export const SYSTEM_DEFAULT_BROWSER_ID = 'default'

const LEGACY_LIST_KEY = 'settings.localBrowsers'
const LEGACY_SINGLE_KEY = 'settings.localBrowser'

export const browsers = ref([])
export const lastSelectedBrowserId = ref(SYSTEM_DEFAULT_BROWSER_ID)

let loadPromise = null

function readJson(key) {
  try {
    return JSON.parse(localStorage.getItem(key))
  } catch {
    return null
  }
}

function normalizeBrowser(browser = {}) {
  return {
    id: String(browser.id || '').trim(),
    name: String(browser.name || '').trim(),
    executable: String(browser.executable || '').trim(),
    profile: String(browser.profile || '').trim(),
    port: Number(browser.port) || 0
  }
}

function readLegacyBrowsers() {
  const saved = readJson(LEGACY_LIST_KEY)
  if (Array.isArray(saved)) {
    return saved.map((item, index) => {
      const browser = normalizeBrowser(item)
      return {
        ...browser,
        id: browser.id || `legacy-${index + 1}`,
        name: browser.name || `浏览器 ${index + 1}`,
        port: browser.port || 9222
      }
    })
  }

  const legacy = readJson(LEGACY_SINGLE_KEY)
  if (legacy && typeof legacy === 'object' && !Array.isArray(legacy)) {
    const defaults = defaultBrowsers()[0]
    const browser = normalizeBrowser(legacy)
    return [{
      ...defaults,
      ...browser,
      id: 'initial',
      name: browser.name || '原本地浏览器',
      executable: browser.executable || defaults.executable,
      profile: browser.profile || defaults.profile,
      port: browser.port || 9222
    }]
  }

  return null
}

function defaultBrowsers() {
  return [{
    id: 'initial',
    name: '乌兰察布公积金',
    executable: '/opt/google/chrome-for-testing-linux64-149/chrome',
    profile: '~/.bfa/profiles/乌兰察布公积金',
    port: 9222
  }]
}

function applyConfig(config) {
  const list = Array.isArray(config?.browsers)
    ? config.browsers.map(normalizeBrowser).filter(browser => browser.id)
    : []
  browsers.value = list
  const last = config?.lastSelectedBrowserId
  lastSelectedBrowserId.value = last && list.some(browser => browser.id === last)
    ? last
    : SYSTEM_DEFAULT_BROWSER_ID
}

/**
 * 首次加载本地浏览器配置：优先读取 Rust 持久化文件；
 * 文件不存在时迁移旧 localStorage 配置，否则写入示例配置。
 */
export function ensureLocalBrowsersLoaded() {
  if (!loadPromise) {
    loadPromise = (async () => {
      const response = await invokeApi('load_local_browsers')
      if (response.data) {
        applyConfig(response.data)
        return
      }

      const legacy = readLegacyBrowsers()
      const initial = legacy ?? defaultBrowsers()
      const legacyLastId = localStorage.getItem(`${LEGACY_LIST_KEY}.last`) || ''
      const saved = await invokeApi('save_local_browsers', {
        config: {
          browsers: initial,
          lastSelectedBrowserId: initial.some(browser => browser.id === legacyLastId)
            ? legacyLastId
            : null
        }
      })
      applyConfig(saved.data)
      localStorage.removeItem(LEGACY_LIST_KEY)
      localStorage.removeItem(LEGACY_SINGLE_KEY)
      localStorage.removeItem(`${LEGACY_LIST_KEY}.last`)
    })().catch((error) => {
      loadPromise = null
      throw error
    })
  }
  return loadPromise
}

export const browserPickerOptions = computed(() => [
  { label: '系统默认浏览器', value: SYSTEM_DEFAULT_BROWSER_ID },
  ...browsers.value.map(browser => ({
    label: `${browser.name} · ${browser.port}`,
    value: browser.id
  }))
])
export function findBrowser(id) {
  return browsers.value.find(browser => browser.id === id) || null
}

export function normalizeBrowserSelection(id) {
  if (!id || id === SYSTEM_DEFAULT_BROWSER_ID) {
    return SYSTEM_DEFAULT_BROWSER_ID
  }
  return browsers.value.some(browser => browser.id === id)
    ? id
    : SYSTEM_DEFAULT_BROWSER_ID
}

export function browserTargetId(id) {
  const value = String(id || '').trim()
  return !value || value === SYSTEM_DEFAULT_BROWSER_ID ? null : value
}

export function browserDisplayName(id) {
  if (!id || id === SYSTEM_DEFAULT_BROWSER_ID) {
    return '系统默认浏览器'
  }
  return findBrowser(id)?.name || '所选浏览器'
}

async function persistConfig({ browserList = browsers.value, selectedId = lastSelectedBrowserId.value } = {}) {
  const list = browserList.map(normalizeBrowser)
  const normalizedSelected = selectedId === SYSTEM_DEFAULT_BROWSER_ID
    || !list.some(browser => browser.id === selectedId)
    ? null
    : selectedId
  const response = await invokeApi('save_local_browsers', {
    config: {
      browsers: list,
      lastSelectedBrowserId: normalizedSelected
    }
  })
  applyConfig(response.data)
  return response.data
}

export async function saveBrowsers(list) {
  await persistConfig({ browserList: list })
  return browsers.value
}

export async function rememberBrowserSelection(id) {
  const next = normalizeBrowserSelection(id)
  await persistConfig({ selectedId: next })
}

export async function launchBrowser(browser, url = null) {
  await invokeApi('launch_local_browser', {
    executable: browser.executable,
    profile: browser.profile,
    port: Number(browser.port),
    url
  })
}

export async function checkLocalBrowserPort(port) {
  const value = Number(port)
  if (!Number.isInteger(value) || value <= 0 || value > 65535) {
    return { available: false, message: '请输入 1 到 65535 之间的端口' }
  }
  try {
    const response = await invokeApi('check_local_browser_port', { port: value })
    return response.data
  } catch (error) {
    return { available: false, message: error?.message || '端口检测失败' }
  }
}
