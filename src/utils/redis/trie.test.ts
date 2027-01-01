import { describe, expect, it } from 'vite-plus/test'

import { utf8TextToBase64 } from '@/utils/codec/format'

import { validateTrieItems } from './trie'

describe('validateTrieItems', () => {
  const value = utf8TextToBase64('alice')
  const item = (v: string, score: number | null = 1, payload = '') => ({ value: v, score, payload })

  it('合法批次通过', () => {
    expect(validateTrieItems([item(value), item(value, 0), item(value, -1.5)])).toBeNull()
  })

  it('拒绝空词条和 0 字节', () => {
    expect(validateTrieItems([])).toBe('required')
    expect(validateTrieItems([item(value), item('')])).toBe('required')
    expect(validateTrieItems([item(value), item(btoa('a\0b'))])).toBe('nul')
  })

  it('分数须为有限数字', () => {
    expect(validateTrieItems([item(value, null)])).toBe('score')
    expect(validateTrieItems([item(value, Number.NaN)])).toBe('score')
    expect(validateTrieItems([item(value, Number.POSITIVE_INFINITY)])).toBe('score')
  })

  it('非法 base64 不在前端抛异常，交给后端报错', () => {
    expect(validateTrieItems([item('!!!')])).toBeNull()
  })
})
