import { describe, expect, it } from 'vite-plus/test'

import { utf8TextToBase64 } from '@/utils/codec/format'

import { resolvePathhashPrefixQuery } from './pathhash-nav'

describe('resolvePathhashPrefixQuery', () => {
  it('查询串未改时沿用打开时的 wire', () => {
    const wire = utf8TextToBase64('app/api')
    expect(resolvePathhashPrefixQuery('app/api', 'app/api', wire, 'utf8')).toBe(wire)
  })

  it('空路径 wire 为空串时按展示串重新编码', () => {
    expect(resolvePathhashPrefixQuery('', '', '', 'utf8')).toBe(utf8TextToBase64(''))
  })

  it('用户改过查询串后按当前展示编码', () => {
    const wire = utf8TextToBase64('app/api')
    expect(resolvePathhashPrefixQuery('app', 'app/api', wire, 'utf8')).toBe(utf8TextToBase64('app'))
  })
})
