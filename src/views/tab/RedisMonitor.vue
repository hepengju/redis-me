<script setup lang="ts">
// #region 导入
import { listen } from '@tauri-apps/api/event'
import { computed, inject, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import type { MeColumn } from '@/components/me-table/column'
import NodeList from '@/components/MeNodeList.vue'
import MeRealtimeMaxRows from '@/components/MeRealtimeMaxRows.vue'
import { shareProvideKey } from '@/types/me-interface'
import { meConfirm, meCommands, meOk } from '@/utils/app/util'
import { createRealtimeStream, REALTIME_MAX_ROWS_DEFAULT } from '@/utils/redis/realtime-stream'
// #endregion

// #region 核心状态

const { t } = useI18n()
// 共享数据
const share = inject(shareProvideKey)!

const node = ref('')
const keyword = ref('')
const monitoring = ref(false)

const maxRows = ref(REALTIME_MAX_ROWS_DEFAULT)

// 与 Tauri `monitor` 事件单条一致（表格列 datetime / command）；payload 是一批
interface MonitorRow {
  id?: string
  datetime?: string
  command?: string
}
// 后端已合批，收到一批立刻并入
const stream = createRealtimeStream<MonitorRow>({ maxRows })
const dataList = stream.list

// 列描述：时间列导出/悬停保留完整日期时间（取 prop 原值），单元格经 #cell-datetime 只显时分秒（与迁移前一致）
const monitorColumns = computed<MeColumn[]>(() => [
  { key: 'datetime', prop: 'datetime', title: t('redisMonitor.time'), width: 118 },
  {
    key: 'command',
    prop: 'command',
    title: t('redisMonitor.command'),
    minWidth: 200,
    searchable: true,
  },
])

// 监控函数防抖
const loading = ref(false)
const monitor = async () => {
  loading.value = true
  try {
    if (monitoring.value) {
      unlisten?.()
      await meCommands.monitorStop(share.conn!.id)
      monitoring.value = false
      meOk(t('redisMonitor.monitorStopped'))
    } else {
      meConfirm(t('redisMonitor.monitorHint'), async () => {
        await tauriListen()
        await meCommands.monitor(share.conn!.id, node.value)
        monitoring.value = true
        meOk(t('redisMonitor.monitorStarted'))
      })
    }
  } finally {
    loading.value = false
  }
}

// 清空前二次确认（与命令日志页一致：防误点丢实时流数据）
function clearData() {
  meConfirm(t('redisMonitor.clearConfirm'), () => {
    stream.clear()
  })
}

// 监听消息
let unlisten: (() => void) | null = null
async function tauriListen() {
  unlisten = await listen<MonitorRow[]>('monitor', event => {
    const rows = event.payload
    if (!rows.length || rows[0].id !== share.conn!.id) return
    stream.pushBatch(rows)
  })
}

async function tauriUnlisten() {
  unlisten?.()
}
onUnmounted(() => tauriUnlisten())
// #endregion
</script>

<template>
  <div class="redis-monitor">
    <div class="me-flex header">
      <div class="me-flex">
        <me-button
          icon="el-icon-delete"
          :info="t('redisMonitor.clearMessage')"
          @click="clearData"
          :disabled="dataList.length === 0"
          placement="top" />
        <node-list v-model="node" init-node :disabled="monitoring" style="margin-left: 10px" />
      </div>
      <div>
        <el-input
          v-model="keyword"
          :placeholder="t('redisMonitor.keyword')"
          style="width: 220px; margin: 0 10px"
          clearable />
        <me-button
          :icon="monitoring ? 'el-icon-video-pause' : 'el-icon-video-play'"
          @click="monitor"
          type="primary"
          :loading="loading">
          {{ monitoring ? t('redisMonitor.monitorStop') : t('redisMonitor.monitorStart') }}
        </me-button>
      </div>
    </div>
    <div class="table">
      <me-table :data="dataList" :keyword="keyword" :columns="monitorColumns" export-name="monitor">
        <template #cell-datetime="{ row }">{{ row.datetime?.slice(11) }}</template>
        <template #footer-total>
          <MeRealtimeMaxRows v-model="maxRows" />
        </template>
        <!-- 官网：紧挨合计行「更多」左侧 -->
        <template #footer>
          <me-website to="monitor" />
        </template>
      </me-table>
    </div>
  </div>
</template>

<style scoped lang="scss">
.redis-monitor {
  height: 100%;
  overflow: hidden;

  display: flex;
  flex-direction: column;

  .header {
    :deep(.el-input-group__prepend) {
      padding: 0 14px;
    }
  }

  .table {
    margin-top: 10px;
    flex-grow: 1;
    height: 0;
  }
}
</style>
