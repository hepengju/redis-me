import { describe, expect, it } from 'vite-plus/test'

import { utf8TextToBase64 } from '@/utils/codec/format'

import {
  CMS_DEFAULT_DEPTH,
  CMS_DEFAULT_WIDTH,
  CUCKOO_DEFAULT_CAPACITY,
  isCmsType,
  isCuckooType,
  isSketchType,
  validateCmsDim,
  validateCmsItems,
  validateCuckooCapacity,
} from './sketch'

describe('Sketch 类型', () => {
  it('Bloom / Cuckoo / CMS 都算 sketch', () => {
    expect(isSketchType('bloom')).toBe(true)
    expect(isSketchType('bloomfltr')).toBe(true)
    expect(isSketchType('cuckoo')).toBe(true)
    expect(isSketchType('cms')).toBe(true)
    expect(isSketchType('topk')).toBe(false)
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
