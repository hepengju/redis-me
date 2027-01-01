/** Redis 展示元数据：键类型 Tag/简称，以及集群节点列表 enrich */
import { sortBy } from 'lodash'

import i18n from '@/locales'
import type { EnrichedRedisNode, KeyTypeListItem } from '@/types/me-interface'
import type { RedisNode } from '@/types/tauri-specta'

const t = i18n.global.t

/**
 * 键类型唯一目录。label 是列表/筛选名，ipc 是前后端类型名，raw 是 Redis TYPE。
 * 模块类型都写 raw，包括和 ipc 相同的 bloomfltr。
 * view：有内容视图，也可新建。没写 view 的点开是空面板，不进新建键。
 * noCommand：后端 cmd.rs 不支持复制为命令。
 * redisOnly：Valkey 没有这种类型，Valkey 连接的新建入口不显示。
 * valkeyOnly：Redis 没有这种类型，Redis 连接的新建入口不显示。
 */
const KEY_TYPES: {
  short: string
  label: string
  ipc: string
  raw?: string
  color: string
  view?: boolean
  noCommand?: boolean
  redisOnly?: boolean
  valkeyOnly?: boolean
}[] = [
  { short: 'S', label: 'String', ipc: 'string', color: 'primary', view: true },
  { short: 'H', label: 'Hash', ipc: 'hash', color: 'success', view: true },
  { short: 'L', label: 'List', ipc: 'list', color: 'warning', view: true },
  { short: 'E', label: 'Set', ipc: 'set', color: 'danger', view: true },
  { short: 'Z', label: 'SortedSet', ipc: 'zset', color: 'danger', view: true },
  { short: 'V', label: 'VectorSet', ipc: 'vectorset', color: 'danger', view: true },
  // Json 使用更广，排在常用类型一侧
  { short: 'J', label: 'Json', ipc: 'json', raw: 'ReJSON-RL', color: 'warning', view: true },
  { short: 'X', label: 'Stream', ipc: 'stream', color: 'warning', view: true },
  // Array 与 List / Json / Stream 同属顺序或文档类型，用 warning
  { short: 'A', label: 'Array', ipc: 'array', color: 'warning', view: true },
  {
    short: 'T',
    label: 'TimeSeries',
    ipc: 'timeseries',
    raw: 'TSDB-TYPE',
    color: 'info',
    view: true,
  },
  // 模块类型共用 info。List / Json / Stream / Array 用 warning，Set / SortedSet / VectorSet 用 danger
  // 简称优先名字首字母。T 是 TimeSeries，所以 TopK / TDigest / Trie 用名字里的下一个字母
  {
    short: 'B',
    label: 'Bloom',
    ipc: 'bloom',
    raw: 'MBbloom--',
    color: 'info',
    view: true,
    noCommand: true,
    redisOnly: true,
  },
  {
    short: 'C',
    label: 'Cuckoo',
    ipc: 'cuckoo',
    raw: 'MBbloomCF',
    color: 'info',
    view: true,
    noCommand: true,
    redisOnly: true,
  },
  {
    short: 'M',
    label: 'CMS',
    ipc: 'cms',
    raw: 'CMSk-TYPE',
    color: 'info',
    view: true,
    noCommand: true,
    redisOnly: true,
  },
  {
    short: 'K',
    label: 'TopK',
    ipc: 'topk',
    raw: 'TopK-TYPE',
    color: 'info',
    view: true,
    noCommand: true,
    redisOnly: true,
  },
  {
    short: 'D',
    label: 'TDigest',
    ipc: 'tdigest',
    raw: 'TDIS-TYPE',
    color: 'info',
    view: true,
    noCommand: true,
    redisOnly: true,
  },
  {
    short: 'R',
    label: 'Trie',
    ipc: 'trie',
    raw: 'trietype0',
    color: 'info',
    view: true,
    noCommand: true,
    redisOnly: true,
  },
  {
    short: 'F',
    label: 'BloomFltr',
    ipc: 'bloomfltr',
    raw: 'bloomfltr',
    color: 'info',
    view: true,
    noCommand: true,
    valkeyOnly: true,
  },
  // Valkey 9.2 内置类型，TYPE 与 ipc 都是 pathhash，不写 raw
  { short: 'P', label: 'PathHash', ipc: 'pathhash', color: 'info', view: true, valkeyOnly: true },
]

function findKeyType(name: string) {
  const key = name.toLowerCase()
  return KEY_TYPES.find(
    item => item.label.toLowerCase() === key || item.ipc === key || item.raw?.toLowerCase() === key,
  )
}

/** value：界面展示名（驼峰）；SCAN/新建键经 toRedisTypeName 转 ipc */
export const KEY_TYPE_LIST: KeyTypeListItem[] = KEY_TYPES.map(item => ({
  short: item.short,
  value: item.label,
  type: item.color,
}))

const keyTypeMap = new Map(KEY_TYPE_LIST.map(item => [item.value, item.type]))
const keyShortMap = new Map(KEY_TYPE_LIST.map(item => [item.value, item.short]))

/** Redis TYPE / ipc / 展示名 → 列表 value（如 zset→SortedSet） */
export function toKeyTypeLabel(keyType: string | undefined | null): string {
  if (!keyType) return ''
  return findKeyType(keyType)?.label ?? keyType
}

/**
 * 键值顶栏。有 raw 的显示 Redis TYPE；内置类型没有 raw，仍用展示名（String、SortedSet）。
 * 列表 Tag、筛选下拉走 toKeyTypeLabel。
 */
export function toRedisRawType(keyType: string | undefined | null): string {
  if (!keyType) return ''
  const item = findKeyType(keyType)
  if (!item) return keyType
  return item.raw ?? item.label
}

/** 展示名或 Redis TYPE → ipc（SCAN / fieldAdd；后端再把模块名换成 TYPE 原文） */
export function toRedisTypeName(displayOrRedis: string): string {
  return findKeyType(displayOrRedis)?.ipc ?? displayOrRedis.toLowerCase()
}

/** 有内容视图。其余（含未知模块名）点开只显示空面板，也不进新建键 */
export function hasValueView(keyType: string | undefined | null): boolean {
  if (!keyType) return false
  return findKeyType(keyType)?.view === true
}

/** 新建键下拉：没有内容视图的类型不放入口 */
export const KEY_TYPE_ADD_LIST: KeyTypeListItem[] = KEY_TYPE_LIST.filter(item =>
  hasValueView(item.value),
)

/** 按服务端产品过滤后的新建键下拉。PathHash 还要看 pathhashSupported */
export function keyTypeAddList(
  isValkey: boolean | undefined,
  pathhashSupported?: boolean,
): KeyTypeListItem[] {
  const list = isValkey
    ? KEY_TYPE_ADD_LIST.filter(item => !findKeyType(item.value)?.redisOnly)
    : KEY_TYPE_ADD_LIST.filter(item => !findKeyType(item.value)?.valkeyOnly)
  if (pathhashSupported) return list
  return list.filter(item => item.value !== 'PathHash')
}

/** 能否复制为命令，对应后端 cmd.rs */
export function supportsCopyAsCommand(keyType: string | undefined | null): boolean {
  if (!keyType) return false
  const item = findKeyType(keyType)
  return item?.view === true && !item.noCommand
}

/** 键类型：el-text, el-tag 的 type */
export function meType(keyType: string | undefined | null): string {
  if (!keyType) return 'info'
  return keyTypeMap.get(toKeyTypeLabel(keyType)) || 'info'
}

/** 键类型短：避免 String、Set 的简称都是 S */
export function meKeyShort(keyType: string | undefined | null, defaultValue = '?'): string {
  if (!keyType) return defaultValue
  return keyShortMap.get(toKeyTypeLabel(keyType)) || defaultValue
}

/**
 * 将 node_list 接口数据排序并补充与 UI 一致的字段。
 * 展示顺序：M1/M2/… 在上，同编号的 S1/S2/… 在下。
 */
export function enrichNodeList(rawList: RedisNode[] | null | undefined): EnrichedRedisNode[] {
  if (!rawList?.length) return []
  const sorted = sortBy(rawList, 'node') as EnrichedRedisNode[]

  let masterIndex = 0
  const masterMap = new Map<string, { idx: number; slots: string | null }>()
  sorted.forEach(item => {
    item.isMaster = item.flags?.includes('master') ?? false
    item.isSlave = item.flags?.includes('slave') ?? false
    if (item.isMaster) {
      masterIndex++
      item.shortLabel = 'M' + masterIndex
      masterMap.set(item.node, { idx: masterIndex, slots: item.slots })
    }
  })
  sorted.forEach(item => {
    if (item.isSlave && item.slaveOfNode) {
      const master = masterMap.get(item.slaveOfNode)
      if (master) {
        item.shortLabel = 'S' + master.idx
        item.masterSlots = master.slots
      }
    }

    if (item.isMaster && item.slots) {
      item.slotsTooltip = t('nodeList.slotsTooltip', { slots: item.slots })
    } else if (item.isSlave && item.masterSlots) {
      item.slotsTooltip = t('nodeList.slotsReplicaTooltip', { slots: item.masterSlots })
    } else {
      item.slotsTooltip = ''
    }

    if (!item.shortLabel) {
      item.shortLabel = item.flags?.slice(0, 1).toUpperCase() || 'F'
    }
  })

  return sorted.sort((a, b) => {
    const rank = (item: EnrichedRedisNode) => (item.isMaster ? 0 : item.isSlave ? 1 : 2)
    const num = (label: string) => {
      const m = /^[MS](\d+)$/.exec(label)
      return m ? Number(m[1]) : 999
    }
    return (
      rank(a) - rank(b) || num(a.shortLabel) - num(b.shortLabel) || a.node.localeCompare(b.node)
    )
  })
}
