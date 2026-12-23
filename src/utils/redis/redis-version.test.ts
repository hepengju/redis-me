import { describe, expect, it } from 'vite-plus/test'

import {
  compareVersionLabel,
  formatCommandSince,
  pickVersionAtOrBelow,
  sortCommandSinceDesc,
  sortVersionsDesc,
} from '@/utils/redis/redis-version'

const redisDict = sortVersionsDesc([
  'Redis6.2',
  'Redis7.4',
  'Redis8.0',
  'Redis8.2',
  'Redis8.4',
  'Redis8.6',
  'Redis8.8',
  'Redis8.10',
  'Redis8.12',
])

describe('pickVersionAtOrBelow', () => {
  it('选不超过当前服务版本的最新字典', () => {
    expect(pickVersionAtOrBelow('Redis8.12.2', redisDict)).toBe('Redis8.12')
    expect(pickVersionAtOrBelow('Redis8.10.1', redisDict)).toBe('Redis8.10')
    expect(pickVersionAtOrBelow('Redis8.2.0', redisDict)).toBe('Redis8.2')
    expect(pickVersionAtOrBelow('Redis7.0.15', redisDict)).toBe('Redis6.2')
    expect(pickVersionAtOrBelow('Redis6.2', redisDict)).toBe('Redis6.2')
  })

  it('服务版本低于字典最小项时回退到最旧字典', () => {
    expect(pickVersionAtOrBelow('Redis5.0.14', redisDict)).toBe('Redis6.2')
    expect(pickVersionAtOrBelow('Redis4.0.14', redisDict)).toBe('Redis6.2')
  })

  it('空列表返回空串', () => {
    expect(pickVersionAtOrBelow('Redis5.0.14', [])).toBe('')
  })
})

describe('compareVersionLabel', () => {
  it('按主.次数值比较，避免 8.10 排在 8.2 前', () => {
    expect(compareVersionLabel('Redis8.12', 'Redis8.10')).toBeGreaterThan(0)
    expect(compareVersionLabel('Redis8.10', 'Redis8.2')).toBeGreaterThan(0)
    expect(compareVersionLabel('Valkey9.2', 'Valkey9.1')).toBeGreaterThan(0)
    expect(compareVersionLabel('Redis5.0.14', 'Redis6.2')).toBeLessThan(0)
  })
})

describe('formatCommandSince', () => {
  it('8.x 标 Redis，9.x 标 Valkey，更早版本保持裸版本号', () => {
    expect(formatCommandSince('8.12.0')).toBe('Redis 8.12.0')
    expect(formatCommandSince('8.0.0')).toBe('Redis 8.0.0')
    expect(formatCommandSince('9.2.0')).toBe('Valkey 9.2.0')
    expect(formatCommandSince('9.1.0')).toBe('Valkey 9.1.0')
    expect(formatCommandSince('7.4.0')).toBe('7.4.0')
    expect(formatCommandSince('6.2.0')).toBe('6.2.0')
  })
})

describe('sortCommandSinceDesc', () => {
  it('先 Valkey 9.x，再 Redis 8.x，最后共用旧版本', () => {
    expect(sortCommandSinceDesc(['8.12.0', '7.4.0', '9.1.0', '8.0.0', '9.2.0', '7.2.0'])).toEqual([
      '9.2.0',
      '9.1.0',
      '8.12.0',
      '8.0.0',
      '7.4.0',
      '7.2.0',
    ])
  })
})
