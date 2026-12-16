<script setup>
import BrowserPickerModal from '@/components/BrowserPickerModal.vue'
import {
  SYSTEM_DEFAULT_BROWSER_ID,
  browserDisplayName,
  browserPickerOptions,
  browserTargetId,
  browsers,
  checkLocalBrowserPort,
  ensureLocalBrowsersLoaded,
  launchBrowser,
  normalizeBrowserSelection,
  rememberBrowserSelection,
  saveBrowsers
} from '@/composables/localBrowsers'
import { computed, onUnmounted, ref, watch } from 'vue'
import {
  NButton,
  NCheckbox,
  NIcon,
  NInput,
  NInputNumber,
  NModal,
  NSelect,
  NPopconfirm,
  NRadio,
  NRadioGroup,
  NSpace,
  NTabPane,
  NTabs,
  NTag,
  NText,
  useMessage
} from 'naive-ui'
import {
  AddOutline,
  OpenOutline,
  RemoveOutline,
  SaveOutline,
  ServerOutline
} from '@vicons/ionicons5'
import { useAppSettings } from '@/composables/useAppSettings'
import { useMysqlDatasourceConfig } from '@/composables/useMysqlDatasourceConfig'
import { useHttpProxyConfig } from '@/composables/useHttpProxyConfig'
import { loadBrowserBridgeConfig } from '@/api/certQuery'
import {
  loadYunshengAuthToken,
  loginYunsheng,
  openYunshengBrowserWithCookies,
  saveYunshengAuthToken
} from '@/api/yunshengAuth'

const message = useMessage()
const { settingsVisible, settingsTab, closeSettings } = useAppSettings()

const {
  datasourceForm,
  hasSavedDatasource,
  hasSavedPassword,
  loadingConfig: loadingDatasource,
  savingDatasource,
  testingDatasource,
  connectionMessage,
  canSaveDatasource,
  statusLabel: dbStatusLabel,
  statusTagType: dbStatusTagType,
  checkConnection,
  saveConfig: saveDatasourceConfig,
  loadConfig: loadDatasourceConfig
} = useMysqlDatasourceConfig()

const {
  MODE_OPTIONS,
  form: proxyForm,
  loading: loadingProxy,
  saving: savingProxy,
  isCustom,
  canSave: canSaveProxy,
  saveConfig: saveProxyConfig,
  loadConfig: loadProxyConfig
} = useHttpProxyConfig()

const browser = ref({})
const launching = ref(false)
const portStatus = ref({ checking: false, available: null, message: '' })
let portCheckTimer = null
const localBrowserSelectOptions = computed(() => browsers.value.map(item => ({
  label: `${item.name || '未命名浏览器'} · ${item.port}`,
  value: item.id
})))

const schedulePortCheck = () => {
  clearTimeout(portCheckTimer)
  const port = Number(browser.value.port)
  if (!port) {
    portStatus.value = { checking: false, available: null, message: '' }
    return
  }
  portStatus.value = { checking: true, available: null, message: '' }
  portCheckTimer = setTimeout(async () => {
    const status = await checkLocalBrowserPort(port)
    if (Number(browser.value.port) !== port) return
    portStatus.value = { checking: false, ...status }
  }, 250)
}

const editBrowser = (entry) => {
  portStatus.value = { checking: false, available: null, message: '' }
  browser.value = entry ? { ...entry } : {
    id: null, name: '', executable: browser.value.executable || '',
    profile: '', port: 9222
  }
  schedulePortCheck()
}
watch(() => browser.value.port, schedulePortCheck)

const removeBrowser = async () => {
  if (!browser.value.id) return
  try {
    const remaining = browsers.value.filter(b => b.id !== browser.value.id)
    await saveBrowsers(remaining)
    editBrowser(remaining[0] || null)
    message.success('浏览器配置已删除')
  } catch (error) {
    message.error(error?.message || String(error))
  }
}

const saveBrowser = async (launch) => {
  let entry = {
    ...browser.value,
    name: String(browser.value.name || '').trim(),
    executable: String(browser.value.executable || '').trim(),
    profile: String(browser.value.profile || '').trim(),
    port: Number(browser.value.port)
  }
  if (!entry.name || !entry.port || !entry.executable || !entry.profile) {
    message.warning('请填写名称、浏览器路径、用户数据目录和调试端口')
    return
  }
  if (browsers.value.some(b => b.id !== entry.id && b.name === entry.name)) {
    message.warning('配置名称已存在')
    return
  }
  try {
    if (entry.id) {
      await saveBrowsers(browsers.value.map(b => b.id === entry.id ? entry : b))
    } else {
      entry = { ...entry, id: crypto.randomUUID() }
      await saveBrowsers([...browsers.value, entry])
    }
    editBrowser(entry)
    if (!launch) return message.success('浏览器配置已保存')
    launching.value = true
    await launchBrowser(entry)
    message.success('已发送浏览器启动请求')
  } catch (error) {
    message.error(error?.message || String(error))
  } finally {
    launching.value = false
  }
}

onUnmounted(() => clearTimeout(portCheckTimer))

const bridgeForm = ref({ extensionId: '' })
const hasSavedBridgeConfig = ref(false)
const loadingBridge = ref(false)

const defaultCookieFile = () => ({
  path: '',
  enabled: false
})

const yunshengForm = ref({
  account: '',
  password: '',
  cookies: '',
  cookieFiles: [defaultCookieFile()],
  openBrowserOnLogin: false,
  loginBrowserId: SYSTEM_DEFAULT_BROWSER_ID
})
const loadingYunsheng = ref(false)
const savingYunsheng = ref(false)
const loggingInYunsheng = ref(false)
const openingBrowser = ref(false)
const yunshengBrowserPickerVisible = ref(false)
let browserFormInitialized = false

const targetBrowserLabel = (browserId) =>
  browserId === SYSTEM_DEFAULT_BROWSER_ID ? '默认浏览器' : browserDisplayName(browserId)

const applyYunshengConfig = (data) => {
  const files = Array.isArray(data?.cookieFiles) && data.cookieFiles.length
    ? data.cookieFiles.map((item) => ({
        path: String(item?.path || ''),
        enabled: !!item?.enabled
      }))
    : [defaultCookieFile()]
  yunshengForm.value = {
    account: data?.account || '',
    password: data?.password || '',
    cookies: data?.cookies || '',
    cookieFiles: files,
    openBrowserOnLogin: !!data?.openBrowserOnLogin,
    loginBrowserId: normalizeBrowserSelection(data?.loginBrowserId)
  }
}

const loadBridgeConfig = async () => {
  loadingBridge.value = true
  try {
    const response = await loadBrowserBridgeConfig()
    bridgeForm.value.extensionId = response.data?.extensionId || ''
    hasSavedBridgeConfig.value = Boolean(bridgeForm.value.extensionId)
  } catch (error) {
    message.error(error?.message || '读取浏览器插件配置失败')
  } finally {
    loadingBridge.value = false
  }
}

const loadYunshengConfig = async () => {
  loadingYunsheng.value = true
  try {
    const response = await loadYunshengAuthToken()
    applyYunshengConfig(response.data)
  } catch (error) {
    message.error(error?.message || '读取云生鉴权配置失败')
  } finally {
    loadingYunsheng.value = false
  }
}

const loadTabData = async (tab) => {
  if (tab === 'database') {
    await loadDatasourceConfig({ force: true })
  } else if (tab === 'proxy') {
    await loadProxyConfig({ force: true })
  } else if (tab === 'localBrowser') {
    if (!browserFormInitialized) {
      editBrowser(browsers.value[0] || null)
      browserFormInitialized = true
    } else {
      schedulePortCheck()
    }
  } else if (tab === 'browser') {
    await loadBridgeConfig()
  } else if (tab === 'yunsheng') {
    await loadYunshengConfig()
  }
}

watch(
  () => [settingsVisible.value, settingsTab.value],
  async ([visible, tab]) => {
    if (visible) {
      try {
        await ensureLocalBrowsersLoaded()
      } catch (error) {
        message.error(error?.message || '读取本地浏览器配置失败')
      }
      loadTabData(tab)
    }
  }
)

watch(browsers, () => {
  yunshengForm.value.loginBrowserId = normalizeBrowserSelection(yunshengForm.value.loginBrowserId)
})

const handleSaveDatasource = async () => {
  if (!canSaveDatasource.value) {
    message.warning('请补全数据源配置')
    return
  }
  try {
    const connected = await saveDatasourceConfig()
    message.success(connected ? '数据源配置已保存，连接正常' : '数据源配置已保存，但连接失败')
  } catch (error) {
    message.error(error?.message || '保存数据源配置失败')
  }
}

const handleTestDatasource = async () => {
  const connected = await checkConnection()
  if (connected) {
    message.success('MySQL 连接正常')
  } else {
    message.error(connectionMessage.value || '测试 MySQL 连接失败')
  }
}

const handleSaveProxy = async () => {
  if (!canSaveProxy.value) {
    message.warning('指定代理模式下请填写代理地址')
    return
  }
  try {
    await saveProxyConfig()
    message.success('代理配置已保存并生效')
  } catch (error) {
    message.error(error?.message || '保存代理配置失败')
  }
}

const addCookieFile = () => {
  yunshengForm.value.cookieFiles.push(defaultCookieFile())
}

const removeCookieFile = (index) => {
  if (yunshengForm.value.cookieFiles.length <= 1) {
    yunshengForm.value.cookieFiles[0] = defaultCookieFile()
    return
  }
  yunshengForm.value.cookieFiles.splice(index, 1)
}

const handleSaveYunsheng = async () => {
  savingYunsheng.value = true
  try {
    const payload = {
      account: String(yunshengForm.value.account || '').trim(),
      password: String(yunshengForm.value.password || '').trim(),
      cookies: String(yunshengForm.value.cookies || '').trim(),
      cookieFiles: yunshengForm.value.cookieFiles.map((item) => ({
        path: String(item.path || '').trim(),
        enabled: !!item.enabled
      })),
      openBrowserOnLogin: !!yunshengForm.value.openBrowserOnLogin,
      loginBrowserId: browserTargetId(yunshengForm.value.loginBrowserId)
    }
    const response = await saveYunshengAuthToken(payload)
    applyYunshengConfig(response.data)
    message.success(
      payload.cookies
        ? '云生配置已保存（已按勾选同步 Cookie 文件，未打开浏览器）'
        : '云生配置已保存'
    )
  } catch (error) {
    message.error(error?.message || '保存云生配置失败')
  } finally {
    savingYunsheng.value = false
  }
}

const handleLoginYunsheng = async () => {
  const account = String(yunshengForm.value.account || '').trim()
  const password = String(yunshengForm.value.password || '')
  if (!account || !password) {
    message.warning('请先填写账号和密码')
    return
  }
  loggingInYunsheng.value = true
  try {
    // 先落盘账号与勾选偏好，再立即登录，保证副作用按最新勾选执行
    const cookies = String(yunshengForm.value.cookies || '').trim()
    const payload = {
      account,
      password,
      cookies: !cookies || cookies.includes('token_inner=') ? cookies : '',
      cookieFiles: yunshengForm.value.cookieFiles.map((item) => ({
        path: String(item.path || '').trim(),
        enabled: !!item.enabled
      })),
      openBrowserOnLogin: !!yunshengForm.value.openBrowserOnLogin,
      loginBrowserId: browserTargetId(yunshengForm.value.loginBrowserId)
    }
    const openTarget = yunshengForm.value.openBrowserOnLogin
      ? yunshengForm.value.loginBrowserId
      : null
    await saveYunshengAuthToken(payload)
    const response = await loginYunsheng()
    applyYunshengConfig(response.data)
    message.success(
      openTarget
        ? `登录成功，Cookie 已更新，已在${targetBrowserLabel(openTarget)}中打开`
        : '登录成功，Cookie 已更新'
    )
  } catch (error) {
    message.error(error?.message || '登录失败')
  } finally {
    loggingInYunsheng.value = false
  }
}

const handleOpenYunshengBrowser = () => {
  const cookieHeader = String(yunshengForm.value.cookies || '').trim()
  if (!cookieHeader) {
    message.warning('请先填写 Cookie')
    return
  }
  yunshengBrowserPickerVisible.value = true
}

const confirmOpenYunshengBrowser = async (browserId) => {
  const cookieHeader = String(yunshengForm.value.cookies || '').trim()
  if (!cookieHeader) {
    message.warning('请先填写 Cookie')
    yunshengBrowserPickerVisible.value = false
    return
  }
  if (openingBrowser.value) return
  openingBrowser.value = true
  try {
    await rememberBrowserSelection(browserId)
    const response = await openYunshengBrowserWithCookies(
      cookieHeader,
      browserTargetId(browserId)
    )
    const written = response.data?.written ?? 0
    yunshengBrowserPickerVisible.value = false
    if (response.data?.notice) {
      message.warning(response.data.notice)
    }
    message.success(`已在${targetBrowserLabel(browserId)}中打开，写入 ${written} 条 Cookie`)
  } catch (error) {
    message.error(error?.message || '打开浏览器失败')
  } finally {
    openingBrowser.value = false
  }
}

const handleManageBrowsersFromYunsheng = () => {
  yunshengBrowserPickerVisible.value = false
  settingsTab.value = 'localBrowser'
}
</script>

<template>
  <n-modal
    v-model:show="settingsVisible"
    preset="card"
    title="设置"
    style="width: min(820px, calc(100vw - 32px))"
    :mask-closable="false"
    @close="closeSettings"
  >
    <n-tabs v-model:value="settingsTab" type="line" animated>
      <n-tab-pane name="database" tab="数据库">
        <div class="tab-panel" :class="{ 'is-loading': loadingDatasource }">
          <div class="status-row">
            <div>
              <n-text depth="3">
                {{ hasSavedDatasource ? '已保存 MySQL 数据源' : '未保存 MySQL 数据源' }}
                <template v-if="hasSavedPassword"> · 密码已保存</template>
              </n-text>
              <n-text
                v-if="connectionMessage"
                depth="3"
                class="connection-message"
              >
                {{ connectionMessage }}
              </n-text>
            </div>
            <n-tag :type="dbStatusTagType" size="small">
              {{ dbStatusLabel }}
            </n-tag>
          </div>

          <div class="datasource-grid">
            <label class="field-block">
              <span>地址</span>
              <n-input v-model:value="datasourceForm.host" placeholder="127.0.0.1" clearable />
            </label>
            <label class="field-block">
              <span>端口</span>
              <n-input-number
                v-model:value="datasourceForm.port"
                :min="1"
                :max="65535"
                placeholder="3306"
              />
            </label>
            <label class="field-block">
              <span>数据库</span>
              <n-input v-model:value="datasourceForm.database" placeholder="database" clearable />
            </label>
            <label class="field-block">
              <span>账号</span>
              <n-input v-model:value="datasourceForm.username" placeholder="username" clearable />
            </label>
            <label class="field-block password-field">
              <span>密码</span>
              <n-input
                v-model:value="datasourceForm.password"
                type="password"
                show-password-on="click"
                :placeholder="hasSavedPassword ? '留空沿用已保存密码' : 'password'"
                clearable
              />
            </label>
            <label class="field-block">
              <span>超时秒数</span>
              <n-input-number
                v-model:value="datasourceForm.connectTimeoutSeconds"
                :min="1"
                :max="60"
                placeholder="8"
              />
            </label>
          </div>

          <div class="modal-actions">
            <n-button
              secondary
              :disabled="!hasSavedDatasource"
              :loading="testingDatasource"
              @click="handleTestDatasource"
            >
              <template #icon>
                <n-icon><ServerOutline /></n-icon>
              </template>
              测试连接
            </n-button>
            <n-button
              type="primary"
              :disabled="!canSaveDatasource"
              :loading="savingDatasource"
              @click="handleSaveDatasource"
            >
              <template #icon>
                <n-icon><SaveOutline /></n-icon>
              </template>
              保存并测试
            </n-button>
          </div>
        </div>
      </n-tab-pane>

      <n-tab-pane name="proxy" tab="网络代理">
        <div class="tab-panel" :class="{ 'is-loading': loadingProxy }">
          <n-text depth="3" class="hint">
            作用于云生、云效流水线监控、OSS 互转等出站 HTTP 请求；保存后立即生效，无需重启。
          </n-text>

          <div class="field-block">
            <span>代理模式</span>
            <n-radio-group v-model:value="proxyForm.mode" name="proxy-mode">
              <n-space vertical :size="10">
                <n-radio
                  v-for="item in MODE_OPTIONS"
                  :key="item.value"
                  :value="item.value"
                >
                  <div class="mode-item">
                    <strong>{{ item.label }}</strong>
                    <n-text depth="3">{{ item.hint }}</n-text>
                  </div>
                </n-radio>
              </n-space>
            </n-radio-group>
          </div>

          <label class="field-block">
            <span>代理地址</span>
            <n-input
              v-model:value="proxyForm.url"
              :disabled="!isCustom"
              placeholder="http://127.0.0.1:7890"
              clearable
            />
            <n-text depth="3" class="field-hint">
              仅支持 HTTP/HTTPS 代理；如需账号可写在地址中：http://user:pass@host:port
            </n-text>
          </label>

          <div class="modal-actions">
            <n-button
              type="primary"
              :disabled="!canSaveProxy"
              :loading="savingProxy"
              @click="handleSaveProxy"
            >
              <template #icon>
                <n-icon><SaveOutline /></n-icon>
              </template>
              保存并生效
            </n-button>
          </div>
        </div>
      </n-tab-pane>

      <n-tab-pane name="localBrowser" tab="本地浏览器">
        <div class="tab-panel">
          <label class="field-block">
            <span>浏览器配置</span>
            <n-select :value="browser.id" :options="localBrowserSelectOptions" placeholder="新增配置"
              @update:value="id => editBrowser(browsers.find(b => b.id === id))" />
          </label>
          <n-space>
            <n-button @click="editBrowser(null)">新增配置</n-button>
            <n-popconfirm @positive-click="removeBrowser">
              <template #trigger><n-button :disabled="!browser.id">删除配置</n-button></template>
              确认删除此配置？浏览器数据目录会保留。
            </n-popconfirm>
          </n-space>
          <label class="field-block">
            <span>浏览器名称</span>
            <n-input v-model:value="browser.name" placeholder="例如：乌兰察布公积金" />
          </label>
          <label class="field-block">
            <span>浏览器可执行文件</span>
            <n-input
              v-model:value="browser.executable"
              placeholder="例如：/opt/google/chrome-for-testing-linux64-149/chrome"
            />
          </label>
          <label class="field-block">
            <span>用户数据目录（支持 ~/ 和 $HOME/）</span>
            <n-input
              v-model:value="browser.profile"
              placeholder="例如：~/.bfa/profiles/乌兰察布公积金"
            />
          </label>
          <label class="field-block">
            <span>调试端口</span>
            <n-input-number v-model:value="browser.port" :min="1" :max="65535" :precision="0" />
            <n-text v-if="portStatus.checking" depth="3" class="field-hint">
              正在检测调试端口...
            </n-text>
            <n-text
              v-else-if="portStatus.available === false"
              type="warning"
              class="field-hint"
            >
              {{ portStatus.message }}，请确认是否被其他程序占用。
            </n-text>
            <n-text
              v-else-if="portStatus.available"
              depth="3"
              class="field-hint"
            >
              {{ portStatus.message }}
            </n-text>
          </label>
          <n-text depth="3">
            配置会持久化保存。每个浏览器请使用独立的用户数据目录，并在该浏览器中安装 Cookie Bridge 插件；启动后可自行登录目标网站。
          </n-text>
          <n-space>
            <n-button @click="saveBrowser(false)">保存配置</n-button>
            <n-button type="primary" :loading="launching" @click="saveBrowser(true)">保存并启动浏览器</n-button>
          </n-space>
        </div>
      </n-tab-pane>

      <n-tab-pane name="browser" tab="浏览器插件">
        <div class="tab-panel" :class="{ 'is-loading': loadingBridge }">
          <div class="status-row">
            <n-text depth="3">
              {{ hasSavedBridgeConfig ? '插件 ID 已固定' : '插件 ID 未读取' }}
              · 用于凭证查询打开网站与云生 Cookie 桥接
            </n-text>
            <n-tag :type="hasSavedBridgeConfig ? 'success' : 'warning'" size="small">
              {{ hasSavedBridgeConfig ? '已固定' : '待读取' }}
            </n-tag>
          </div>

          <label class="field-block">
            <span>插件 ID（已固定）</span>
            <n-input
              v-model:value="bridgeForm.extensionId"
              readonly
            />
            <n-text depth="3" class="field-hint">
              由插件 manifest 的 key 固定，桌面程序会自动使用该 ID，无需修改。
            </n-text>
          </label>
        </div>
      </n-tab-pane>

      <n-tab-pane name="yunsheng" tab="云生">
        <div class="tab-panel" :class="{ 'is-loading': loadingYunsheng }">
          <n-text depth="3" class="hint">
            可配置账号密码自动登录，或随时手动粘贴 Cookie。保存时按勾选同步到本地文件且不会自动打开浏览器；登录成功则按勾选写文件，并在勾选「登录后打开浏览器」时按所选目标浏览器桥接打开 shebaorobot。
          </n-text>

          <div class="yunsheng-grid">
            <label class="field-block">
              <span>账号</span>
              <n-input v-model:value="yunshengForm.account" placeholder="云生账号" clearable />
            </label>
            <label class="field-block">
              <span>密码</span>
              <n-input
                v-model:value="yunshengForm.password"
                type="password"
                show-password-on="click"
                placeholder="明文保存于本机配置"
                clearable
              />
            </label>
          </div>

          <label class="field-block">
            <span>完整 Cookie</span>
            <n-input
              v-model:value="yunshengForm.cookies"
              type="textarea"
              :autosize="{ minRows: 3, maxRows: 8 }"
              placeholder="token_inner=eyJ..."
            />
          </label>

          <div class="field-block">
            <div class="cookie-files-heading">
              <span>Cookie 同步文件</span>
              <n-button size="tiny" quaternary @click="addCookieFile">
                <template #icon>
                  <n-icon><AddOutline /></n-icon>
                </template>
                添加路径
              </n-button>
            </div>
            <div
              v-for="(item, index) in yunshengForm.cookieFiles"
              :key="index"
              class="cookie-file-row"
            >
              <n-checkbox v-model:checked="item.enabled">启用</n-checkbox>
              <n-input
                v-model:value="item.path"
                placeholder="本机绝对路径，如 .../.boss_cookie"
                clearable
              />
              <n-button quaternary circle size="small" @click="removeCookieFile(index)">
                <template #icon>
                  <n-icon><RemoveOutline /></n-icon>
                </template>
              </n-button>
            </div>
          </div>

          <div class="login-browser-controls">
            <n-checkbox v-model:checked="yunshengForm.openBrowserOnLogin">
              登录成功后打开浏览器并写入 Cookie（shebaorobot）
            </n-checkbox>
            <label class="field-block">
              <span>登录后目标浏览器</span>
              <n-select
                v-model:value="yunshengForm.loginBrowserId"
                :options="browserPickerOptions"
              />
              <n-text depth="3" class="field-hint">
                可选系统默认浏览器或「设置 → 本地浏览器」中配置的浏览器。
              </n-text>
            </label>
          </div>

          <div class="modal-actions yunsheng-actions">
            <n-button
              type="primary"
              secondary
              :loading="loggingInYunsheng"
              :disabled="!yunshengForm.account.trim() || !yunshengForm.password"
              @click="handleLoginYunsheng"
            >
              立即登录
            </n-button>
            <n-button
              secondary
              :loading="openingBrowser"
              :disabled="!yunshengForm.cookies.trim()"
              @click="handleOpenYunshengBrowser"
            >
              <template #icon>
                <n-icon><OpenOutline /></n-icon>
              </template>
              选择浏览器打开
            </n-button>
            <n-button
              type="primary"
              :loading="savingYunsheng"
              @click="handleSaveYunsheng"
            >
              <template #icon>
                <n-icon><SaveOutline /></n-icon>
              </template>
              保存
            </n-button>
          </div>
        </div>
      </n-tab-pane>
    </n-tabs>

    <template #footer>
      <div class="footer-actions">
        <n-button @click="closeSettings">关闭</n-button>
      </div>
    </template>
  </n-modal>
  <BrowserPickerModal
    v-model:show="yunshengBrowserPickerVisible"
    :busy="openingBrowser"
    description="将把当前 Cookie 写入所选浏览器并打开 shebaorobot。"
    @confirm="confirmOpenYunshengBrowser"
    @manage="handleManageBrowsersFromYunsheng"
  />
</template>

<style scoped>
.tab-panel {
  display: grid;
  gap: 16px;
  padding-top: 8px;
  min-height: 220px;
}

.tab-panel.is-loading {
  opacity: 0.65;
  pointer-events: none;
}

.status-row {
  min-width: 0;
  padding: 12px;
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  border-radius: 8px;
  background-color: var(--n-action-color, rgba(0, 0, 0, 0.04));
}

.connection-message {
  display: block;
  margin-top: 4px;
  overflow-wrap: anywhere;
}

.datasource-grid,
.yunsheng-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 132px;
  gap: 14px;
}

.yunsheng-grid {
  grid-template-columns: 1fr 1fr;
}

.password-field {
  grid-column: 1 / -1;
}

.field-block {
  min-width: 0;
  display: grid;
  gap: 7px;
}

.field-block > span,
.cookie-files-heading > span {
  font-size: 13px;
  font-weight: 600;
  color: var(--n-text-color-2, #666666);
}

.field-block :deep(.n-input-number) {
  width: 100%;
}

.hint,
.field-hint {
  display: block;
  line-height: 1.5;
  font-size: 12px;
}

.mode-item {
  display: grid;
  gap: 2px;
}

.mode-item strong {
  font-weight: 600;
}

.cookie-files-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.cookie-file-row {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  gap: 8px;
  align-items: center;
}

.modal-actions,
.footer-actions {
  display: flex;
  justify-content: flex-end;
  flex-wrap: wrap;
  gap: 8px;
}

.yunsheng-actions {
  margin-top: 4px;
}

.login-browser-controls {
  display: grid;
  gap: 10px;
}

@media (max-width: 560px) {
  .datasource-grid,
  .yunsheng-grid {
    grid-template-columns: 1fr;
  }

  .cookie-file-row {
    grid-template-columns: 1fr;
  }

  .status-row {
    flex-direction: column;
  }

  .modal-actions :deep(.n-button) {
    width: 100%;
  }
}
</style>
