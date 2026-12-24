/**
 * Redis/Valkey 版本标签比较：从 Redis8.12 / 8.12.0 等字符串取出数字段，按主.次.修订数值比较。
 * 避免字典序把 8.10 排在 8.2 前面。
 */

/** 从标签中提取版本数字段，如 Redis8.10.1 → [8, 10, 1] */
export function parseVersionNums(label: string): number[] {
  const m = label.match(/(\d+(?:\.\d+)*)/)
  return m ? m[1].split('.').map(n => Number(n) || 0) : [0]
}

/** 升序比较：a < b 为负，相等为 0，a > b 为正 */
export function compareVersionLabel(a: string, b: string): number {
  const pa = parseVersionNums(a)
  const pb = parseVersionNums(b)
  const len = Math.max(pa.length, pb.length)
  for (let i = 0; i < len; i++) {
    const da = pa[i] ?? 0
    const db = pb[i] ?? 0
    if (da !== db) return da - db
  }
  return a.localeCompare(b)
}

/** 按版本号降序（新版本在前） */
export function sortVersionsDesc(versions: string[]): string[] {
  return [...versions].sort((a, b) => compareVersionLabel(b, a))
}

/** 命令帮助版本字段：since 为 Redis / 分叉前版本，valkeySince 仅在 Valkey 不同或独有时填写 */
export interface CommandSinceFields {
  since: string
  valkeySince?: string
}

/** 分叉前（≤7.2）两边共用同一引入版本 */
export function isSharedCommandSince(since: string): boolean {
  return !!since && compareVersionLabel(since, '7.2.999') <= 0
}

/** Valkey 引入版本：显式 valkeySince，或分叉前与 since 相同 */
export function commandValkeySince(row: CommandSinceFields): string {
  if (row.valkeySince) return row.valkeySince
  return isSharedCommandSince(row.since) ? row.since : ''
}

/** Valkey 引入版本与 Redis 不一致（含仅一侧支持）时，列表用图标提示 */
export function commandSinceValkeyDiffers(row: CommandSinceFields): boolean {
  return commandValkeySince(row) !== row.since
}

/**
 * 命令列表 Since 展示：
 * 分叉前共用裸版本号；仅一侧有则带产品名；两边都有且版本不同则并列写出。
 */
export function formatCommandHelpSince(row: CommandSinceFields): string {
  const redis = row.since
  const valkey = commandValkeySince(row)
  if (redis && valkey && redis === valkey && isSharedCommandSince(redis)) return redis
  if (redis && valkey) return `Redis ${redis} / Valkey ${valkey}`
  if (redis) return `Redis ${redis}`
  if (valkey) return `Valkey ${valkey}`
  return ''
}

/** 筛选项取值：shared:7.2.0 / redis:7.4.0 / valkey:9.0.0 */
export function commandSinceFilterKeys(row: CommandSinceFields): string[] {
  const keys: string[] = []
  if (isSharedCommandSince(row.since)) keys.push(`shared:${row.since}`)
  else if (row.since) keys.push(`redis:${row.since}`)
  const valkey = commandValkeySince(row)
  if (valkey && !isSharedCommandSince(row.since)) keys.push(`valkey:${valkey}`)
  return keys
}

export function formatCommandSinceFilter(key: string): string {
  const sep = key.indexOf(':')
  const product = sep >= 0 ? key.slice(0, sep) : 'shared'
  const version = sep >= 0 ? key.slice(sep + 1) : key
  if (product === 'redis') return `Redis ${version}`
  if (product === 'valkey') return `Valkey ${version}`
  return version
}

/** 筛选项顺序：Redis 分叉后 → Valkey 分叉后 → 共用旧版本，各组内按版本降序 */
export function sortCommandSinceFilterKeys(keys: string[]): string[] {
  const rank = (key: string) => {
    if (key.startsWith('redis:')) return 2
    if (key.startsWith('valkey:')) return 1
    return 0
  }
  return [...keys].sort(
    (a, b) =>
      rank(b) - rank(a) ||
      compareVersionLabel(b.slice(b.indexOf(':') + 1), a.slice(a.indexOf(':') + 1)),
  )
}

export function commandMatchesSinceFilter(row: CommandSinceFields, selected: string[]): boolean {
  if (!selected.length) return true
  const keys = new Set(commandSinceFilterKeys(row))
  return selected.some(key => keys.has(key))
}

/**
 * 在已按降序排好的版本列表中，选不超过 current 的最新一项。
 * 服务版本低于字典最小版本时（如 Redis 5 vs Redis6.2），回退到列表最旧项，避免空值。
 */
export function pickVersionAtOrBelow(current: string, versionsDesc: string[]): string {
  for (const version of versionsDesc) {
    if (compareVersionLabel(current, version) >= 0) return version
  }
  return versionsDesc[versionsDesc.length - 1] ?? ''
}
