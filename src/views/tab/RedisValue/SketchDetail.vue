<script setup lang="ts">
// Bloom / Cuckoo / CMS 主区：未查询时空态；查询后列出本次记录，不是全部成员。
import { computed, inject, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import type { MeColumn } from '@/components/me-table/column'
import { shareProvideKey } from '@/types/me-interface'
import { meCommands, meConfirm, meErr, meOk, meWarn } from '@/utils/app/util'
import { IPC_WIRE_FORMAT, meViewToWire } from '@/utils/codec/format'
import { isCmsType, isCuckooType } from '@/utils/redis/sketch'

type QueryRow = { element: string; hit: boolean; count: number | null }

const props = defineProps<{ canEdit: boolean; infoCommand: string; sketchType: string }>()
const emit = defineEmits<{ insert: []; info: []; changed: [] }>()

const { t } = useI18n()
const share = inject(shareProvideKey)!

const querying = ref(false)
const queryText = ref('')
const history = ref<QueryRow[]>([])

const cuckooType = computed(() => isCuckooType(props.sketchType))
const cmsType = computed(() => isCmsType(props.sketchType))

const emptyText = computed(() => {
  if (cuckooType.value) return t('redisValue.cuckooNoMembers')
  if (cmsType.value) return t('redisValue.cmsNoMembers')
  return t('redisValue.sketchNoMembers')
})
const queryPlaceholder = computed(() =>
  cmsType.value ? t('redisValue.cmsQueryPlaceholder') : t('redisValue.sketchQueryPlaceholder'),
)
const historyNote = computed(() => {
  if (cuckooType.value) return t('redisValue.cuckooQueryHistoryNote')
  if (cmsType.value) return t('redisValue.cmsQueryHistoryNote')
  return t('redisValue.sketchQueryHistoryNote')
})

const historyColumns = computed<MeColumn<QueryRow>[]>(() => {
  const cols: MeColumn<QueryRow>[] = [
    {
      key: 'element',
      prop: 'element',
      title: t('redisValue.element'),
      minWidth: 160,
      sortable: false,
    },
  ]
  // CMS 只回估算计数，没有是否存在列
  if (!cmsType.value) {
    cols.push({
      key: 'result',
      prop: 'hit',
      title: t('redisValue.sketchResult'),
      width: 140,
      sortable: false,
      formatter: row =>
        row.hit ? t('redisValue.sketchMaybeExists') : t('redisValue.sketchNotExists'),
    })
  }
  if (cuckooType.value || cmsType.value) {
    cols.push({
      key: 'count',
      prop: 'count',
      title: t('redisValue.topkCount'),
      width: 140,
      sortable: false,
      formatter: row => (row.count == null ? '' : String(row.count)),
    })
  }
  if (cuckooType.value && props.canEdit) {
    cols.push({ key: 'action', title: t('action'), width: 70, align: 'center', sortable: false })
  }
  return cols
})

async function queryElement(text: string): Promise<QueryRow | null> {
  const conn = share.conn
  const rk = share.redisKey
  if (!conn || !rk) return null
  let wire: string
  try {
    wire = meViewToWire(text, 'utf8')
  } catch (e) {
    meErr(e instanceof Error ? e.message : String(e))
    return null
  }
  const items = await meCommands.fieldQuery(conn.id, {
    key: rk,
    items: [wire],
    valFmt: IPC_WIRE_FORMAT,
  })
  const item = items[0]
  return { element: text, hit: item?.exists === true, count: item?.count ?? null }
}

async function runQuery() {
  const text = queryText.value
  if (!text) {
    meErr(t('fieldAdd.elementRequired'))
    return
  }
  querying.value = true
  try {
    const row = await queryElement(text)
    if (row) history.value = [row, ...history.value]
  } finally {
    querying.value = false
  }
}

function replaceHistory(index: number, next: QueryRow) {
  history.value = history.value.map((item, i) => (i === index ? next : item))
}

async function confirmDelete(row: QueryRow, index: number) {
  // 记录可能已过期。CF.DEL 删掉从未加入的元素可能损坏过滤器，先再查一次
  const latest = await queryElement(row.element)
  if (!latest) return
  replaceHistory(index, latest)
  if (!latest.hit) {
    meWarn(t('redisValue.cuckooDeleteAbsent'))
    return
  }
  void meConfirm(t('redisValue.deleteConfirm'), () => deleteCopy(row, index))
}

async function deleteCopy(row: QueryRow, index: number) {
  const conn = share.conn
  const rk = share.redisKey
  if (!conn || !rk) return
  let wire: string
  try {
    wire = meViewToWire(row.element, 'utf8')
  } catch (e) {
    meErr(e instanceof Error ? e.message : String(e))
    return
  }
  await meCommands.fieldDel(conn.id, {
    key: rk,
    fieldIndex: -1,
    fieldKey: '',
    fieldValue: wire,
    streamId: '',
    valFmt: IPC_WIRE_FORMAT,
  })
  meOk(t('deleteOk'))
  emit('changed')
  const next = await queryElement(row.element)
  if (next) replaceHistory(index, next)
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
        :placeholder="queryPlaceholder"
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

    <el-empty v-if="!history.length" :description="emptyText" />
    <me-table v-else class="sketch-history" :data="history" :columns="historyColumns">
      <template #header-action>
        <div class="sketch-action">{{ t('action') }}</div>
      </template>
      <template #cell-action="{ row, index }">
        <!-- 插槽层撑满整格，图标要自己居中；未命中不提供删除 -->
        <div class="sketch-action">
          <me-icon
            v-if="row.hit"
            :info="t('delete')"
            icon="el-icon-delete"
            class="icon-btn"
            @click.stop="confirmDelete(row, index)" />
        </div>
      </template>
      <template #footer-center>
        <el-text type="info">{{ historyNote }}</el-text>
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

.sketch-action {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
}
</style>
