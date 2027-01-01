import { describe, expect, it } from 'vite-plus/test'

import i18n from '@/locales'
import type { RedisNode } from '@/types/tauri-specta'
import {
  KEY_TYPE_ADD_LIST,
  KEY_TYPE_LIST,
  enrichNodeList,
  hasValueView,
  keyTypeAddList,
  supportsCopyAsCommand,
  meKeyShort,
  meType,
  toKeyTypeLabel,
  toRedisRawType,
  toRedisTypeName,
} from '@/utils/redis/redis-display'

function node(
  name: string,
  flags: string,
  extra: Partial<Pick<RedisNode, 'slots' | 'slaveOfNode'>> = {},
): RedisNode {
  return {
    id: name,
    node: name,
    flags,
    slots: extra.slots ?? null,
    slaveOfNode: extra.slaveOfNode ?? null,
  }
}

describe('toKeyTypeLabel', () => {
  it('空值', () => {
    expect(toKeyTypeLabel(undefined)).toBe('')
    expect(toKeyTypeLabel(null)).toBe('')
    expect(toKeyTypeLabel('')).toBe('')
  })

  it('Redis TYPE、旧名、展示名归一到列表 value', () => {
    expect(toKeyTypeLabel('string')).toBe('String')
    expect(toKeyTypeLabel('HASH')).toBe('Hash')
    expect(toKeyTypeLabel('list')).toBe('List')
    expect(toKeyTypeLabel('set')).toBe('Set')
    expect(toKeyTypeLabel('zset')).toBe('SortedSet')
    expect(toKeyTypeLabel('sortedset')).toBe('SortedSet')
    expect(toKeyTypeLabel('vectorset')).toBe('VectorSet')
    expect(toKeyTypeLabel('stream')).toBe('Stream')
    expect(toKeyTypeLabel('rejson-rl')).toBe('Json')
    expect(toKeyTypeLabel('JSON')).toBe('Json')
    expect(toKeyTypeLabel('array')).toBe('Array')
    expect(toKeyTypeLabel('pathhash')).toBe('PathHash')
    expect(toKeyTypeLabel('tsdb-type')).toBe('TimeSeries')
    expect(toKeyTypeLabel('timeseries')).toBe('TimeSeries')
    expect(toKeyTypeLabel('MBbloom--')).toBe('Bloom')
    expect(toKeyTypeLabel('bloom')).toBe('Bloom')
    expect(toKeyTypeLabel('MBbloomCF')).toBe('Cuckoo')
    expect(toKeyTypeLabel('CMSk-TYPE')).toBe('CMS')
    expect(toKeyTypeLabel('TopK-TYPE')).toBe('TopK')
    expect(toKeyTypeLabel('TDIS-TYPE')).toBe('TDigest')
    expect(toKeyTypeLabel('String')).toBe('String')
  })

  it('未知类型保留原字符串', () => {
    expect(toKeyTypeLabel('FooBar')).toBe('FooBar')
  })
})

describe('toRedisRawType', () => {
  it('键值顶栏用 Redis TYPE 原文', () => {
    expect(toRedisRawType('string')).toBe('String')
    expect(toRedisRawType('hash')).toBe('Hash')
    expect(toRedisRawType('zset')).toBe('SortedSet')
    expect(toRedisRawType('vectorset')).toBe('VectorSet')
    expect(toRedisRawType('json')).toBe('ReJSON-RL')
    expect(toRedisRawType('timeseries')).toBe('TSDB-TYPE')
    expect(toRedisRawType('bloom')).toBe('MBbloom--')
    expect(toRedisRawType('cuckoo')).toBe('MBbloomCF')
    expect(toRedisRawType('cms')).toBe('CMSk-TYPE')
    expect(toRedisRawType('topk')).toBe('TopK-TYPE')
    expect(toRedisRawType('tdigest')).toBe('TDIS-TYPE')
    expect(toRedisRawType('trie')).toBe('trietype0')
    expect(toRedisRawType('bloomfltr')).toBe('bloomfltr')
    expect(toRedisRawType('pathhash')).toBe('PathHash')
    expect(toRedisRawType('some-module')).toBe('some-module')
    expect(toRedisRawType(null)).toBe('')
    expect(toRedisRawType('Custom-TYPE')).toBe('Custom-TYPE')
  })
})

describe('toRedisTypeName', () => {
  it('展示名转 SCAN / fieldAdd 用的小写 TYPE', () => {
    expect(toRedisTypeName('SortedSet')).toBe('zset')
    expect(toRedisTypeName('zset')).toBe('zset')
    expect(toRedisTypeName('TimeSeries')).toBe('timeseries')
    expect(toRedisTypeName('Hash')).toBe('hash')
    expect(toRedisTypeName('VectorSet')).toBe('vectorset')
  })

  it('模块原始 TYPE 收成 IPC 名', () => {
    expect(toRedisTypeName('TSDB-TYPE')).toBe('timeseries')
    expect(toRedisTypeName('tsdb-type')).toBe('timeseries')
    expect(toRedisTypeName('ReJSON-RL')).toBe('json')
    expect(toRedisTypeName('Bloom')).toBe('bloom')
    expect(toRedisTypeName('MBbloom--')).toBe('bloom')
    expect(toRedisTypeName('Cuckoo')).toBe('cuckoo')
    expect(toRedisTypeName('MBbloomCF')).toBe('cuckoo')
    expect(toRedisTypeName('CMS')).toBe('cms')
    expect(toRedisTypeName('CMSk-TYPE')).toBe('cms')
    expect(toRedisTypeName('TopK')).toBe('topk')
    expect(toRedisTypeName('TopK-TYPE')).toBe('topk')
    expect(toRedisTypeName('TDigest')).toBe('tdigest')
    expect(toRedisTypeName('TDIS-TYPE')).toBe('tdigest')
    expect(toRedisTypeName('trietype0')).toBe('trie')
    expect(toRedisTypeName('bloomfltr')).toBe('bloomfltr')
    expect(toRedisTypeName('PathHash')).toBe('pathhash')
    expect(toRedisTypeName('pathhash')).toBe('pathhash')
  })
})

describe('meType / meKeyShort', () => {
  it('列表简称互不冲突，Set 不是 S', () => {
    expect(KEY_TYPE_LIST.map(item => item.short)).toEqual([
      'S',
      'H',
      'L',
      'E',
      'Z',
      'V',
      'J',
      'X',
      'A',
      'T',
      'B',
      'C',
      'M',
      'K',
      'D',
      'R',
      'F',
      'P',
    ])
    expect(meKeyShort('set')).toBe('E')
    expect(meKeyShort('string')).toBe('S')
    expect(meKeyShort('zset')).toBe('Z')
    expect(meKeyShort('tsdb-type')).toBe('T')
    expect(meKeyShort('MBbloom--')).toBe('B')
    expect(meKeyShort('cuckoo')).toBe('C')
    expect(meKeyShort('cms')).toBe('M')
    expect(meKeyShort('topk')).toBe('K')
    expect(meKeyShort('tdigest')).toBe('D')
    expect(meKeyShort('trietype0')).toBe('R')
    expect(meKeyShort('bloomfltr')).toBe('F')
    expect(meKeyShort('pathhash')).toBe('P')
    expect(meKeyShort('some-module')).toBe('?')
    expect(KEY_TYPE_ADD_LIST.map(item => item.value)).toContain('Bloom')
    expect(KEY_TYPE_ADD_LIST.map(item => item.value)).toContain('BloomFltr')
    expect(hasValueView('hash')).toBe(true)
    expect(hasValueView('bloom')).toBe(true)
    expect(hasValueView('bloomfltr')).toBe(true)
    expect(hasValueView('MBbloomCF')).toBe(true)
    expect(hasValueView('cuckoo')).toBe(true)
    expect(hasValueView('cms')).toBe(true)
    expect(hasValueView('CMSk-TYPE')).toBe(true)
    expect(hasValueView('tdigest')).toBe(true)
    expect(hasValueView('TDIS-TYPE')).toBe(true)
    expect(hasValueView('some-module')).toBe(false)
  })

  it('TopK 可查看、可新建，不可复制为命令', () => {
    expect(hasValueView('topk')).toBe(true)
    expect(hasValueView('TopK-TYPE')).toBe(true)
    expect(keyTypeAddList(false)).toHaveLength(16)
    expect(keyTypeAddList(false).map(item => item.value)).toContain('TopK')
    expect(keyTypeAddList(false).map(item => item.value)).toContain('Bloom')
    expect(keyTypeAddList(false).map(item => item.value)).toContain('Cuckoo')
    expect(keyTypeAddList(false).map(item => item.value)).toContain('CMS')
    expect(keyTypeAddList(false).map(item => item.value)).toContain('TDigest')
    expect(keyTypeAddList(false).map(item => item.value)).not.toContain('BloomFltr')
    expect(keyTypeAddList(false).map(item => item.value)).not.toContain('PathHash')
    expect(keyTypeAddList(true, true)).toHaveLength(12)
    expect(keyTypeAddList(true, true).map(item => item.value)).not.toContain('TopK')
    expect(keyTypeAddList(true, true).map(item => item.value)).not.toContain('Cuckoo')
    expect(keyTypeAddList(true, true).map(item => item.value)).not.toContain('CMS')
    expect(keyTypeAddList(true, true).map(item => item.value)).not.toContain('TDigest')
    expect(keyTypeAddList(true, true).map(item => item.value)).toContain('BloomFltr')
    expect(keyTypeAddList(true, true).map(item => item.value)).toContain('PathHash')
    expect(keyTypeAddList(true, false)).toHaveLength(11)
    expect(keyTypeAddList(true, false).map(item => item.value)).not.toContain('PathHash')
    expect(keyTypeAddList(true).map(item => item.value)).not.toContain('PathHash')
    expect(keyTypeAddList(true, true).map(item => item.value)).not.toContain('Bloom')
    expect(supportsCopyAsCommand('hash')).toBe(true)
    expect(supportsCopyAsCommand('TIMESERIES')).toBe(true)
    expect(supportsCopyAsCommand('TOPK')).toBe(false)
    expect(supportsCopyAsCommand('bloom')).toBe(false)
    expect(supportsCopyAsCommand('bloomfltr')).toBe(false)
    expect(supportsCopyAsCommand('cuckoo')).toBe(false)
    expect(supportsCopyAsCommand('cms')).toBe(false)
    expect(supportsCopyAsCommand('tdigest')).toBe(false)
    expect(supportsCopyAsCommand('some-module')).toBe(false)
    expect(supportsCopyAsCommand('')).toBe(false)
  })

  it('Trie 可查看、可新建，不可复制为命令', () => {
    expect(hasValueView('trie')).toBe(true)
    expect(hasValueView('trietype0')).toBe(true)
    expect(hasValueView('pathhash')).toBe(true)
    expect(supportsCopyAsCommand('pathhash')).toBe(true)
    expect(KEY_TYPE_ADD_LIST.map(item => item.value)).toContain('Trie')
    expect(keyTypeAddList(true, true).map(item => item.value)).not.toContain('Trie')
    expect(supportsCopyAsCommand('trie')).toBe(false)
    expect(supportsCopyAsCommand('trietype0')).toBe(false)
  })

  it('颜色与空值默认', () => {
    expect(meType('string')).toBe('primary')
    expect(meType('hash')).toBe('success')
    expect(meType('list')).toBe('warning')
    expect(meType('array')).toBe('warning')
    expect(meType('set')).toBe('danger')
    expect(meType('zset')).toBe('danger')
    expect(meType('vectorset')).toBe('danger')
    expect(meType('stream')).toBe('warning')
    expect(meType('json')).toBe('warning')
    expect(meType('timeseries')).toBe('info')
    expect(meType('bloom')).toBe('info')
    expect(meType('cuckoo')).toBe('info')
    expect(meType('topk')).toBe('info')
    expect(meType('trie')).toBe('info')
    expect(meType('bloomfltr')).toBe('info')
    expect(meType(null)).toBe('info')
    expect(meType('nope')).toBe('info')
    expect(meKeyShort(null)).toBe('?')
    expect(meKeyShort('', '*')).toBe('*')
    expect(meKeyShort('nope')).toBe('?')
  })
})

describe('enrichNodeList', () => {
  it('空列表', () => {
    expect(enrichNodeList(null)).toEqual([])
    expect(enrichNodeList(undefined)).toEqual([])
    expect(enrichNodeList([])).toEqual([])
  })

  it('主从按节点名编号，展示顺序是全部主节点再全部从节点', () => {
    i18n.global.locale.value = 'en'
    const list = enrichNodeList([
      node('m2', 'master', { slots: '101-200' }),
      node('s-m1', 'slave', { slaveOfNode: 'm1' }),
      node('m1', 'myself,master', { slots: '0-100' }),
      node('s-m2', 'slave', { slaveOfNode: 'm2' }),
      node('other', 'handshake'),
    ])

    expect(list.map(item => `${item.shortLabel}:${item.node}`)).toEqual([
      'M1:m1',
      'M2:m2',
      'S1:s-m1',
      'S2:s-m2',
      'H:other',
    ])
    expect(list[0]?.isMaster).toBe(true)
    expect(list[0]?.slotsTooltip).toBe('Slots: 0-100')
    expect(list[2]?.isSlave).toBe(true)
    expect(list[2]?.masterSlots).toBe('0-100')
    expect(list[2]?.slotsTooltip).toBe("Master's slots: 0-100")
    expect(list[4]?.slotsTooltip).toBe('')
  })

  it('从节点找不到主、主节点没有槽位时不编造提示', () => {
    const list = enrichNodeList([
      node('m', 'master'),
      node('s', 'slave', { slaveOfNode: 'missing' }),
      node('x', ''),
    ])
    expect(list.map(item => item.shortLabel)).toEqual(['M1', 'S', 'F'])
    expect(list.every(item => item.slotsTooltip === '')).toBe(true)
  })

  it('同一主节点的多个从节点共用编号，再按节点名排序', () => {
    const list = enrichNodeList([
      node('m', 'master', { slots: '0' }),
      node('s-b', 'slave', { slaveOfNode: 'm' }),
      node('s-a', 'slave', { slaveOfNode: 'm' }),
    ])
    expect(list.map(item => `${item.shortLabel}:${item.node}`)).toEqual([
      'M1:m',
      'S1:s-a',
      'S1:s-b',
    ])
  })
})
