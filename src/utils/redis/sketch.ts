// Cuckoo / CMS 新建与写入校验。元素在 IPC 上恒为 base64 wire。
import { isBloomType } from '@/utils/redis/bloom'

/** 列不出成员：Bloom / BloomFltr / Cuckoo / CMS */
export function isSketchType(type: string | undefined) {
  return isBloomType(type) || type === 'cuckoo' || type === 'cms'
}

export function isCuckooType(type: string | undefined) {
  return type === 'cuckoo'
}

export function isCmsType(type: string | undefined) {
  return type === 'cms'
}

/** TDigest 列不出观测值，不走 Bloom 家族的成员查询界面 */
export function isTdigestType(type: string | undefined) {
  return type === 'tdigest'
}

/** 与 Redis 8.10 CONFIG cf-initial-size 一致 */
export const CUCKOO_DEFAULT_CAPACITY = 1024
/** CMS 无 CONFIG 默认值；与种子 RedisME:type:cms 的 INITBYDIM 一致 */
export const CMS_DEFAULT_WIDTH = 2000
export const CMS_DEFAULT_DEPTH = 5
/** 与 Redis 8.10 TDIGEST.CREATE 默认 compression 一致 */
export const TDIGEST_DEFAULT_COMPRESSION = 100

export type CuckooReserveError = 'capacity'
export type CmsDimError = 'width' | 'depth'
export type CmsInputError = 'required' | 'increment'
export type TdigestCompressionError = 'compression'
export type TdigestInputError = 'required' | 'number'
export type TdigestQueryError = 'required' | 'number' | 'quantile'

function isPositiveInt(value: number | null | undefined): boolean {
  return value != null && Number.isInteger(value) && value >= 1
}

/** 容量须为正整数 */
export function validateCuckooCapacity(
  capacity: number | null | undefined,
): CuckooReserveError | null {
  return isPositiveInt(capacity) ? null : 'capacity'
}

/** width / depth 须为正整数 */
export function validateCmsDim(
  width: number | null | undefined,
  depth: number | null | undefined,
): CmsDimError | null {
  if (!isPositiveInt(width)) return 'width'
  if (!isPositiveInt(depth)) return 'depth'
  return null
}

/** 校验一批 CMS 写入；增量须为正整数。全部合法返回 null */
export function validateCmsItems(
  items: { value: string; count: number | null | undefined }[],
): CmsInputError | null {
  if (!items.length) return 'required'
  for (const { value, count } of items) {
    if (!value) return 'required'
    if (count == null || !Number.isInteger(count) || count < 1) return 'increment'
  }
  return null
}

/** compression 可空；填写时须为正整数 */
export function validateTdigestCompression(
  compression: number | null | undefined,
): TdigestCompressionError | null {
  if (compression == null) return null
  return isPositiveInt(compression) ? null : 'compression'
}

function isFiniteNumberText(text: string): boolean {
  if (!text) return false
  const n = Number(text)
  return Number.isFinite(n)
}

/** 校验一批 TDigest 观测值。新建键允许全空；写入已有键须至少一项。 */
export function validateTdigestItems(
  items: { value: string }[],
  allowEmpty: boolean,
): TdigestInputError | null {
  const values = items.map(item => item.value.trim()).filter(Boolean)
  if (!values.length) return allowEmpty ? null : 'required'
  for (const value of values) {
    if (!isFiniteNumberText(value)) return 'number'
  }
  return null
}

/** 分位或数值查询：逗号 / 空白分隔。quantile 须在 0～1。 */
export function parseTdigestQuery(
  text: string,
  kind: 'quantile' | 'cdf',
): { items: string[] } | { error: TdigestQueryError } {
  const items = text
    .split(/[\s,]+/)
    .map(item => item.trim())
    .filter(Boolean)
  if (!items.length) return { error: 'required' }
  for (const item of items) {
    if (!isFiniteNumberText(item)) return { error: 'number' }
    if (kind === 'quantile') {
      const q = Number(item)
      if (q < 0 || q > 1) return { error: 'quantile' }
    }
  }
  return { items }
}

/** 空结构的 nan 显示为 `-`；inf 原样展示 */
export function formatTdigestDisplay(value: string | null | undefined): string {
  if (!value || value.toLowerCase() === 'nan') return '-'
  return value
}
