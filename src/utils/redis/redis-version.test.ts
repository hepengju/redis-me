import { describe, expect, it } from 'vite-plus/test'

import {
  commandMatchesSinceFilter,
  commandSinceFilterKeys,
  commandSinceValkeyDiffers,
  compareVersionLabel,
  formatCommandHelpSince,
  formatCommandSinceFilter,
  pickVersionAtOrBelow,
  sortCommandSinceFilterKeys,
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

describe('formatCommandHelpSince', () => {
  it('分叉前共用裸版本号，分叉后按产品标注', () => {
    expect(formatCommandHelpSince({ since: '7.2.0' })).toBe('7.2.0')
    expect(formatCommandHelpSince({ since: '6.2.0' })).toBe('6.2.0')
    expect(formatCommandHelpSince({ since: '7.4.0', valkeySince: '9.0.0' })).toBe(
      'Redis 7.4.0 / Valkey 9.0.0',
    )
    expect(formatCommandHelpSince({ since: '8.8.0' })).toBe('Redis 8.8.0')
    expect(formatCommandHelpSince({ since: '', valkeySince: '9.2.0' })).toBe('Valkey 9.2.0')
    expect(formatCommandHelpSince({ since: '8.2.0', valkeySince: '8.0.0' })).toBe(
      'Redis 8.2.0 / Valkey 8.0.0',
    )
  })
})

describe('commandSinceFilterKeys', () => {
  it('共用版本只出一项，分叉后按产品拆开', () => {
    expect(commandSinceFilterKeys({ since: '7.2.0' })).toEqual(['shared:7.2.0'])
    expect(commandSinceFilterKeys({ since: '7.4.0', valkeySince: '9.0.0' })).toEqual([
      'redis:7.4.0',
      'valkey:9.0.0',
    ])
    expect(commandSinceFilterKeys({ since: '8.8.0' })).toEqual(['redis:8.8.0'])
    expect(commandSinceFilterKeys({ since: '', valkeySince: '9.2.0' })).toEqual(['valkey:9.2.0'])
  })

  it('筛选项按 Redis、Valkey、共用旧版本分组，组内降序', () => {
    expect(
      sortCommandSinceFilterKeys([
        'shared:7.2.0',
        'redis:7.4.0',
        'valkey:9.1.0',
        'redis:8.12.0',
        'valkey:9.2.0',
        'shared:7.0.0',
      ]),
    ).toEqual([
      'redis:8.12.0',
      'redis:7.4.0',
      'valkey:9.2.0',
      'valkey:9.1.0',
      'shared:7.2.0',
      'shared:7.0.0',
    ])
    expect(formatCommandSinceFilter('redis:7.4.0')).toBe('Redis 7.4.0')
    expect(formatCommandSinceFilter('valkey:9.0.0')).toBe('Valkey 9.0.0')
    expect(formatCommandSinceFilter('shared:7.2.0')).toBe('7.2.0')
  })

  it('同一命令可被 Redis 或 Valkey 版本筛中', () => {
    const hexpire = { since: '7.4.0', valkeySince: '9.0.0' }
    expect(commandMatchesSinceFilter(hexpire, ['redis:7.4.0'])).toBe(true)
    expect(commandMatchesSinceFilter(hexpire, ['valkey:9.0.0'])).toBe(true)
    expect(commandMatchesSinceFilter(hexpire, ['redis:8.0.0'])).toBe(false)
    expect(commandMatchesSinceFilter({ since: '7.2.0' }, ['shared:7.2.0'])).toBe(true)
  })

  it('Valkey 版本与 Redis 不一致时需要提示', () => {
    expect(commandSinceValkeyDiffers({ since: '7.2.0' })).toBe(false)
    expect(commandSinceValkeyDiffers({ since: '7.4.0', valkeySince: '9.0.0' })).toBe(true)
    expect(commandSinceValkeyDiffers({ since: '8.8.0' })).toBe(true)
    expect(commandSinceValkeyDiffers({ since: '', valkeySince: '9.2.0' })).toBe(true)
  })
})
