<script setup>
import { computed, ref, watch } from 'vue'
import { NButton, NModal, NRadio, NRadioGroup, NTag, NText } from 'naive-ui'
import {
  SYSTEM_DEFAULT_BROWSER_ID,
  browsers,
  checkLocalBrowserPort,
  lastSelectedBrowserId,
  normalizeBrowserSelection
} from '@/composables/localBrowsers'

const props = defineProps({
  show: { type: Boolean, default: false },
  title: { type: String, default: '选择浏览器' },
  description: { type: String, default: '' },
  confirmText: { type: String, default: '确定打开' },
  busy: { type: Boolean, default: false }
})

const emit = defineEmits(['update:show', 'confirm', 'manage'])

const pendingSelection = ref(SYSTEM_DEFAULT_BROWSER_ID)
const portStatuses = ref({})

const options = computed(() => [
  {
    value: SYSTEM_DEFAULT_BROWSER_ID,
    label: '系统默认浏览器',
    port: null
  },
  ...browsers.value.map(browser => ({
    value: browser.id,
    label: browser.name || '未命名浏览器',
    port: browser.port
  }))
])

const selectedPortStatus = computed(() => portStatuses.value[pendingSelection.value] || null)

async function refreshPortStatuses() {
  const entries = await Promise.all(browsers.value.map(async (browser) => {
    const status = await checkLocalBrowserPort(browser.port)
    return [browser.id, status]
  }))
  portStatuses.value = Object.fromEntries(entries)
}

watch(() => props.show, (show) => {
  if (!show) return
  pendingSelection.value = normalizeBrowserSelection(lastSelectedBrowserId.value)
  portStatuses.value = {}
  refreshPortStatuses()
})

const close = () => emit('update:show', false)
const confirm = () => emit('confirm', pendingSelection.value)
const manage = () => emit('manage')
</script>

<template>
  <n-modal
    :show="show"
    preset="card"
    :title="title"
    style="width: min(500px, calc(100vw - 32px))"
    @update:show="value => emit('update:show', value)"
  >
    <div class="browser-picker">
      <n-text v-if="description" depth="3" class="browser-picker-description">
        {{ description }}
      </n-text>

      <n-radio-group v-model:value="pendingSelection" class="browser-picker-list">
        <div v-for="item in options" :key="item.value" class="browser-option">
          <n-radio :value="item.value">
            <span class="browser-option-name">{{ item.label }}</span>
          </n-radio>
          <div class="browser-option-meta">
            <span v-if="item.port" class="browser-option-port">{{ item.port }}</span>
            <n-tag
              v-if="item.port && portStatuses[item.value] && !portStatuses[item.value].available"
              type="warning"
              size="small"
            >
              端口占用
            </n-tag>
          </div>
        </div>
      </n-radio-group>

      <n-text v-if="!browsers.length" depth="3" class="browser-picker-empty">
        暂未配置本地浏览器，可使用系统默认浏览器，或点击「管理浏览器」添加。
      </n-text>

      <n-text
        v-if="selectedPortStatus && !selectedPortStatus.available"
        type="warning"
        class="browser-picker-warning"
      >
        {{ selectedPortStatus.message }}，确认后将尝试复用已打开的浏览器环境打开。
      </n-text>
    </div>

    <template #footer>
      <div class="browser-picker-actions">
        <n-button @click="manage">管理浏览器</n-button>
        <div class="browser-picker-confirm">
          <n-button @click="close">取消</n-button>
          <n-button type="primary" :loading="busy" @click="confirm">
            {{ confirmText }}
          </n-button>
        </div>
      </div>
    </template>
  </n-modal>
</template>

<style scoped>
.browser-picker {
  display: grid;
  gap: 14px;
}

.browser-picker-description {
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.browser-picker-list {
  display: grid;
  gap: 10px;
}

.browser-option {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  min-height: 32px;
  padding: 8px 10px;
  border-radius: 8px;
  background-color: var(--n-action-color, rgba(0, 0, 0, 0.04));
}

.browser-option-name {
  font-weight: 500;
}

.browser-option-meta {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}

.browser-option-port {
  font-size: 12px;
  color: var(--n-text-color-3, #888888);
  font-variant-numeric: tabular-nums;
}

.browser-picker-empty,
.browser-picker-warning {
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.browser-picker-actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
}

.browser-picker-confirm {
  display: flex;
  gap: 8px;
}
</style>
