// #region 实时流批量并入
// 高频实时流（键空间通知 / MONITOR / 发布订阅）共用。
// 后端按窗口合批后，payload 已是一批（旧→新）；这里一次并入响应式列表，不再另等定时器。
import { ref, type Ref } from 'vue'

export interface RealtimeStreamOptions {
  // 软上限：超过则丢弃尾部最旧数据，防止长时间不清空撑爆内存 / 拖慢虚拟列表
  maxRows: number
}

export interface RealtimeStream<T> {
  // 响应式列表（新→旧，天然时间倒序），供表格绑定
  list: Ref<T[]>
  // 后端一批（到达顺序旧→新）立刻并入；表头需新→旧，故倒序后前置
  pushBatch: (rows: T[]) => void
  // 清空列表（清空按钮）
  clear: () => void
}

export function createRealtimeStream<T>(options: RealtimeStreamOptions): RealtimeStream<T> {
  const { maxRows } = options
  const list = ref<T[]>([]) as Ref<T[]>

  function pushBatch(rows: T[]) {
    if (!rows.length) return
    const batch = rows.slice().reverse()
    const merged = batch.concat(list.value)
    list.value = merged.length > maxRows ? merged.slice(0, maxRows) : merged
  }

  function clear() {
    list.value = []
  }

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
