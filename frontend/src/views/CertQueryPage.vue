<script setup>
import BrowserPickerModal from '@/components/BrowserPickerModal.vue'
import {
 SYSTEM_DEFAULT_BROWSER_ID,
 browserDisplayName,
 browserTargetId,
 ensureLocalBrowsersLoaded,
 rememberBrowserSelection
} from '@/composables/localBrowsers'
import { computed, inject, onMounted, ref, watch } from 'vue'
import {
 NButton,
 NCheckbox,
 NEmpty,
 NIcon,
 NInput,
 NModal,
 NSelect,
 NTag,
 NText,
 NTooltip,
 useMessage
} from 'naive-ui'
import {
 ArrowBackOutline,
 ArrowUpOutline,
 ClipboardOutline,
 CopyOutline,
 KeyOutline,
 MoonOutline,
 OpenOutline,
 SaveOutline,
 SearchOutline,
 SunnyOutline
} from '@vicons/ionicons5'
import { useConfigStore } from '@/store'
import {
 buildManualCertInsert,
 inspectLocalCertFile,
 listCertQueryAreas,
 loadBrowserBridgeConfig,
 loadWebsiteUrlMappings,
 openDefaultBrowserWithAgent,
 openDefaultBrowserWithCookies,
 queryCertInfo,
 saveLocalCertFile,
 saveWebsiteUrlMapping
} from '@/api/certQuery'
import { useMysqlDatasourceConfig } from '@/composables/useMysqlDatasourceConfig'
import { useAppSettings } from '@/composables/useAppSettings'
import {
 localCertSaveTarget,
 localCertSaveTargetOptions
} from '@/composables/localCertSave'

const configStore = useConfigStore()
const message = useMessage()

const isDarkMode = inject('isDarkMode', computed(() => configStore.isDarkMode))
const toggleTheme = inject('toggleTheme', () => configStore.toggleTheme())
const {
 statusLabel,
 statusTagType,
 ensureReady,
 openModal,
 loadConfig
} = useMysqlDatasourceConfig()
const { openSettings, settingsVisible } = useAppSettings()
const bridgeForm = ref({
 extensionId: ''
})
const hasSavedBridgeConfig = ref(false)
const websiteUrlMappings = ref([])
const loadingMappings = ref(false)
const openingKey = ref('')
const mappingModalVisible = ref(false)
const mappingForm = ref({
 areaId: '',
 businessType: '',
 url: '',
 storageRules: []
})
const savingMapping = ref(false)

const storageTypeOptions = [
 { label: 'sessionStorage', value: 'sessionStorage' },
 { label: 'localStorage', value: 'localStorage' }
]

const sourceTypeOptions = [
 { label: '从 cert_info 取值', value: 'path' },
 { label: '固定值', value: 'value' }
]

const queryForm = ref({
 mainName: '',
 areaId: null,
 businessType: '公积金'
})
const areaOptions = ref([])
const loadingAreas = ref(false)
const querying = ref(false)
const queryItems = ref([])
const copiedKey = ref('')
const resultScrollRef = ref(null)
const showBackToTop = ref(false)
// 每条结果手动填写的 certInfo（key 为 loginKey）
const manualCertInfo = ref({})
const manualSql = ref({})
const buildingSqlKey = ref('')
const saveLocalVisible = ref(false)
const saveLocalItem = ref(null)
const saveLocalStatus = ref(null)
const saveLocalLoading = ref(false)
const saveLocalSaving = ref(false)
const saveLocalError = ref('')
const saveLocalOverwriteConfirmed = ref(false)

const businessTypeOptions = [
 '公积金',
 '社保',
 '医保',
 '养老',
 '工伤',
 '失业',
 '三口合一',
 '公积金缴费',
 '公积金补缴',
 '养老工伤',
 '劳动关系',
 '工伤失业',
 '市公积金',
 '市养老',
 '招退工',
 '省公积金',
 '省养老',
 '社保凭证',
 '社保调基',
 '社保费客户端',
 '社保费管理客户端',
 '税务',
 '采暖费'
].map(value => ({
 label: value,
 value
}))

const canQuery = computed(() => {
 return Boolean(
 (queryForm.value.mainName.trim() || queryForm.value.areaId) &&
 queryForm.value.businessType.trim()
 )
})

const hasCertCount = computed(() => queryItems.value.filter(item => item.cert).length)
const missingCertCount = computed(() => queryItems.value.length - hasCertCount.value)

const resultCountLabel = computed(() => {
 if (!queryItems.value.length) {
 return '无结果'
 }

 return `${queryItems.value.length} 条结果`
})

const mappingCountLabel = computed(() => {
 if (loadingMappings.value) {
 return '加载中'
 }

 return `${websiteUrlMappings.value.length} 条映射`
})

const canSaveMapping = computed(() => {
 return Boolean(
 mappingForm.value.areaId.trim() &&
 mappingForm.value.businessType.trim() &&
 mappingForm.value.url.trim()
 )
})

const loadBridgeConfig = async () => {
 try {
 const response = await loadBrowserBridgeConfig()
 bridgeForm.value.extensionId = response.data?.extensionId || ''
 hasSavedBridgeConfig.value = Boolean(bridgeForm.value.extensionId)
 } catch (error) {
 message.error(error?.message || '读取浏览器插件配置失败')
 }
}

watch(settingsVisible, async (visible, wasVisible) => {
 if (wasVisible && !visible) {
 await loadConfig({ force: true })
 await Promise.all([loadBridgeConfig(), loadAreas()])
 }
})

const loadMappings = async () => {
 loadingMappings.value = true
 try {
 const response = await loadWebsiteUrlMappings()
 websiteUrlMappings.value = response.data || []
 } catch (error) {
 message.error(error?.message || '读取网站地址映射失败')
 } finally {
 loadingMappings.value = false
 }
}

/** 地区下拉数据源：robot_website.area_id 关联 robot_template.area_name/area_code */
let areaRequest = 0
const loadAreas = async () => {
 const request = ++areaRequest
 loadingAreas.value = true
 try {
 const response = await listCertQueryAreas()
 if (request !== areaRequest) return
 const areas = response.data || []
 areaOptions.value = areas.map(area => ({
 label: `${area.areaName}（${area.accountCount} 个单位）`,
 value: String(area.areaId),
 areaCode: area.areaCode || '',
 areaName: area.areaName || ''
 }))
 if (!areaOptions.value.some(option => option.value === queryForm.value.areaId)) {
 queryForm.value.areaId = null
 }
 if (areas.length === 0) {
 message.warning('未读取到地区数据，请确认数据库连接可用')
 }
 } catch (error) {
 if (request !== areaRequest) return
 areaOptions.value = []
 queryForm.value.areaId = null
 message.error(error?.message || '读取地区列表失败')
 } finally {
 if (request === areaRequest) loadingAreas.value = false
 }
}

const handleAreaDropdown = (show) => {
 if (show && !loadingAreas.value && !areaOptions.value.length) loadAreas()
}

const currentArea = computed(() => {
 return areaOptions.value.find(option => option.value === queryForm.value.areaId) || null
})

const handleQuery = async () => {
 if (!canQuery.value) {
 message.warning('请填写查询条件')
 return
 }

 const ready = await ensureReady()
 if (!ready) {
 message.warning('请先配置可用的 MySQL 数据源')
 return
 }

 querying.value = true
 copiedKey.value = ''
 manualSql.value = {}
 try {
 const response = await queryCertInfo({
 mainName: queryForm.value.mainName.trim(),
 businessType: queryForm.value.businessType.trim(),
 areaId: queryForm.value.areaId ? String(queryForm.value.areaId) : null
 })
 const items = response.data?.items || []
 items.sort((a, b) => Number(Boolean(b.cert)) - Number(Boolean(a.cert)))
 queryItems.value = items
 showBackToTop.value = false
 resultScrollRef.value?.scrollTo({ top: 0 })

 if (queryItems.value.length === 0) {
 message.info('未查询到账号记录')
 } else {
 message.success(`查询完成，共 ${queryItems.value.length} 条`)
 }
 } catch (error) {
 message.error(error?.message || '查询失败')
 } finally {
 querying.value = false
 }
}

const formatCertInfo = (certInfo) => {
 if (!certInfo) {
 return ''
 }

 try {
 return JSON.stringify(JSON.parse(certInfo), null, 2)
 } catch {
 return certInfo
 }
}

const copyText = async (text, key) => {
 if (!text) {
 message.warning('暂无可复制内容')
 return
 }

 try {
 await navigator.clipboard.writeText(text)
 copiedKey.value = key
 message.success('已复制')
 } catch {
 message.error('复制失败')
 }
}

// 手动填写的 certInfo 优先于库里查到的；用于打开浏览器与生成 SQL
const getCertInfo = (item) => {
 const manual = (manualCertInfo.value[item.account.loginKey] || '').trim()
 if (manual) {
 return manual
 }
 return item.cert?.certInfo || ''
}

const resolveItemAreaCode = (item) => {
 const direct = String(item?.account?.areaCode || '').trim()
 if (direct) {
 return direct
 }
 const areaId = String(item?.account?.areaId || '').trim()
 if (!areaId) {
 return ''
 }
 const matched = areaOptions.value.find(option => String(option.value) === areaId)
 return String(matched?.areaCode || '').trim()
}

const resolveItemBusinessType = (item) => {
 return String(item?.account?.businessType || queryForm.value.businessType || '').trim()
}

let saveLocalInspectRequest = 0
const refreshSaveLocalStatus = async () => {
 const item = saveLocalItem.value
 if (!item) return
 const request = ++saveLocalInspectRequest
 saveLocalLoading.value = true
 saveLocalError.value = ''
 saveLocalOverwriteConfirmed.value = false
 try {
 const response = await inspectLocalCertFile({
 target: localCertSaveTarget.value,
 areaCode: resolveItemAreaCode(item),
 businessType: resolveItemBusinessType(item)
 })
 if (request !== saveLocalInspectRequest) return
 saveLocalStatus.value = response.data
 } catch (error) {
 if (request !== saveLocalInspectRequest) return
 saveLocalStatus.value = null
 saveLocalError.value = error?.message || '读取本地凭证文件信息失败'
 } finally {
 if (request === saveLocalInspectRequest) {
 saveLocalLoading.value = false
 }
 }
}

const openSaveLocalModal = async (item) => {
 if (!getCertInfo(item)) {
 message.warning('请先填写 certInfo')
 return
 }
 if (!resolveItemAreaCode(item)) {
 message.warning('当前账号缺少地区编码，无法生成凭证文件名')
 return
 }
 if (!resolveItemBusinessType(item)) {
 message.warning('当前账号缺少办理类型，无法生成凭证文件名')
 return
 }
 saveLocalItem.value = item
 saveLocalStatus.value = null
 saveLocalError.value = ''
 saveLocalOverwriteConfirmed.value = false
 saveLocalVisible.value = true
 await refreshSaveLocalStatus()
}

const handleConfirmSaveLocal = async () => {
 const item = saveLocalItem.value
 if (!item || saveLocalSaving.value) return
 if (saveLocalStatus.value?.exists && !saveLocalOverwriteConfirmed.value) {
 message.warning('请先确认覆盖已有文件')
 return
 }
 saveLocalSaving.value = true
 try {
 const response = await saveLocalCertFile({
 target: localCertSaveTarget.value,
 areaCode: resolveItemAreaCode(item),
 businessType: resolveItemBusinessType(item),
 certInfo: getCertInfo(item),
 overwrite: Boolean(saveLocalOverwriteConfirmed.value)
 })
 saveLocalStatus.value = response.data
 saveLocalVisible.value = false
 message.success(`已保存到本地：${response.data.filePath}`)
 } catch (error) {
 message.error(error?.message || '保存到本地失败')
 } finally {
 saveLocalSaving.value = false
 }
}

watch(localCertSaveTarget, () => {
 if (saveLocalVisible.value) {
 refreshSaveLocalStatus()
 }
})

const canOpenItem = (item) => {
 return Boolean(
 hasSavedBridgeConfig.value &&
 item.account.areaId &&
 item.account.businessType &&
 getCertInfo(item)
 )
}

const canAgentOpenItem = (item) => {
 return Boolean(
 hasSavedBridgeConfig.value &&
 item.account.id &&
 item.account.areaId &&
 item.account.businessType
 )
}

const handleResultScroll = (event) => {
 showBackToTop.value = (event.target?.scrollTop || 0) > 300
}

const scrollResultToTop = () => {
 resultScrollRef.value?.scrollTo({ top: 0, behavior: 'smooth' })
 showBackToTop.value = false
}

const handleBuildSql = async (item) => {
 const certInfo = getCertInfo(item)
 if (!certInfo) {
 message.warning('请先填写 certInfo')
 return
 }

 const key = item.account.loginKey
 buildingSqlKey.value = key
 try {
 const response = await buildManualCertInsert({
 loginKey: key,
 certInfo,
 blxm: item.account.businessType || queryForm.value.businessType,
 areaCode: currentArea.value?.areaCode || ''
 })
 manualSql.value = {
 ...manualSql.value,
 [key]: response.data?.sql || ''
 }
 message.success('已生成 INSERT SQL')
 } catch (error) {
 message.error(error?.message || '生成 SQL 失败')
 } finally {
 buildingSqlKey.value = ''
 }
}

const copySql = async (item) => {
 const sql = manualSql.value[item.account.loginKey]
 if (!sql) {
 message.warning('请先生成 SQL')
 return
 }
 await copyText(sql, `${item.account.loginKey}-sql`)
}

const getWebsiteUrlMapping = (item) => {
 const areaId = String(item.account.areaId || '').trim()
 const businessType = String(item.account.businessType || '').trim()

 if (!areaId || !businessType) {
 return null
 }

 return websiteUrlMappings.value.find(mapping =>
 String(mapping.areaId || '').trim() === areaId &&
 String(mapping.businessType || '').trim() === businessType
 ) || null
}

const hasWebsiteUrlMapping = (item) => {
 const mapping = getWebsiteUrlMapping(item)
 return Boolean(mapping && String(mapping.url || '').trim())
}

const openMappingModal = (item) => {
 const existing = getWebsiteUrlMapping(item)
 const rules = existing?.storageRules
 ? JSON.parse(JSON.stringify(existing.storageRules)).map(rule => ({
 ...rule,
 sourceType: rule.source?.path ? 'path' : 'value'
 }))
 : []
 mappingForm.value = {
 areaId: String(item.account.areaId || '').trim(),
 businessType: String(item.account.businessType || '').trim(),
 url: existing?.url || '',
 storageRules: rules
 }
 mappingModalVisible.value = true
}

const addStorageRule = () => {
 mappingForm.value.storageRules.push({
 storage: 'sessionStorage',
 key: '',
 sourceType: 'path',
 source: { path: '', value: '' }
 })
}

const removeStorageRule = (index) => {
 mappingForm.value.storageRules.splice(index, 1)
}

const moveStorageRule = (index, direction) => {
 const rules = mappingForm.value.storageRules
 const newIndex = index + direction
 if (newIndex < 0 || newIndex >= rules.length) return
 const temp = rules[index]
 rules[index] = rules[newIndex]
 rules[newIndex] = temp
}

const normalizeStorageRules = (rules) => {
 return rules
 .filter(rule => rule.key.trim())
 .map(rule => {
 const normalized = {
 storage: rule.storage,
 key: rule.key.trim(),
 source: {}
 }
 if (rule.sourceType === 'path' && rule.source.path.trim()) {
 normalized.source.path = rule.source.path.trim()
 } else if (rule.source.value.trim()) {
 normalized.source.value = rule.source.value.trim()
 }
 return normalized
 })
 .filter(rule => rule.source.path || rule.source.value)
}

const handleSaveMapping = async () => {
 if (!canSaveMapping.value) {
 message.warning('请填写首页地址')
 return
 }

 savingMapping.value = true
 try {
 const normalizedRules = normalizeStorageRules(mappingForm.value.storageRules)
 const response = await saveWebsiteUrlMapping({
 areaId: mappingForm.value.areaId.trim(),
 businessType: mappingForm.value.businessType.trim(),
 url: mappingForm.value.url.trim(),
 storageRules: normalizedRules.length > 0 ? normalizedRules : undefined
 })
 websiteUrlMappings.value = response.data || []
 mappingModalVisible.value = false
 message.success('配置已保存')
 } catch (error) {
 message.error(error?.message || '保存配置失败')
 } finally {
 savingMapping.value = false
 }
}

const browserPickerVisible = ref(false)
const pendingOpen = ref(null)

const targetBrowserLabel = (browserId) =>
 browserId === SYSTEM_DEFAULT_BROWSER_ID ? '默认浏览器' : browserDisplayName(browserId)

const handleChooseBrowser = (item, index) => {
 if (!canOpenItem(item)) {
 message.warning('请确认插件 ID、area_id、办理类型和 cert_info 均已存在')
 return
 }

 if (!hasWebsiteUrlMapping(item)) {
 message.warning('请先配置网站地址')
 openMappingModal(item)
 return
 }

 pendingOpen.value = { item, index, mode: 'local' }
 browserPickerVisible.value = true
}

const handleChooseAgentBrowser = (item, index) => {
 if (!canAgentOpenItem(item)) {
 message.warning('请确认插件 ID、area_id、办理类型和网站账号 ID 均已存在')
 return
 }

 if (!hasWebsiteUrlMapping(item)) {
 message.warning('请先配置网站地址')
 openMappingModal(item)
 return
 }

 pendingOpen.value = { item, index, mode: 'agent' }
 browserPickerVisible.value = true
}

const browserPickerDescription = computed(() => {
 if (pendingOpen.value?.mode === 'agent') {
 return '将通过智能体查询登录凭证，并用本机网站配置覆盖后写入所选浏览器并打开目标网站。'
 }
 return '将把本次 Cookie 写入所选浏览器并打开目标网站。'
})

const confirmChooseBrowser = async (browserId) => {
 const pending = pendingOpen.value
 if (!pending || openingKey.value) return
 const { item, index, mode } = pending
 const isAgent = mode === 'agent'
 const key = `${item.account.loginKey}-${index}-${isAgent ? 'agent-open' : 'open'}`
 openingKey.value = key
 try {
 await rememberBrowserSelection(browserId)
 const response = isAgent
 ? await openDefaultBrowserWithAgent({
   websiteAccountId: String(item.account.id || ''),
   areaId: item.account.areaId || '',
   businessType: item.account.businessType || '',
   certInfo: getCertInfo(item),
   browserId: browserTargetId(browserId)
 })
 : await openDefaultBrowserWithCookies({
   areaId: item.account.areaId,
   businessType: item.account.businessType,
   certInfo: getCertInfo(item),
   browserId: browserTargetId(browserId)
 })
 const written = response.data?.written ?? 0
 browserPickerVisible.value = false
 pendingOpen.value = null
 if (response.data?.notice) {
 message.warning(response.data.notice)
 }
 message.success(`已在${targetBrowserLabel(browserId)}中打开，写入 ${written} 个 Cookie`)
 } catch (error) {
 message.error(error?.message || (isAgent ? '通过智能体打开失败' : '选择浏览器打开失败'))
 } finally {
 openingKey.value = ''
 }
}

const handleManageBrowsers = () => {
 browserPickerVisible.value = false
 pendingOpen.value = null
 openSettings('localBrowser')
}

const handleToggleTheme = () => {
 toggleTheme()
}

onMounted(() => {
 loadConfig()
 loadBridgeConfig()
 loadMappings()
 loadAreas()
 ensureLocalBrowsersLoaded().catch((error) => {
  message.error(error?.message || '读取本地浏览器配置失败')
 })
})
</script>

<template>
 <main class="cert-query-page">
 <header class="page-header">
 <div class="header-left">
 <n-tooltip trigger="hover">
 <template #trigger>
 <router-link class="icon-link" to="/">
 <n-icon><ArrowBackOutline /></n-icon>
 </router-link>
 </template>
 返回首页
 </n-tooltip>

 <div class="title-mark">
 <n-icon :size="23"><KeyOutline /></n-icon>
 </div>

 <div class="title-copy">
 <h1>在线凭证查询</h1>
 <n-text depth="3">查询条件</n-text>
 </div>
 </div>

 <n-tooltip trigger="hover">
 <template #trigger>
 <n-button quaternary circle @click="handleToggleTheme">
 <template #icon>
 <n-icon>
 <MoonOutline v-if="!isDarkMode" />
 <SunnyOutline v-else />
 </n-icon>
 </template>
 </n-button>
 </template>
 {{ isDarkMode ? '切换到亮色模式' : '切换到暗色模式' }}
 </n-tooltip>
 </header>

 <section class="page-shell">
 <div class="form-area">
 <section class="panel">
 <div class="panel-heading">
 <h2>查询条件</h2>
 </div>

 <div class="query-grid">
 <label class="field-block">
 <span>主体名</span>
 <n-input
 v-model:value="queryForm.mainName"
 placeholder="支持模糊匹配，如「万达」"
 clearable
 @keydown.enter.prevent="handleQuery"
 />
 </label>

 <label class="field-block">
 <span>地区</span>
 <n-select
 v-model:value="queryForm.areaId"
 :options="areaOptions"
 :loading="loadingAreas"
 @update:show="handleAreaDropdown"
 placeholder="可选；选了地区则在该地区范围内筛选"
 clearable
 filterable
 />
 </label>

 <label class="field-block">
 <span>办理类型</span>
 <n-select
 v-model:value="queryForm.businessType"
 :options="businessTypeOptions"
 placeholder="请选择办理类型"
 clearable
 filterable
 />
 </label>
 </div>

 <n-text depth="3" class="query-hint">
 主体名按「包含」匹配，可与地区叠加筛选；只选地区时返回该地区该办理类型下的全部单位（无凭证的会标注「无凭证」）。
 </n-text>

 <div class="panel-actions">
 <n-button
 type="primary"
 :disabled="!canQuery"
 :loading="querying"
 @click="handleQuery"
 >
 <template #icon>
 <n-icon><SearchOutline /></n-icon>
 </template>
 查询
 </n-button>
 </div>
 </section>

 <section class="panel">
 <div class="panel-heading panel-heading-row">
 <div>
 <h2>数据库连接</h2>
 <n-text depth="3">与统一设置共用同一份 MySQL 数据源</n-text>
 </div>
 <n-tag :type="statusTagType" size="small">
 {{ statusLabel }}
 </n-tag>
 </div>

 <div class="panel-actions">
 <n-button
 type="primary"
 secondary
 @click="openModal"
 >
 <template #icon>
 <n-icon><SaveOutline /></n-icon>
 </template>
 打开设置 · 数据库
 </n-button>
 </div>
 </section>

 <section class="panel">
 <div class="panel-heading panel-heading-row">
 <div>
 <h2>浏览器插件</h2>
 <n-text depth="3">
 {{ hasSavedBridgeConfig ? '插件 ID 已固定' : '插件 ID 未读取' }}
 · {{ mappingCountLabel }}
 </n-text>
 </div>
 <n-tag :type="hasSavedBridgeConfig ? 'success' : 'warning'" size="small">
 {{ hasSavedBridgeConfig ? '可打开' : '待读取' }}
 </n-tag>
 </div>

 <div class="panel-actions">
 <n-button
 type="primary"
 secondary
 @click="openSettings('browser')"
 >
 <template #icon>
 <n-icon><SaveOutline /></n-icon>
 </template>
 打开设置 · 浏览器插件
 </n-button>
 </div>
 </section>
 </div>

 <aside class="result-area">
 <div
 ref="resultScrollRef"
 class="result-scroll"
 @scroll.passive="handleResultScroll"
 >
 <section class="panel result-panel">
 <div class="panel-heading panel-heading-row">
 <div>
 <h2>查询结果</h2>
 <n-text depth="3">{{ resultCountLabel }}</n-text>
 </div>
 </div>

 <div v-if="queryItems.length" class="result-list">
 <article
 v-for="(item, index) in queryItems"
 :key="`${item.account.loginKey}-${index}`"
 class="result-item"
 >
 <div class="result-item-header">
 <div class="result-title">
 <strong>{{ item.account.companyName || queryForm.mainName }}</strong>
 <n-tag size="small" :type="item.cert ? 'success' : 'default'">
 {{ item.cert ? 'valid=1' : '无凭证' }}
 </n-tag>
 <n-tag v-if="manualCertInfo[item.account.loginKey]" size="small" type="info">
 手动填写
 </n-tag>
 </div>
 <n-button
 secondary
 size="small"
 :disabled="!getCertInfo(item)"
 @click="copyText(getCertInfo(item), `${item.account.loginKey}-cert`)"
 >
 <template #icon>
 <n-icon>
 <ClipboardOutline
 v-if="copiedKey === `${item.account.loginKey}-cert`"
 />
 <CopyOutline v-else />
 </n-icon>
 </template>
 {{ copiedKey === `${item.account.loginKey}-cert` ? '已复制' : '复制 cert_info' }}
 </n-button>
 <n-button
 secondary
 size="small"
 :disabled="!getCertInfo(item)"
 @click="openSaveLocalModal(item)"
 >
 <template #icon>
 <n-icon><SaveOutline /></n-icon>
 </template>
 保存到本地
 </n-button>
 <n-button
 secondary
 size="small"
 @click="openMappingModal(item)"
 >
 <template #icon>
 <n-icon><SaveOutline /></n-icon>
 </template>
 配置地址
 </n-button>
 <n-button
 type="primary"
 size="small"
 :disabled="!canOpenItem(item) || loadingMappings"
 :loading="openingKey === `${item.account.loginKey}-${index}-open`"
 @click="handleChooseBrowser(item, index)"
 >
 <template #icon>
 <n-icon><OpenOutline /></n-icon>
 </template>
 选择浏览器打开
 </n-button>
 <n-button
 secondary
 size="small"
 :disabled="!canAgentOpenItem(item) || loadingMappings"
 :loading="openingKey === `${item.account.loginKey}-${index}-agent-open`"
 @click="handleChooseAgentBrowser(item, index)"
 >
 <template #icon>
 <n-icon><OpenOutline /></n-icon>
 </template>
 通过智能体打开
 </n-button>
 <n-button
 secondary
 size="small"
 :loading="buildingSqlKey === item.account.loginKey"
 :disabled="!getCertInfo(item)"
 @click="handleBuildSql(item)"
 >
 <template #icon>
 <n-icon><SaveOutline /></n-icon>
 </template>
 生成 INSERT SQL
 </n-button>
 </div>

 <dl class="meta-grid">
 <div>
 <dt>login_key</dt>
 <dd>{{ item.account.loginKey }}</dd>
 </div>
 <div>
 <dt>办理类型</dt>
 <dd>{{ item.account.businessType || '-' }}</dd>
 </div>
 <div>
 <dt>dwbh</dt>
 <dd>{{ item.account.dwbh || '-' }}</dd>
 </div>
 <div>
 <dt>area_id</dt>
 <dd>{{ item.account.areaId || '-' }}</dd>
 </div>
 <div>
 <dt>纳税人识别号</dt>
 <dd>{{ item.account.nsrsbh || '-' }}</dd>
 </div>
 <div>
 <dt>更新时间</dt>
 <dd>{{ item.cert?.updateTime || '-' }}</dd>
 </div>
 </dl>

 <pre v-if="item.cert?.certInfo" class="cert-info">{{ formatCertInfo(item.cert.certInfo) }}</pre>
 <n-empty v-else class="empty-cert" description="无凭证，可在下方手动填写 certInfo" />

 <div class="manual-block">
 <div class="manual-header">
 <span>手动填写 certInfo</span>
 <n-text depth="3">填写后可用于打开网厅与「生成 INSERT SQL」</n-text>
 </div>
 <n-input
 v-model:value="manualCertInfo[item.account.loginKey]"
 type="textarea"
 :autosize="{ minRows: 3, maxRows: 10 }"
 placeholder='粘贴 certInfo 明文 JSON，例如 {"cookies":"[...]"}'
 class="manual-input"
 />
 <div v-if="manualSql[item.account.loginKey]" class="sql-block">
 <div class="sql-header">
 <span>INSERT SQL</span>
 <n-button size="tiny" secondary @click="copySql(item)">
 {{ copiedKey === `${item.account.loginKey}-sql` ? '已复制' : '复制 SQL' }}
 </n-button>
 </div>
 <pre class="sql-text">{{ manualSql[item.account.loginKey] }}</pre>
 </div>
 </div>
 </article>
 </div>

 <n-empty
 v-else
 class="empty-result"
 :description="querying ? '查询中' : '暂无结果'"
 />
 </section>
 </div>
 <n-button
 v-if="showBackToTop"
 class="back-to-top"
 type="primary"
 secondary
 size="small"
 @click="scrollResultToTop"
 >
 <template #icon>
 <n-icon><ArrowUpOutline /></n-icon>
 </template>
 回到顶部
 </n-button>
 </aside>
 </section>

 <BrowserPickerModal
 v-model:show="browserPickerVisible"
 :busy="Boolean(openingKey)"
 :description="browserPickerDescription"
 @confirm="confirmChooseBrowser"
 @manage="handleManageBrowsers"
 />

 <n-modal
 v-model:show="mappingModalVisible"
 preset="card"
 title="配置网站地址和存储规则"
 style="width: min(640px, calc(100vw - 32px))"
 >
 <div class="mapping-modal-form">
 <label class="field-block">
 <span>area_id</span>
 <n-input
 v-model:value="mappingForm.areaId"
 readonly
 />
 </label>

 <label class="field-block">
 <span>办理类型</span>
 <n-input
 v-model:value="mappingForm.businessType"
 readonly
 />
 </label>

 <label class="field-block">
 <span>登录地址</span>
 <n-input
 v-model:value="mappingForm.url"
 placeholder="https://example.com/login"
 clearable
 />
 </label>

 <div class="storage-rules-section">
 <div class="storage-rules-header">
 <span>存储写入规则</span>
 <n-button size="small" @click="addStorageRule">
 + 添加规则
 </n-button>
 </div>

 <div v-if="mappingForm.storageRules.length === 0" class="storage-rules-empty">
 暂无规则，点击上方按钮添加
 </div>

 <div
 v-for="(rule, index) in mappingForm.storageRules"
 :key="index"
 class="storage-rule-item"
 >
 <div class="storage-rule-row">
 <label class="field-inline">
 <span>存储类型</span>
 <n-select
 v-model:value="rule.storage"
 :options="storageTypeOptions"
 size="small"
 style="width: 160px"
 />
 </label>

 <label class="field-inline">
 <span>键名</span>
 <n-input
 v-model:value="rule.key"
 placeholder="key"
 size="small"
 style="width: 160px"
 />
 </label>

 <div class="storage-rule-actions">
 <n-button
 size="small"
 quaternary
 :disabled="index === 0"
 @click="moveStorageRule(index, -1)"
 >
 ↑
 </n-button>
 <n-button
 size="small"
 quaternary
 :disabled="index === mappingForm.storageRules.length - 1"
 @click="moveStorageRule(index, 1)"
 >
 ↓
 </n-button>
 <n-button
 size="small"
 quaternary
 type="error"
 @click="removeStorageRule(index)"
 >
 删除
 </n-button>
 </div>
 </div>

 <div class="storage-rule-row">
 <label class="field-inline">
 <span>来源</span>
 <n-select
 v-model:value="rule.sourceType"
 :options="sourceTypeOptions"
 size="small"
 style="width: 160px"
 />
 </label>

 <label class="field-inline" style="flex: 1">
 <span>{{ rule.sourceType === 'path' ? '路径' : '值' }}</span>
 <n-input
 v-if="rule.sourceType === 'path'"
 v-model:value="rule.source.path"
 placeholder="token 或 data.user.token"
 size="small"
 />
 <n-input
 v-else
 v-model:value="rule.source.value"
 placeholder="固定值"
 size="small"
 />
 </label>
 </div>
 </div>
 </div>

 <div class="modal-actions">
 <n-button @click="mappingModalVisible = false">
 取消
 </n-button>
 <n-button
 type="primary"
 :disabled="!canSaveMapping"
 :loading="savingMapping"
 @click="handleSaveMapping"
 >
 保存
 </n-button>
 </div>
 </div>
 </n-modal>

 <n-modal
 v-model:show="saveLocalVisible"
 preset="card"
 title="保存到本地"
 style="width: min(560px, calc(100vw - 32px))"
 >
 <div class="save-local-form">
 <div class="save-local-summary">
 <div>
 <span>主体</span>
 <strong>{{ saveLocalItem?.account.companyName || saveLocalItem?.account.loginKey || '-' }}</strong>
 </div>
 <div>
 <span>文件名</span>
 <code>{{ saveLocalStatus?.fileName || '-' }}</code>
 </div>
 <div>
 <span>保存目录</span>
 <code>{{ saveLocalStatus?.directory || '-' }}</code>
 </div>
 </div>

 <label class="field-block">
 <span>保存位置</span>
 <n-select
 v-model:value="localCertSaveTarget"
 :options="localCertSaveTargetOptions"
 :disabled="saveLocalSaving"
 />
 </label>

 <div v-if="saveLocalLoading" class="save-local-hint">
 正在检查本地文件...
 </div>
 <div v-else-if="saveLocalError" class="save-local-error">
 {{ saveLocalError }}
 </div>
 <template v-else-if="saveLocalStatus">
 <div v-if="saveLocalStatus.exists" class="save-local-exists">
 <div class="save-local-exists-title">本地已存在同名文件</div>
 <div>最后修改时间：{{ saveLocalStatus.modifiedAt || '未知' }}</div>
 <div class="save-local-path">{{ saveLocalStatus.filePath }}</div>
 <n-checkbox v-model:checked="saveLocalOverwriteConfirmed">
 确认覆盖已有文件
 </n-checkbox>
 </div>
 <div v-else class="save-local-hint">
 本地暂无同名文件，可直接保存。
 </div>
 </template>
 </div>

 <div class="modal-actions">
 <n-button @click="saveLocalVisible = false">
 取消
 </n-button>
 <n-button
 type="primary"
 :loading="saveLocalSaving"
 :disabled="saveLocalLoading || Boolean(saveLocalError) || !saveLocalStatus || (saveLocalStatus.exists && !saveLocalOverwriteConfirmed)"
 @click="handleConfirmSaveLocal"
 >
 {{ saveLocalStatus?.exists ? '覆盖保存' : '保存' }}
 </n-button>
 </div>
 </n-modal>
 </main>
</template>

<style scoped>
.cert-query-page {
 width: 100%;
 height: 100%;
 min-height: 0;
 display: flex;
 flex-direction: column;
 overflow: hidden;
 color: var(--n-text-color-1, #333639);
 background:
 linear-gradient(180deg, rgba(240, 160, 32, 0.08), transparent 280px),
 var(--n-body-color, #f5f7fa);
}

.page-header {
 height: 64px;
 flex: none;
 padding: 0 28px;
 display: flex;
 align-items: center;
 justify-content: space-between;
 border-bottom: 1px solid var(--n-border-color, #e0e0e6);
 background-color: color-mix(in srgb, var(--n-card-color, #ffffff) 88%, transparent);
}

.header-left {
 min-width: 0;
 display: flex;
 align-items: center;
 gap: 12px;
}

.icon-link {
 width: 34px;
 height: 34px;
 flex: none;
 display: grid;
 place-items: center;
 border-radius: 6px;
 color: var(--n-text-color-2, #666666);
 transition: background-color 0.15s ease, color 0.15s ease;
}

.icon-link:hover {
 color: var(--n-primary-color, #18a058);
 background-color: var(--n-action-color, rgba(0, 0, 0, 0.04));
}

.title-mark {
 width: 40px;
 height: 40px;
 flex: none;
 display: grid;
 place-items: center;
 border-radius: 8px;
 color: #ffffff;
 background-color: #f0a020;
}

.title-copy {
 min-width: 0;
}

.title-copy h1 {
 margin-bottom: 2px;
 font-size: 18px;
 line-height: 1.2;
}

.page-shell {
 width: min(1240px, calc(100vw - 48px));
 margin: 0 auto;
 padding: 24px 0;
 flex: 1;
 min-height: 0;
 overflow: hidden;
 display: grid;
 grid-template-columns: minmax(360px, 440px) minmax(0, 1fr);
 gap: 18px;
 align-items: stretch;
}

.form-area {
 min-width: 0;
 min-height: 0;
 display: grid;
 align-content: start;
 gap: 18px;
 overflow-y: auto;
 padding-right: 6px;
}

.result-area {
 min-width: 0;
 min-height: 0;
 position: relative;
 display: flex;
 flex-direction: column;
}

.result-scroll {
 flex: 1;
 min-height: 0;
 overflow-y: auto;
 padding-right: 6px;
}

.back-to-top {
 position: absolute;
 right: 24px;
 bottom: 20px;
 z-index: 5;
 box-shadow: var(--shadow-sm, 0 4px 12px rgba(0, 0, 0, 0.12));
}

.panel {
 min-width: 0;
 padding: 20px;
 border: 1px solid var(--n-border-color, #e0e0e6);
 border-radius: 8px;
 background-color: var(--n-card-color, #ffffff);
 box-shadow: var(--shadow-sm, 0 1px 2px rgba(0, 0, 0, 0.05));
}

.panel-heading {
 margin-bottom: 16px;
}

.panel-heading h2 {
 font-size: 18px;
 line-height: 1.25;
}

.panel-heading-row {
 display: flex;
 align-items: center;
 justify-content: space-between;
 gap: 12px;
}

.datasource-grid,
.query-grid {
 display: grid;
 gap: 14px;
}

.datasource-grid {
 grid-template-columns: minmax(0, 1fr) 132px;
 opacity: 1;
 transition: opacity 0.15s ease;
}

.datasource-grid.is-loading {
 opacity: 0.6;
}

.password-field {
 grid-column: 1 / -1;
}

.field-block {
 min-width: 0;
 display: grid;
 gap: 7px;
}

.field-block > span {
 font-size: 13px;
 font-weight: 600;
 color: var(--n-text-color-2, #666666);
}

.field-block :deep(.n-input-number) {
 width: 100%;
}

.panel-actions {
 margin-top: 18px;
 display: flex;
 flex-wrap: wrap;
 justify-content: flex-end;
 gap: 8px;
}

.result-panel {
 min-height: 520px;
}

.result-list {
 display: grid;
 gap: 14px;
}

.result-item {
 min-width: 0;
 padding: 16px;
 border: 1px solid var(--n-border-color, #e0e0e6);
 border-radius: 8px;
 background-color: var(--n-action-color, rgba(0, 0, 0, 0.025));
}

.result-item-header {
 display: flex;
 flex-wrap: wrap;
 align-items: flex-start;
 gap: 10px 8px;
}

.result-title {
 width: 100%;
 min-width: 0;
 display: flex;
 align-items: center;
 flex-wrap: wrap;
 gap: 8px;
}

.result-title strong {
 min-width: 0;
 overflow-wrap: anywhere;
 font-size: 15px;
}

.meta-grid {
 margin-top: 14px;
 display: grid;
 grid-template-columns: repeat(2, minmax(0, 1fr));
 gap: 8px;
}

.meta-grid > div {
 min-width: 0;
 padding: 9px 10px;
 border-radius: 6px;
 background-color: var(--n-card-color, #ffffff);
}

.meta-grid dt {
 margin-bottom: 3px;
 font-size: 12px;
 color: var(--n-text-color-3, #999999);
}

.meta-grid dd {
 min-width: 0;
 overflow-wrap: anywhere;
 font-family: var(--font-family-mono, Consolas, monospace);
 font-size: 12px;
 color: var(--n-text-color-1, #333639);
}

.cert-info {
 max-height: 360px;
 margin-top: 12px;
 padding: 12px;
 border: 1px solid var(--n-border-color, #e0e0e6);
 border-radius: 8px;
 overflow: auto;
 white-space: pre-wrap;
 overflow-wrap: anywhere;
 color: var(--n-text-color-1, #333639);
 background-color: var(--n-card-color, #ffffff);
 font-family: var(--font-family-mono, Consolas, monospace);
 font-size: 12px;
 line-height: 1.6;
 user-select: text;
}

.query-hint {
 display: block;
 margin-top: 10px;
 font-size: 12px;
 line-height: 1.5;
}

.manual-block {
 margin-top: 12px;
 display: grid;
 gap: 8px;
}

.manual-header {
 display: flex;
 align-items: baseline;
 flex-wrap: wrap;
 gap: 8px;
 font-size: 13px;
 font-weight: 600;
 color: var(--n-text-color-2, #666666);
}

.manual-header :deep(.n-text) {
 font-weight: 400;
 font-size: 12px;
}

.manual-input {
 font-family: var(--font-family-mono, Consolas, monospace);
}

.sql-block {
 border: 1px solid var(--n-border-color, #e0e0e6);
 border-radius: 8px;
 background-color: var(--n-card-color, #ffffff);
}

.sql-header {
 display: flex;
 align-items: center;
 justify-content: space-between;
 padding: 8px 12px;
 border-bottom: 1px solid var(--n-border-color, #e0e0e6);
 font-size: 12px;
 font-weight: 600;
 color: var(--n-text-color-2, #666666);
}

.sql-text {
 max-height: 260px;
 margin: 0;
 padding: 12px;
 overflow: auto;
 white-space: pre-wrap;
 overflow-wrap: anywhere;
 font-family: var(--font-family-mono, Consolas, monospace);
 font-size: 12px;
 line-height: 1.6;
 color: var(--n-text-color-1, #333639);
 user-select: text;
}

.empty-result,
.empty-cert {
 display: grid;
 place-items: center;
 border: 1px dashed var(--n-border-color, #e0e0e6);
 border-radius: 8px;
}

.empty-result {
 min-height: 420px;
}

.empty-cert {
 min-height: 120px;
 margin-top: 12px;
}

.mapping-modal-form {
 display: grid;
 gap: 14px;
}

.save-local-form {
 display: grid;
 gap: 14px;
}

.save-local-summary {
 display: grid;
 gap: 8px;
 padding: 12px;
 border: 1px solid var(--n-border-color, #e0e0e6);
 border-radius: 8px;
 font-size: 13px;
}

.save-local-summary > div {
 min-width: 0;
 display: flex;
 gap: 10px;
}

.save-local-summary span {
 flex: none;
 width: 64px;
 color: var(--n-text-color-3, #999999);
}

.save-local-summary strong,
.save-local-summary code {
 min-width: 0;
 overflow-wrap: anywhere;
}

.save-local-hint {
 font-size: 13px;
 color: var(--n-text-color-3, #999999);
}

.save-local-error {
 font-size: 13px;
 color: var(--n-error-color, #d03050);
}

.save-local-exists {
 display: grid;
 gap: 8px;
 padding: 12px;
 border: 1px solid var(--n-warning-color, #f0a020);
 border-radius: 8px;
 background-color: rgba(240, 160, 32, 0.08);
 font-size: 13px;
}

.save-local-exists-title {
 font-weight: 600;
 color: var(--n-warning-color, #f0a020);
}

.save-local-path {
 overflow-wrap: anywhere;
 font-family: var(--font-family-mono, Consolas, monospace);
 font-size: 12px;
 color: var(--n-text-color-2, #666666);
}

.modal-actions {
 display: flex;
 justify-content: flex-end;
 gap: 8px;
 margin-top: 6px;
}

.storage-rules-section {
 border: 1px solid var(--n-border-color, #e0e0e6);
 border-radius: 8px;
 padding: 14px;
}

.storage-rules-header {
 display: flex;
 align-items: center;
 justify-content: space-between;
 margin-bottom: 12px;
 font-size: 13px;
 font-weight: 600;
 color: var(--n-text-color-2, #666666);
}

.storage-rules-empty {
 text-align: center;
 padding: 16px;
 color: var(--n-text-color-3, #999999);
 font-size: 13px;
}

.storage-rule-item {
 padding: 12px;
 border: 1px solid var(--n-border-color, #e0e0e6);
 border-radius: 6px;
 margin-bottom: 10px;
 background-color: var(--n-action-color, rgba(0, 0, 0, 0.02));
}

.storage-rule-item:last-child {
 margin-bottom: 0;
}

.storage-rule-row {
 display: flex;
 align-items: flex-end;
 gap: 10px;
 margin-bottom: 10px;
}

.storage-rule-row:last-child {
 margin-bottom: 0;
}

.field-inline {
 display: flex;
 flex-direction: column;
 gap: 4px;
}

.field-inline > span {
 font-size: 12px;
 color: var(--n-text-color-3, #999999);
}

.storage-rule-actions {
 display: flex;
 gap: 4px;
 margin-left: auto;
}

@media (max-width: 960px) {
 .page-shell {
 grid-template-columns: 1fr;
 grid-template-rows: auto minmax(0, 1fr);
 }

 .form-area {
 overflow-y: visible;
 padding-right: 0;
 }

 .result-scroll {
 padding-right: 0;
 }
}

@media (max-width: 720px) {
 .page-header {
 height: 56px;
 padding: 0 16px;
 }

 .title-mark {
 width: 34px;
 height: 34px;
 }

 .title-copy h1 {
 font-size: 16px;
 }

 .title-copy :deep(.n-text) {
 display: none;
 }

 .page-shell {
 width: calc(100vw - 28px);
 padding: 20px 0;
 }

 .panel {
 padding: 16px;
 }

 .datasource-grid,
 .meta-grid {
 grid-template-columns: 1fr;
 }

 .panel-heading-row {
 align-items: flex-start;
 }
}

@media (max-width: 420px) {
 .panel-actions {
 flex-direction: column;
 }

 .panel-actions :deep(.n-button),
 .result-item-header :deep(.n-button) {
 width: 100%;
 }

 .result-item-header {
 flex-direction: column;
 }
}
</style>
