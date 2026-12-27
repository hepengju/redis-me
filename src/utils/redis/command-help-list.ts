import type { CommandHelpRow } from '@/locales/cmd'
import { commandMatchesSinceFilter } from '@/utils/redis/redis-version'

/** 左栏分类顺序：数据类型 → 模块 → 通用/运维。未列入的 group 排在末尾。 */
const COMMAND_HELP_GROUP_ORDER = [
  'string',
  'hash',
  'list',
  'set',
  'sorted-set',
  'stream',
  'bitmap',
  'geo',
  'hyperloglog',
  'json',
  'array',
  'vector_set',
  'timeseries',
  'search',
  'suggestion',
  'bf',
  'cf',
  'cms',
  'topk',
  'tdigest',
  'pathhash',
  'generic',
  'pubsub',
  'scripting',
  'transactions',
  'connection',
  'cluster',
  'server',
] as const

export interface CommandHelpMetaFilter {
  keyword: string
  /** 空串表示不过滤版本 */
  since: string
  readonlyOnly: boolean
}

/** 关键词同时匹配命令名、用法、说明；空关键词不过滤。多个词须全部出现，便于搜 LEFT RIGHT 这类用法片段。 */
export function commandHelpMatchesKeyword(
  row: Pick<CommandHelpRow, 'key' | 'usage' | 'summary'>,
  keyword: string,
): boolean {
  const tokens = keyword.toLowerCase().trim().split(/\s+/).filter(Boolean)
  if (!tokens.length) return true
  const haystack = `${row.key} ${row.usage} ${row.summary}`.toLowerCase()
  return tokens.every(token => haystack.includes(token))
}

/** 关键词、版本、只读；分类由调用方再筛，便于左栏计数 */
export function commandHelpMatchesMeta(
  row: CommandHelpRow,
  filter: CommandHelpMetaFilter,
): boolean {
  if (!commandHelpMatchesKeyword(row, filter.keyword)) return false
  if (filter.since && !commandMatchesSinceFilter(row, [filter.since])) return false
  if (filter.readonlyOnly && !row.readonly) return false
  return true
}

/** 已知分类按固定顺序，其余按名字排在后面 */
export function sortCommandHelpGroups(groups: string[]): string[] {
  const rank = new Map<string, number>(
    COMMAND_HELP_GROUP_ORDER.map((group, index) => [group, index]),
  )
  return [...groups].sort((a, b) => {
    const ia = rank.get(a)
    const ib = rank.get(b)
    if (ia !== undefined && ib !== undefined) return ia - ib
    if (ia !== undefined) return -1
    if (ib !== undefined) return 1
    return a.localeCompare(b)
  })
}

/** 各类条数；调用方传入的应是关键词/版本/只读过滤后的行 */
export function countCommandHelpByGroup(
  rows: Pick<CommandHelpRow, 'group'>[],
): Record<string, number> {
  const counts: Record<string, number> = {}
  for (const row of rows) counts[row.group] = (counts[row.group] ?? 0) + 1
  return counts
}
