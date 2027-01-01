<script setup lang="ts">
// PathHash 工具栏：路径内返回列表，右侧打开祖先查询
import { useI18n } from 'vue-i18n'

defineProps<{
  inPath: boolean
  pathText: string
  showPrefixes: boolean
  section: 'browse' | 'prefixes'
}>()

const emit = defineEmits<{ back: []; prefixes: [] }>()
const { t } = useI18n()
</script>

<template>
  <template v-if="section === 'browse'">
    <!-- 路径是字节串，不按分隔符拆成面包屑 -->
    <el-button v-if="inPath" style="margin-left: 10px" @click="emit('back')">
      {{ t('redisValue.pathhashBack') }}
    </el-button>
    <el-text v-if="inPath" truncated style="margin-left: 8px; max-width: 240px">
      {{ pathText }}
    </el-text>
  </template>
  <!-- 祖先查询放右侧，避免随前缀框和当前路径宽度左右挪 -->
  <el-button v-else-if="showPrefixes" style="margin-left: 10px" @click="emit('prefixes')">
    {{ t('redisValue.pathhashPrefixes') }}
  </el-button>
</template>
