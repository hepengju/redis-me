import { describe, expect, it } from 'vite-plus/test'

import { utf8TextToBase64 } from '@/utils/codec/format'

import {
  CMS_DEFAULT_DEPTH,
  CMS_DEFAULT_WIDTH,
  CUCKOO_DEFAULT_CAPACITY,
  formatTdigestDisplay,
  isCmsType,
  isCuckooType,
  isSketchType,
  isTdigestType,
  parseTdigestQuery,
  TDIGEST_DEFAULT_COMPRESSION,
  validateCmsDim,
  validateCmsItems,
  validateCuckooCapacity,
  validateTdigestCompression,
  validateTdigestItems,
} from './sketch'

describe('Sketch 类型', () => {
  it('Bloom / Cuckoo / CMS 都算 sketch', () => {
    expect(isSketchType('bloom')).toBe(true)
    expect(isSketchType('bloomfltr')).toBe(true)
    expect(isSketchType('cuckoo')).toBe(true)
    expect(isSketchType('cms')).toBe(true)
    expect(isSketchType('topk')).toBe(false)
    expect(isSketchType('tdigest')).toBe(false)
    expect(isTdigestType('tdigest')).toBe(true)
    expect(isCuckooType('cuckoo')).toBe(true)
    expect(isCmsType('cms')).toBe(true)
  })
})

describe('Cuckoo / CMS 新建参数', () => {
  it('默认值合法', () => {
    expect(validateCuckooCapacity(CUCKOO_DEFAULT_CAPACITY)).toBeNull()
    expect(validateCmsDim(CMS_DEFAULT_WIDTH, CMS_DEFAULT_DEPTH)).toBeNull()
  })

  it('容量、width、depth 须为正整数', () => {
    expect(validateCuckooCapacity(0)).toBe('capacity')
    expect(validateCuckooCapacity(1.5)).toBe('capacity')
    expect(validateCmsDim(0, 5)).toBe('width')
    expect(validateCmsDim(2000, 0)).toBe('depth')
  })
})

describe('validateCmsItems', () => {
  const value = utf8TextToBase64('alice')
  const item = (v: string, count: number | null = 1) => ({ value: v, count })

  it('合法批次通过', () => {
    expect(validateCmsItems([item(value), item(value, 3)])).toBeNull()
  })

  it('拒绝空元素和非正整数增量', () => {
    expect(validateCmsItems([])).toBe('required')
    expect(validateCmsItems([item('')])).toBe('required')
    expect(validateCmsItems([item(value, 0)])).toBe('increment')
    expect(validateCmsItems([item(value, 1.5)])).toBe('increment')
  })
})

describe('TDigest 新建与查询', () => {
  it('compression 可空，填写须为正整数', () => {
    expect(validateTdigestCompression(null)).toBeNull()
    expect(validateTdigestCompression(TDIGEST_DEFAULT_COMPRESSION)).toBeNull()
    expect(validateTdigestCompression(0)).toBe('compression')
    expect(validateTdigestCompression(1.5)).toBe('compression')
  })

  it('观测值须为有限数字；新建可留空', () => {
    expect(validateTdigestItems([{ value: '' }], true)).toBeNull()
    expect(validateTdigestItems([{ value: '1' }, { value: ' 9.5 ' }], false)).toBeNull()
    expect(validateTdigestItems([{ value: '' }], false)).toBe('required')
    expect(validateTdigestItems([{ value: 'a' }], false)).toBe('number')
    expect(validateTdigestItems([{ value: 'Infinity' }], false)).toBe('number')
  })

  it('分位须在 0～1；数值查询只要求是数字', () => {
    expect(parseTdigestQuery('0.5, 0.9', 'quantile')).toEqual({ items: ['0.5', '0.9'] })
    expect(parseTdigestQuery('1.5', 'quantile')).toEqual({ error: 'quantile' })
    expect(parseTdigestQuery('9 10', 'cdf')).toEqual({ items: ['9', '10'] })
    expect(parseTdigestQuery('', 'cdf')).toEqual({ error: 'required' })
    expect(parseTdigestQuery('x', 'cdf')).toEqual({ error: 'number' })
  })

  it('空结构 nan 显示为 -', () => {
    expect(formatTdigestDisplay('nan')).toBe('-')
    expect(formatTdigestDisplay('NaN')).toBe('-')
    expect(formatTdigestDisplay('')).toBe('-')
    expect(formatTdigestDisplay('9')).toBe('9')
    expect(formatTdigestDisplay('inf')).toBe('inf')
  })
})
