import { describe, expect, it } from 'vite-plus/test'
import { effectScope } from 'vue'

import { createRealtimeStream, filterByKeyword } from '@/utils/redis/realtime-stream'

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
