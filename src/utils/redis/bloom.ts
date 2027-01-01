// Bloom / BloomFltr 新建与写入校验。元素在 IPC 上恒为 base64 wire。

/** Redis Bloom 与 Valkey BloomFltr 共用 BF.* 和新建表单 */
export function isBloomType(type: string | undefined) {
  return type === 'bloom' || type === 'bloomfltr'
}

/** 与 Redis 8.10 CONFIG bf-error-rate 一致 */
export const BLOOM_DEFAULT_ERROR_RATE = 0.01
/** 与 Redis 8.10 CONFIG bf-initial-size 一致 */
export const BLOOM_DEFAULT_CAPACITY = 100

export type BloomReserveError = 'errorRate' | 'capacity'

/** 错误率须在 (0, 1)，容量须为正整数 */
export function validateBloomReserve(
  errorRate: number | null | undefined,
  capacity: number | null | undefined,
): BloomReserveError | null {
  if (errorRate == null || !Number.isFinite(errorRate) || errorRate <= 0 || errorRate >= 1) {
    return 'errorRate'
  }
  if (capacity == null || !Number.isInteger(capacity) || capacity < 1) {
    return 'capacity'
  }
  return null
}
