<script setup lang="ts">
// PathHash 祖先路径弹框：PHPREFIXES 从长到短列出查询串的祖先
import { useI18n } from 'vue-i18n'

const visible = defineModel<boolean>({ required: true })
const query = defineModel<string>('query', { required: true })

defineProps<{
  rows: string[]
  loading: boolean
  queried: boolean
  displayPath: (wire: string) => string
}>()

const emit = defineEmits<{ query: []; pick: [path: string] }>()
const { t } = useI18n()
</script>

<template>
  <el-dialog v-model="visible" :title="t('redisValue.pathhashPrefixes')" width="480px">
    <el-input
      v-model="query"
      :placeholder="t('redisValue.pathhashPrefixesPlaceholder')"
      clearable
      @keyup.enter="emit('query')" />
    <el-empty
      v-if="queried && !loading && rows.length === 0"
      :description="t('redisValue.pathhashPrefixesEmpty')" />
    <div v-else v-loading="loading" style="margin-top: 12px">
      <div
        v-for="(item, idx) in rows"
        :key="idx"
        style="padding: 4px 0; cursor: pointer"
        @click="emit('pick', item)">
        {{ item ? displayPath(item) : t('redisValue.pathhashEmptyPath') }}
      </div>
    </div>
  </el-dialog>
</template>
