<script setup lang="ts">
// 说明: 支持文件选择，SSL证书相关文件
import { open, save } from '@tauri-apps/plugin-dialog'
import { computed } from 'vue'

import { buildTimestampedFileName } from '@/utils/app/export'

const props = withDefaults(
  defineProps<{
    filePrefix?: string
    /** 单扩展名（与 fileExtensions 二选一，优先 fileExtensions） */
    fileSuffix?: string
    /** 文件对话框允许的扩展名列表 */
    fileExtensions?: string[]
  }>(),
  { filePrefix: '', fileSuffix: '', fileExtensions: undefined },
)
const model = defineModel<string>({ default: '' })

const dialogExtensions = computed(() =>
  props.fileExtensions?.length ? props.fileExtensions : props.fileSuffix ? [props.fileSuffix] : [],
)

const defaultExt = computed(() => dialogExtensions.value[0] ?? props.fileSuffix)

async function openDialog(): Promise<void> {
  const exts = dialogExtensions.value
  // Linux 门户（Snap/Flatpak）要求过滤器 name 非空；空串会让文件框直接打不开。
  // 与 pickSavePath 一致：用扩展名大写作为显示名。TLS 选文件不传 filters，所以不受影响。
  const filters = exts.length
    ? [{ name: exts.map(ext => ext.toUpperCase()).join(', '), extensions: exts }]
    : []
  let file: string | null = null
  if (props.filePrefix) {
    const fileName = buildTimestampedFileName(props.filePrefix, defaultExt.value)
    file = await save({ filters, defaultPath: fileName })
  } else {
    file = await open({ multiple: false, directory: false, filters })
  }
  if (file) model.value = file
}
</script>
<template>
  <el-input v-bind="$attrs" v-model="model" clearable>
    <template #append>
      <el-button type="primary" @click="openDialog">...</el-button>
    </template>
  </el-input>
</template>
