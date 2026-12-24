<script setup lang="ts">
// 实时流表格保留条数：仅当前页面临时生效，关闭页签后回到默认 1 万
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import { isZh } from '@/utils/app/util'
import { realtimeMaxRowsFromUnits, realtimeMaxRowsToUnits } from '@/utils/redis/realtime-stream'

const maxRows = defineModel<number>({ required: true })
const { t } = useI18n()

// 数字框绑展示单位：中文 1～10 + 万，英文 10～100 + K；清空由 value-on-clear 回到下限
const units = computed({
  get: () => realtimeMaxRowsToUnits(maxRows.value, isZh.value),
  set: value => {
    maxRows.value = realtimeMaxRowsFromUnits(value, isZh.value)
  },
})
</script>

<template>
  <el-tooltip :content="t('meTable.maxRowsTip')" placement="top" :show-after="300">
    <span class="realtime-max-rows">
      <span class="realtime-max-rows-label">{{ t('meTable.maxRows') }}</span>
      <el-input-number
        v-model="units"
        :min="isZh ? 1 : 10"
        :max="isZh ? 10 : 100"
        :step="isZh ? 1 : 10"
        step-strictly
        :value-on-clear="isZh ? 1 : 10">
        <template #suffix>{{ isZh ? '万' : 'K' }}</template>
      </el-input-number>
    </span>
  </el-tooltip>
</template>

<style scoped lang="scss">
.realtime-max-rows {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin-left: 10px;
  flex-shrink: 0;
}

.realtime-max-rows-label {
  color: var(--el-text-color-secondary);
  white-space: nowrap;
}

// 沿用默认左右 42px 内边距，避免万 / K 贴住加减按钮
:deep(.el-input-number) {
  width: 122px;
}
</style>
