import { describe, expect, it } from 'vite-plus/test'

import { meFormatViewValue, utf8TextToBase64 } from '@/utils/codec/format'

import { buildValueColumns, fieldScanValueForJsonView } from './table-view'

const wireToUtf8JsonText = (wire: unknown) => {
  if (typeof wire !== 'string' || !wire) return ''
  return meFormatViewValue(wire, 'utf8')
}

describe('fieldScanValueForJsonView', () => {
  it('Hash 解码字段并保留 TTL', () => {
    expect(
      fieldScanValueForJsonView(
        'hash',
        [{ key: utf8TextToBase64('a'), value: utf8TextToBase64('1'), ttl: 9 }],
        { pathhashPathList: false, wireToUtf8JsonText },
      ),
    ).toEqual([{ key: 'a', value: '1', ttl: 9 }])
  })

  it('PathHash 路径列表只输出路径', () => {
    expect(
      fieldScanValueForJsonView('pathhash', [{ key: utf8TextToBase64('app') }], {
        pathhashPathList: true,
        wireToUtf8JsonText,
      }),
    ).toEqual(['app'])
  })

  it('TimeSeries 明文不解码', () => {
    expect(
      fieldScanValueForJsonView('timeseries', [{ key: '1', value: '2' }], {
        pathhashPathList: false,
        wireToUtf8JsonText,
      }),
    ).toEqual([{ key: '1', value: '2' }])
  })
})

describe('buildValueColumns', () => {
  const t = (key: string) => key
  const base = {
    pathhashPathList: false,
    showHashFieldTtl: false,
    t,
    wireDisplay: (raw: unknown) => (typeof raw === 'string' ? raw : ''),
    fieldRowDisplayValue: () => '',
    compareFieldRowValue: () => 0,
    formatFieldTtl: () => '',
  }

  it('TopK 列出元素和计数', () => {
    expect(buildValueColumns({ ...base, type: 'topk' }).map(col => col.key)).toEqual([
      'seq',
      'value',
      'count',
      'action',
    ])
  })

  it('PathHash 路径列表不显示值列', () => {
    expect(
      buildValueColumns({ ...base, type: 'pathhash', pathhashPathList: true }).map(col => col.key),
    ).toEqual(['seq', 'key', 'action'])
  })
})
