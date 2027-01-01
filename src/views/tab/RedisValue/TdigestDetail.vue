<script setup lang="ts">
// TDigest 主区：常用分位 + 按分位或数值查询。观测值列不出来。
import { computed, inject, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import type { MeColumn } from '@/components/me-table/column'
import { shareProvideKey } from '@/types/me-interface'
import type { RedisKey_Deserialize } from '@/types/tauri-specta'
import { meCommands, meConfirm, meErr, meOk } from '@/utils/app/util'
import { formatTdigestDisplay, parseTdigestQuery } from '@/utils/redis/sketch'

type QueryKind = 'quantile' | 'cdf'
type QueryRow = { kind: QueryKind; input: string; result: string }
type SummaryItem = { key: string; label: string; value: string }

const props = defineProps<{
  canEdit: boolean
  infoCommand: string
  observations: number
  redisKey: RedisKey_Deserialize | null // 已加载值对应的键；换键完成前不要改用 share.redisKey
}>()
const emit = defineEmits<{ insert: []; info: []; changed: [] }>()

const { t } = useI18n()
const share = inject(shareProvideKey)!

const loading = ref(false)
const querying = ref(false)
const queryKind = ref<QueryKind>('quantile')
const queryText = ref('')
const history = ref<QueryRow[]>([])
const summary = ref<Record<string, string>>({})
// 换键或观测数变化时递增，丢掉上一轮还没回来的 summary / 查询
let viewSeq = 0

const empty = computed(() => props.observations <= 0)
const queryPlaceholder = computed(() =>
  queryKind.value === 'quantile'
    ? t('redisValue.tdigestQuantilePlaceholder')
    : t('redisValue.tdigestCdfPlaceholder'),
)
const queryOptions = computed(() => [
  { label: t('redisValue.tdigestQuantile'), value: 'quantile' },
  { label: t('redisValue.tdigestCdf'), value: 'cdf' },
])

const summaryItems = computed<SummaryItem[]>(() =>
  (
    [
      ['min', 'MIN'],
      ['max', 'MAX'],
      ['p50', 'P50'],
      ['p90', 'P90'],
      ['p95', 'P95'],
      ['p99', 'P99'],
    ] as const
  ).map(([key, label]) => ({ key, label, value: formatTdigestDisplay(summary.value[key]) })),
)

const historyColumns = computed<MeColumn<QueryRow>[]>(() => [
  {
    key: 'kind',
    prop: 'kind',
    title: t('redisValue.tdigestQueryKind'),
    width: 100,
    sortable: false,
    formatter: row =>
      row.kind === 'quantile' ? t('redisValue.tdigestQuantile') : t('redisValue.tdigestCdf'),
  },
  {
    key: 'input',
    prop: 'input',
    title: t('redisValue.tdigestQueryInput'),
    minWidth: 140,
    sortable: false,
  },
  {
    key: 'result',
    prop: 'result',
    title: t('redisValue.sketchResult'),
    minWidth: 140,
    sortable: false,
    formatter: row => formatTdigestDisplay(row.result),
  },
])

async function loadSummary() {
  const conn = share.conn
  const rk = props.redisKey
  if (!conn || !rk) return
  const seq = viewSeq
  loading.value = true
  try {
    const items = await meCommands.fieldQuery(conn.id, { key: rk, items: [], kind: 'summary' })
    if (seq !== viewSeq) return
    const next: Record<string, string> = {}
    for (const item of items) next[item.value] = item.result ?? ''
    summary.value = next
  } finally {
    if (seq === viewSeq) loading.value = false
  }
}

async function runQuery() {
  const parsed = parseTdigestQuery(queryText.value, queryKind.value)
  if ('error' in parsed) {
    meErr(
      t(
        parsed.error === 'quantile'
          ? 'redisValue.tdigestQuantileInvalid'
          : parsed.error === 'number'
            ? 'fieldAdd.tdigestValueInvalid'
            : 'redisValue.tdigestQueryRequired',
      ),
    )
    return
  }
  const conn = share.conn
  const rk = props.redisKey
  if (!conn || !rk) return
  const seq = viewSeq
  querying.value = true
  try {
    const items = await meCommands.fieldQuery(conn.id, {
      key: rk,
      items: parsed.items,
      kind: queryKind.value,
    })
    if (seq !== viewSeq) return
    const rows = items.map(item => ({
      kind: queryKind.value,
      input: item.value,
      result: item.result ?? '',
    }))
    history.value = [...rows, ...history.value]
  } finally {
    if (seq === viewSeq) querying.value = false
  }
}

function confirmReset() {
  void meConfirm(t('redisValue.tdigestResetConfirm'), resetDigest)
}

async function resetDigest() {
  const conn = share.conn
  const rk = props.redisKey
  if (!conn || !rk) return
  await meCommands.fieldDel(conn.id, {
    key: rk,
    fieldIndex: -1,
    fieldKey: '',
    fieldValue: '',
    streamId: '',
  })
  meOk(t('redisValue.tdigestResetOk'))
  history.value = []
  emit('changed')
}

watch(
  () => [share.conn?.id, props.redisKey?.key, props.redisKey?.bytes, props.observations] as const,
  () => {
    viewSeq++
    queryText.value = ''
    history.value = []
    summary.value = {}
    querying.value = false
    void loadSummary()
  },
  // 等父级按新类型卸掉本页后再查，避免换到非 TDigest 键时仍发出 fieldQuery
  { immediate: true, flush: 'post' },
)
</script>

<template>
  <div class="tdigest-detail me-flex">
    <div class="tdigest-summary" v-loading="loading">
      <div v-for="item in summaryItems" :key="item.key" class="tdigest-stat">
        <div class="tdigest-stat-label">{{ item.label }}</div>
        <div class="tdigest-stat-value" :title="item.value">{{ item.value }}</div>
      </div>
    </div>

    <div class="tdigest-toolbar me-flex">
      <el-segmented v-model="queryKind" :options="queryOptions" />
      <el-input
        v-model="queryText"
        :placeholder="queryPlaceholder"
        :readonly="querying"
        clearable
        class="tdigest-query-input"
        @keyup.enter="runQuery">
        <template #suffix>
          <div class="keyword-suffix">
            <me-icon icon="me-icon-search" class="suffix-icon-btn" @click.stop="runQuery" />
          </div>
        </template>
      </el-input>
      <div class="tdigest-toolbar-actions">
        <el-button @click="emit('info')">{{ props.infoCommand }}</el-button>
        <el-button v-if="canEdit" icon="el-icon-plus" @click="emit('insert')">
          {{ t('redisValue.insertRow') }}
        </el-button>
        <el-dropdown v-if="canEdit" placement="bottom-end" @command="confirmReset">
          <el-button icon="el-icon-arrow-down">{{ t('redisValue.fieldCommands') }}</el-button>
          <template #dropdown>
            <el-dropdown-menu>
              <el-dropdown-item command="reset">{{
                t('redisValue.tdigestReset')
              }}</el-dropdown-item>
            </el-dropdown-menu>
          </template>
        </el-dropdown>
      </div>
    </div>

    <el-empty
      v-if="!history.length"
      :description="empty ? t('redisValue.tdigestEmpty') : t('redisValue.tdigestNoMembers')" />
    <me-table v-else class="tdigest-history" :data="history" :columns="historyColumns">
      <template #footer-center>
        <el-text type="info">{{ t('redisValue.tdigestQueryHistoryNote') }}</el-text>
      </template>
    </me-table>
  </div>
</template>

<style scoped lang="scss">
.tdigest-detail {
  flex: 1;
  min-height: 0;
  flex-direction: column;
}

.tdigest-summary {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 8px;
  flex-shrink: 0;
}

.tdigest-stat {
  min-width: 0;
  padding: 10px 12px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 6px;
  background: var(--el-fill-color-blank);
}

.tdigest-stat-label {
  font-size: 12px;
  color: var(--el-text-color-secondary);
  line-height: 1.2;
}

.tdigest-stat-value {
  margin-top: 6px;
  font-size: 18px;
  font-weight: 600;
  line-height: 1.3;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tdigest-toolbar {
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
  margin-top: 10px;
}

.tdigest-query-input {
  width: 260px;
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

.tdigest-toolbar-actions {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;

  :deep(.el-button + .el-button) {
    margin-left: 0;
  }
}

.tdigest-detail :deep(.el-empty) {
  flex: 1;
  margin-top: 10px;
}

.tdigest-history {
  flex: 1;
  min-height: 0;
  margin-top: 10px;
}
</style>
