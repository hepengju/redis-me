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

/** 与 Redis 8.10 CONFIG cf-initial-size 一致 */
export const CUCKOO_DEFAULT_CAPACITY = 1024
/** CMS 无 CONFIG 默认值；与种子 RedisME:type:cms 的 INITBYDIM 一致 */
export const CMS_DEFAULT_WIDTH = 2000
export const CMS_DEFAULT_DEPTH = 5

export type CuckooReserveError = 'capacity'
export type CmsDimError = 'width' | 'depth'
export type CmsInputError = 'required' | 'increment'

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
