// #region 实时流批量并入
// 高频实时流（键空间通知 / MONITOR / 发布订阅）共用。
// 后端按窗口合批后，payload 已是一批（旧→新）；这里一次并入响应式列表，不再另等定时器。
import { type MaybeRefOrGetter, ref, type Ref, toValue, watch } from 'vue'

/** 表格保留条数：默认 1 万，页脚可临时调到 10 万，步进 1 万；不写入设置 */
export const REALTIME_MAX_ROWS_DEFAULT = 10000
const REALTIME_MAX_ROWS_MAX = 100000
const REALTIME_MAX_ROWS_STEP = 10000

/** 页脚数字框展示值：中文 1～10（后缀万），英文 10～100（后缀 K） */
export function realtimeMaxRowsToUnits(rows: number, zh: boolean): number {
  return zh ? rows / REALTIME_MAX_ROWS_STEP : rows / 1000
}

export function realtimeMaxRowsFromUnits(units: number | null | undefined, zh: boolean): number {
  const n = Number(units)
  if (!Number.isFinite(n)) return REALTIME_MAX_ROWS_DEFAULT
  const rows = zh ? n * REALTIME_MAX_ROWS_STEP : n * 1000
  const stepped = Math.round(rows / REALTIME_MAX_ROWS_STEP) * REALTIME_MAX_ROWS_STEP
  return Math.min(REALTIME_MAX_ROWS_MAX, Math.max(REALTIME_MAX_ROWS_DEFAULT, stepped))
}

export interface RealtimeStreamOptions {
  // 软上限：超过则丢弃尾部最旧数据。可传 ref，页脚改小时立刻裁剪
  maxRows: MaybeRefOrGetter<number>
}

export interface RealtimeStream<T> {
  // 响应式列表（新→旧，天然时间倒序），供表格绑定
  list: Ref<T[]>
  // 后端一批（到达顺序旧→新）立刻并入；表头需新→旧，故倒序后前置
  pushBatch: (rows: T[]) => void
  // 清空列表（清空按钮）
  clear: () => void
}

function resolveMaxRows(maxRows: MaybeRefOrGetter<number>): number {
  const n = Math.floor(Number(toValue(maxRows)))
  if (!Number.isFinite(n) || n < 1) return REALTIME_MAX_ROWS_DEFAULT
  return n
}

export function createRealtimeStream<T>(options: RealtimeStreamOptions): RealtimeStream<T> {
  const list = ref<T[]>([]) as Ref<T[]>

  function trimToMax() {
    const maxRows = resolveMaxRows(options.maxRows)
    if (list.value.length > maxRows) list.value = list.value.slice(0, maxRows)
  }

  function pushBatch(rows: T[]) {
    if (!rows.length) return
    const batch = rows.slice().reverse()
    const merged = batch.concat(list.value)
    const maxRows = resolveMaxRows(options.maxRows)
    list.value = merged.length > maxRows ? merged.slice(0, maxRows) : merged
  }

  function clear() {
    list.value = []
  }

  // 页脚把上限改小时立刻丢掉尾部旧行；改大只影响后续并入
  watch(() => resolveMaxRows(options.maxRows), trimToMax)

  return { list, pushBatch, clear }
}
// #endregion

// #region 关键字过滤短路
// 无关键字时直接复用同一数组引用，避免为过滤再建一份副本。
export function filterByKeyword<T>(
  list: T[],
  keyword: string,
  match: (row: T, key: string) => boolean,
): T[] {
  const key = keyword.toLowerCase()
  if (!key) return list
  return list.filter(row => match(row, key))
}
// #endregion
