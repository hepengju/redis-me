// 键值表格列和 JSON 视图映射。index.vue 只传入当前类型和展示回调。
import type { MeColumn } from '@/components/me-table/column'

import { streamIdToDate, tsTimestampToDate, type ValueTableRow } from './helpers'

type Translate = (key: string) => string

function plainCellText(value: unknown): string {
  if (typeof value === 'string') return value
  if (typeof value === 'number' || typeof value === 'boolean') return String(value)
  return ''
}

export function fieldScanValueForJsonView(
  type: string,
  value: unknown,
  options: { pathhashPathList: boolean; wireToUtf8JsonText: (wire: unknown) => string },
): unknown {
  if (value == null) return value
  const { pathhashPathList, wireToUtf8JsonText } = options
  switch (type) {
    case 'hash':
      return (value as ValueTableRow[]).map(row => {
        const out: Record<string, unknown> = {
          key: wireToUtf8JsonText(row.key),
          value: wireToUtf8JsonText(row.value),
        }
        if (row.ttl != null) out.ttl = row.ttl
        return out
      })
    case 'list':
    case 'array':
      return (value as ValueTableRow[]).map(row => ({
        index: row.index,
        value: wireToUtf8JsonText(row.value),
      }))
    case 'set':
      return (value as unknown[]).map(v => wireToUtf8JsonText(v))
    case 'zset':
      return (value as ValueTableRow[]).map(row => ({
        value: wireToUtf8JsonText(row.value),
        score: row.score,
      }))
    case 'topk':
      return (value as ValueTableRow[]).map(row => ({
        value: wireToUtf8JsonText(row.value),
        count: row.count,
      }))
    case 'trie':
      return (value as ValueTableRow[]).map(row => ({
        value: wireToUtf8JsonText(row.value),
        score: row.score,
        payload: row.payload ? wireToUtf8JsonText(row.payload) : '',
      }))
    case 'vectorset':
      // { name, vector, attrs } 对象数组
      return (value as { name: string; vector: string; attrs: string }[]).map(v => {
        const tryParse = (s: string) => {
          if (!s) return s
          try {
            return JSON.parse(s)
          } catch {
            return s
          }
        }
        return {
          name: wireToUtf8JsonText(v.name),
          vector: tryParse(v.vector || ''),
          attrs: tryParse(v.attrs || ''),
        }
      })
    case 'timeseries':
      // timestamp/value 为明文，不做 wire 解码
      return (value as ValueTableRow[]).map(row => ({
        key: plainCellText(row.key),
        value: plainCellText(row.value),
      }))
    case 'pathhash':
      // 路径列表只有路径；进入路径后与 Hash 相同
      if (pathhashPathList) {
        return (value as ValueTableRow[]).map(row => wireToUtf8JsonText(row.key))
      }
      return (value as ValueTableRow[]).map(row => ({
        key: wireToUtf8JsonText(row.key),
        value: wireToUtf8JsonText(row.value),
      }))
    default:
      return value
  }
}

export function buildValueColumns(options: {
  type: string | undefined
  pathhashPathList: boolean
  showHashFieldTtl: boolean
  t: Translate
  wireDisplay: (raw: unknown) => string
  fieldRowDisplayValue: (row: ValueTableRow) => string
  compareFieldRowValue: (a: ValueTableRow, b: ValueTableRow) => number
  formatFieldTtl: (ttl: number | undefined, expireAtMs?: number | null) => string
}): MeColumn<ValueTableRow>[] {
  const {
    type,
    pathhashPathList,
    showHashFieldTtl,
    t,
    wireDisplay,
    fieldRowDisplayValue,
    compareFieldRowValue,
    formatFieldTtl,
  } = options
  const cols: MeColumn<ValueTableRow>[] = [
    { key: 'seq', title: '#', width: 50, align: 'center', index: true },
  ]
  if (type === 'stream') {
    cols.push({
      key: 'id',
      prop: 'id',
      title: t('redisValue.id'),
      width: 350,
      formatter: row => {
        const id = String(row.id ?? '')
        const date = streamIdToDate(id)
        return date ? `${id} ${date}` : id
      },
    })
  }
  if (type === 'hash' || type === 'timeseries' || type === 'pathhash') {
    cols.push({
      key: 'key',
      prop: 'key',
      title:
        type === 'timeseries'
          ? t('redisValue.timestamp')
          : pathhashPathList
            ? t('fieldAdd.pathhashPath')
            : t('redisValue.key'),
      // TimeSeries 宽度对齐 Stream ID；Hash 为弹性列
      ...(type === 'timeseries' ? { width: 350 } : { minWidth: 180 }),
      formatter: row => {
        const key = row.key
        if (pathhashPathList && !key) return t('redisValue.pathhashEmptyPath')
        if (type !== 'timeseries') return wireDisplay(key)
        const ts = String(key ?? '')
        const date = tsTimestampToDate(ts)
        return date ? `${ts} ${date}` : ts
      },
    })
  }
  if (type === 'list' || type === 'array') {
    cols.push({ key: 'index', prop: 'index', title: t('redisValue.index'), width: 100 })
  }
  if (!pathhashPathList)
    cols.push({
      key: 'value',
      prop: 'value',
      title:
        type === 'vectorset' || type === 'topk'
          ? t('redisValue.element')
          : type === 'trie'
            ? t('redisValue.trieTerm')
            : t('redisValue.value'),
      minWidth: 180,
      sortMethod: compareFieldRowValue,
      formatter: row => fieldRowDisplayValue(row),
    })
  // VectorSet：元素 → 向量 → 属性（与编辑/新增一致）
  if (type === 'vectorset') {
    cols.push({ key: 'vector', prop: 'vector', title: t('fieldSet.vector'), minWidth: 180 })
    cols.push({ key: 'attrs', prop: 'attrs', title: t('fieldSet.attrs'), minWidth: 180 })
  }
  if (type === 'zset') {
    cols.push({ key: 'score', prop: 'score', title: t('redisValue.score'), width: 140 })
  }
  if (type === 'topk') {
    cols.push({ key: 'count', prop: 'count', title: t('redisValue.topkCount'), width: 160 })
  }
  if (type === 'trie') {
    // 查询分数常有 18～19 位，140 会省略；200 含左右内边距后能放下全文
    cols.push({ key: 'score', prop: 'score', title: t('redisValue.trieScore'), width: 200 })
    cols.push({
      key: 'payload',
      prop: 'payload',
      title: t('redisValue.triePayload'),
      minWidth: 160,
      formatter: row => (row.payload ? wireDisplay(row.payload) : ''),
    })
  }
  if (showHashFieldTtl) {
    cols.push({
      key: 'ttl',
      prop: 'ttl',
      title: t('redisValue.ttl'),
      width: 180,
      formatter: row => formatFieldTtl(row.ttl, row.expireAtMs),
    })
  }
  // 操作列宽 90px：3 图标两端对齐、2 图标均布都放得下，且离边缘不局促
  cols.push({ key: 'action', title: t('action'), width: 90, align: 'center', fixed: 'right' })
  return cols
}
