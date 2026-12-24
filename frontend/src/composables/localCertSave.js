import { ref } from 'vue'

export const localCertSaveTargetOptions = ['work', 'work1', 'work2'].map(value => ({
  label: value,
  value
}))

// 只在当前应用会话内存中记住上次选择，不写入配置文件
export const localCertSaveTarget = ref('work')
