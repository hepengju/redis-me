<script setup lang="ts">
// Bloom / BloomFltr 主区：未查询时空态；查询后列出本次记录，不是全部成员。
import { computed, inject, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import type { MeColumn } from '@/components/me-table/column'
import { shareProvideKey } from '@/types/me-interface'
import { meCommands, meErr } from '@/utils/app/util'
import { IPC_WIRE_FORMAT, meViewToWire } from '@/utils/codec/format'

type QueryRow = { element: string; hit: boolean }

const props = defineProps<{ canEdit: boolean; infoCommand: string }>()
const emit = defineEmits<{ insert: []; info: [] }>()

const { t } = useI18n()
const share = inject(shareProvideKey)!

const querying = ref(false)
const queryText = ref('')
const history = ref<QueryRow[]>([])

const historyColumns = computed<MeColumn<QueryRow>[]>(() => [
  {
    key: 'element',
    prop: 'element',
    title: t('redisValue.element'),
    minWidth: 160,
    sortable: false,
  },
  {
    key: 'result',
    prop: 'hit',
    title: t('redisValue.sketchResult'),
    width: 140,
    sortable: false,
    formatter: row =>
      row.hit ? t('redisValue.sketchMaybeExists') : t('redisValue.sketchNotExists'),
  },
])

async function runQuery() {
  const conn = share.conn
  const rk = share.redisKey
  const text = queryText.value
  if (!conn || !rk) return
  if (!text) {
    meErr(t('fieldAdd.elementRequired'))
    return
  }
  querying.value = true
  try {
    let wire: string
    try {
      wire = meViewToWire(text, 'utf8')
    } catch (e) {
      meErr(e instanceof Error ? e.message : String(e))
      return
    }
    const items = await meCommands.fieldQuery(conn.id, {
      key: rk,
      items: [wire],
      valFmt: IPC_WIRE_FORMAT,
    })
    const hit = items[0]?.exists === true
    history.value = [{ element: text, hit }, ...history.value]
  } finally {
    querying.value = false
  }
}

watch(
  () => [share.conn?.id, share.redisKey?.key, share.redisKey?.bytes] as const,
  () => {
    queryText.value = ''
    history.value = []
  },
)
</script>

<template>
  <div class="sketch-detail me-flex">
    <div class="sketch-toolbar me-flex">
      <el-input
        v-model="queryText"
        :placeholder="t('redisValue.sketchQueryPlaceholder')"
        :readonly="querying"
        clearable
        class="sketch-query-input"
        @keyup.enter="runQuery">
        <template #suffix>
          <!-- 与字段扫描框相同：清掉按钮和搜索图标之间留空 -->
          <div class="keyword-suffix">
            <me-icon icon="me-icon-search" class="suffix-icon-btn" @click.stop="runQuery" />
          </div>
        </template>
      </el-input>
      <div class="sketch-toolbar-actions">
        <el-button @click="emit('info')">{{ props.infoCommand }}</el-button>
        <el-button v-if="canEdit" icon="el-icon-plus" @click="emit('insert')">
          {{ t('redisValue.insertRow') }}
        </el-button>
      </div>
    </div>

    <el-empty v-if="!history.length" :description="t('redisValue.sketchNoMembers')" />
    <me-table v-else class="sketch-history" :data="history" :columns="historyColumns">
      <template #footer-center>
        <el-text type="info">{{ t('redisValue.sketchQueryHistoryNote') }}</el-text>
      </template>
    </me-table>
  </div>
</template>

<style scoped lang="scss">
.sketch-detail {
  flex: 1;
  min-height: 0;
  flex-direction: column;
}

.sketch-toolbar {
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}

.sketch-query-input {
  // 比字段扫描框略宽，放下「查询是否存在」和右侧两个图标
  width: 280px;
  flex-shrink: 0;

  .keyword-suffix {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-left: 6px;
  }

  .suffix-icon-btn {
    cursor: pointer;
    font-size: 16px;

    &:hover {
      opacity: 0.75;
    }
  }
}

.sketch-toolbar-actions {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;

  // Element Plus 相邻按钮默认再加 12px，和 gap 叠在一起会显得空
  :deep(.el-button + .el-button) {
    margin-left: 0;
  }
}

.sketch-detail :deep(.el-empty) {
  flex: 1;
  margin-top: 10px;
}

.sketch-history {
  flex: 1;
  min-height: 0;
  margin-top: 10px;
}
</style>
