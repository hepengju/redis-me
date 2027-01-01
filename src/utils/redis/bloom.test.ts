import { describe, expect, it } from 'vite-plus/test'

import {
  BLOOM_DEFAULT_CAPACITY,
  BLOOM_DEFAULT_ERROR_RATE,
  isBloomType,
  validateBloomReserve,
} from '@/utils/redis/bloom'

describe('Bloom 类型', () => {
  it('Bloom 与 BloomFltr 共用，Cuckoo 不算', () => {
    expect(isBloomType('bloom')).toBe(true)
    expect(isBloomType('bloomfltr')).toBe(true)
    expect(isBloomType('cuckoo')).toBe(false)
  })
})

describe('Bloom 新建参数', () => {
  it('默认值合法', () => {
    expect(validateBloomReserve(BLOOM_DEFAULT_ERROR_RATE, BLOOM_DEFAULT_CAPACITY)).toBeNull()
  })

  it('错误率须在 (0, 1)', () => {
    expect(validateBloomReserve(0, 100)).toBe('errorRate')
    expect(validateBloomReserve(1, 100)).toBe('errorRate')
    expect(validateBloomReserve(Number.NaN, 100)).toBe('errorRate')
  })

  it('容量须为正整数', () => {
    expect(validateBloomReserve(0.01, 0)).toBe('capacity')
    expect(validateBloomReserve(0.01, 1.5)).toBe('capacity')
  })
})
