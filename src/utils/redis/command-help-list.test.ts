import { describe, expect, it } from 'vite-plus/test'

import type { CommandHelpRow } from '@/locales/cmd'

import {
  commandHelpMatchesKeyword,
  commandHelpMatchesMeta,
  countCommandHelpByGroup,
  sortCommandHelpGroups,
} from './command-help-list'

function row(partial: Partial<CommandHelpRow> & Pick<CommandHelpRow, 'key'>): CommandHelpRow {
  return {
    title: partial.key,
    group: 'list',
    summary: '',
    since: '1.0.0',
    usage: partial.key,
    readonly: false,
    ...partial,
  }
}

describe('commandHelpMatchesKeyword', () => {
  const blmove = row({
    key: 'BLMOVE',
    usage: 'BLMOVE source destination <LEFT | RIGHT> <LEFT | RIGHT> timeout',
    summary: 'Pop an element from a list, push it to another list and return it',
  })

  it('空关键词不过滤', () => {
    expect(commandHelpMatchesKeyword(blmove, '  ')).toBe(true)
  })

  it('可按命令、用法、说明匹配，大小写不敏感', () => {
    expect(commandHelpMatchesKeyword(blmove, 'blmove')).toBe(true)
    expect(commandHelpMatchesKeyword(blmove, 'LEFT RIGHT')).toBe(true)
    expect(commandHelpMatchesKeyword(blmove, 'another list')).toBe(true)
    expect(commandHelpMatchesKeyword(blmove, 'HSET')).toBe(false)
  })
})

describe('commandHelpMatchesMeta', () => {
  const get = row({ key: 'GET', group: 'string', since: '1.0.0', readonly: true })
  const set = row({ key: 'SET', group: 'string', since: '1.0.0', readonly: false })

  it('版本与只读同时生效', () => {
    expect(
      commandHelpMatchesMeta(get, { keyword: '', since: 'shared:1.0.0', readonlyOnly: true }),
    ).toBe(true)
    expect(
      commandHelpMatchesMeta(set, { keyword: '', since: 'shared:1.0.0', readonlyOnly: true }),
    ).toBe(false)
    expect(
      commandHelpMatchesMeta(get, { keyword: 'GET', since: 'redis:8.0.0', readonlyOnly: false }),
    ).toBe(false)
  })
})

describe('sortCommandHelpGroups', () => {
  it('已知分类按固定顺序，未知分类排在末尾', () => {
    expect(sortCommandHelpGroups(['server', 'list', 'zzz-mod', 'string', 'aaa-mod'])).toEqual([
      'string',
      'list',
      'server',
      'aaa-mod',
      'zzz-mod',
    ])
  })
})

describe('countCommandHelpByGroup', () => {
  it('按 group 累计，缺席分类不出现', () => {
    expect(
      countCommandHelpByGroup([{ group: 'list' }, { group: 'hash' }, { group: 'list' }]),
    ).toEqual({ list: 2, hash: 1 })
  })
})
