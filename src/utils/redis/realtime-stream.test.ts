import { describe, expect, it } from 'vite-plus/test'
import { effectScope, nextTick, ref } from 'vue'

import {
  createRealtimeStream,
  filterByKeyword,
  realtimeMaxRowsFromUnits,
  realtimeMaxRowsToUnits,
} from '@/utils/redis/realtime-stream'

interface Row {
  k: string
}

function runIn<T>(fn: () => T): T {
  return effectScope().run(fn) as T
}

describe('createRealtimeStream', () => {
  it('一批立刻入列，新→旧', () => {
    runIn(() => {
      const s = createRealtimeStream<Row>({ maxRows: 100 })
      s.pushBatch([{ k: 'a' }, { k: 'b' }, { k: 'c' }])
      expect(s.list.value.map(r => r.k)).toEqual(['c', 'b', 'a'])
    })
  })

  it('后到的批次排在前面', () => {
    runIn(() => {
      const s = createRealtimeStream<Row>({ maxRows: 100 })
      s.pushBatch([{ k: 'a' }])
      s.pushBatch([{ k: 'b' }, { k: 'c' }])
      expect(s.list.value.map(r => r.k)).toEqual(['c', 'b', 'a'])
    })
  })

  it('空批次不改列表引用', () => {
    runIn(() => {
      const s = createRealtimeStream<Row>({ maxRows: 100 })
      s.pushBatch([{ k: 'a' }])
      const prev = s.list.value
      s.pushBatch([])
      expect(s.list.value).toBe(prev)
    })
  })

  it('超过 maxRows 丢弃尾部最旧数据', () => {
    runIn(() => {
      const s = createRealtimeStream<Row>({ maxRows: 3 })
      s.pushBatch([{ k: '0' }, { k: '1' }, { k: '2' }, { k: '3' }, { k: '4' }])
      expect(s.list.value.map(r => r.k)).toEqual(['4', '3', '2'])
    })
  })

  it('clear 清空列表', () => {
    runIn(() => {
      const s = createRealtimeStream<Row>({ maxRows: 100 })
      s.pushBatch([{ k: 'a' }])
      s.clear()
      expect(s.list.value).toEqual([])
    })
  })

  it('上限改小立刻丢掉尾部最旧数据', async () => {
    const maxRows = ref(5)
    const s = runIn(() => createRealtimeStream<Row>({ maxRows }))
    s.pushBatch([{ k: '0' }, { k: '1' }, { k: '2' }, { k: '3' }, { k: '4' }])
    maxRows.value = 3
    await nextTick()
    expect(s.list.value.map(r => r.k)).toEqual(['4', '3', '2'])
  })

  it('上限改大不找回已丢弃的行', async () => {
    const maxRows = ref(3)
    const s = runIn(() => createRealtimeStream<Row>({ maxRows }))
    s.pushBatch([{ k: '0' }, { k: '1' }, { k: '2' }, { k: '3' }, { k: '4' }])
    maxRows.value = 5
    await nextTick()
    expect(s.list.value.map(r => r.k)).toEqual(['4', '3', '2'])
    s.pushBatch([{ k: '5' }])
    expect(s.list.value.map(r => r.k)).toEqual(['5', '4', '3', '2'])
  })
})

describe('filterByKeyword', () => {
  const match = (row: Row, key: string) => row.k.toLowerCase().indexOf(key) > -1

  it('空关键字复用同一数组引用（不新建副本）', () => {
    const list: Row[] = [{ k: 'a' }, { k: 'b' }]
    expect(filterByKeyword(list, '', match)).toBe(list)
  })

  it('有关键字时忽略大小写过滤，返回新数组', () => {
    const list: Row[] = [{ k: 'Apple' }, { k: 'banana' }]
    const out = filterByKeyword(list, 'APPLE', match)
    expect(out).toEqual([{ k: 'Apple' }])
    expect(out).not.toBe(list)
  })
})

describe('realtimeMaxRows units', () => {
  it('中文按万、英文按 K 与条数互转', () => {
    expect(realtimeMaxRowsToUnits(10000, true)).toBe(1)
    expect(realtimeMaxRowsToUnits(100000, true)).toBe(10)
    expect(realtimeMaxRowsToUnits(10000, false)).toBe(10)
    expect(realtimeMaxRowsToUnits(100000, false)).toBe(100)
    expect(realtimeMaxRowsFromUnits(3, true)).toBe(30000)
    expect(realtimeMaxRowsFromUnits(50, false)).toBe(50000)
  })

  it('超出范围时夹到 1 万～10 万', () => {
    expect(realtimeMaxRowsFromUnits(0, true)).toBe(10000)
    expect(realtimeMaxRowsFromUnits(null, true)).toBe(10000)
    expect(realtimeMaxRowsFromUnits(20, true)).toBe(100000)
    expect(realtimeMaxRowsFromUnits(200, false)).toBe(100000)
  })
})
