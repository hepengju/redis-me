import { describe, expect, it } from 'vite-plus/test'

import { isReadonlyCommand, parseCommandName } from '@/locales/cmd'
import { enCommands } from '@/locales/cmd/en'
import { formatCommandHelpSince, isSharedCommandSince } from '@/utils/redis/redis-version'

describe('parseCommandName', () => {
  it('空命令', () => {
    expect(parseCommandName('')).toBe('')
    expect(parseCommandName('   ')).toBe('')
  })

  it('优先匹配最长已知前缀，大小写不敏感', () => {
    expect(parseCommandName('get mykey')).toBe('GET')
    expect(parseCommandName('ACL GETUSER alice')).toBe('ACL GETUSER')
    expect(parseCommandName('acl getuser')).toBe('ACL GETUSER')
    expect(parseCommandName('config get maxmemory')).toBe('CONFIG GET')
  })

  it('未知命令退回第一个词', () => {
    expect(parseCommandName('FOO BAR BAZ')).toBe('FOO')
  })
})

describe('isReadonlyCommand', () => {
  it('只读、写入、灰区、黑名单和未知命令', () => {
    expect(isReadonlyCommand('')).toBe(false)
    expect(isReadonlyCommand('  GET mykey  ')).toBe(true)
    expect(isReadonlyCommand('BITCOUNT k')).toBe(true)
    expect(isReadonlyCommand('SET k v')).toBe(false)
    expect(isReadonlyCommand('PING')).toBe(true)
    expect(isReadonlyCommand('CONFIG GET *')).toBe(true)
    expect(isReadonlyCommand('CONFIG SET a b')).toBe(false)
    expect(isReadonlyCommand('ACL GETUSER default')).toBe(true)
    expect(isReadonlyCommand('ACL SETUSER x on')).toBe(false)
    expect(isReadonlyCommand('ACL GETROLE reader')).toBe(true)
    expect(isReadonlyCommand('ACL SETROLE reader +@read')).toBe(false)
    expect(isReadonlyCommand('BLESS GET k')).toBe(true)
    expect(isReadonlyCommand('BLESS SET k NO-EVICT')).toBe(false)
    expect(isReadonlyCommand('BITRANGEINTARRAY bits 0 -1')).toBe(true)
    expect(isReadonlyCommand('STTL s MEMBERS 1 a')).toBe(true)
    expect(isReadonlyCommand('SEXPIRE s 10 MEMBERS 1 a')).toBe(false)
    expect(isReadonlyCommand('CLUSTERSCAN 0')).toBe(true)
    expect(isReadonlyCommand('HOTKEYS GET')).toBe(true)
    expect(isReadonlyCommand('HOTKEYS RESET')).toBe(false)
    expect(isReadonlyCommand('PHGET tree app host')).toBe(true)
    expect(isReadonlyCommand('PHSET tree app FIELDS 1 host local')).toBe(false)
    expect(isReadonlyCommand('CONFIG INFO maxmemory')).toBe(true)
    expect(isReadonlyCommand('HTTL h FIELDS 1 f')).toBe(true)
    expect(isReadonlyCommand('HEXPIRE h 10 FIELDS 1 f')).toBe(false)
    expect(isReadonlyCommand('DIGEST k')).toBe(true)
    expect(isReadonlyCommand('DELEX k')).toBe(false)
    expect(isReadonlyCommand('XDELEX s IDS 1 1-1')).toBe(false)
    expect(isReadonlyCommand('CLUSTER SLOT-STATS SLOTSRANGE 0 1')).toBe(true)
    expect(isReadonlyCommand('CLUSTER MIGRATION STATUS ALL')).toBe(false)
    expect(isReadonlyCommand('CLIENT SETNAME app')).toBe(false)
    expect(isReadonlyCommand('EVAL "return 1" 0')).toBe(false)
    expect(isReadonlyCommand('MULTI')).toBe(false)
    expect(isReadonlyCommand('SCRIPT LOAD abc')).toBe(false)
    expect(isReadonlyCommand('NOPE')).toBe(false)
    expect(isReadonlyCommand('FT.SEARCH idx *')).toBe(true)
    expect(isReadonlyCommand('FT.INFO idx')).toBe(true)
    expect(isReadonlyCommand('FT._LIST')).toBe(true)
    expect(isReadonlyCommand('FT.CREATE idx ON HASH PREFIX 1 u: SCHEMA t TEXT')).toBe(false)
    expect(isReadonlyCommand('FT.DROPINDEX idx')).toBe(false)
  })
})

describe('命令帮助版本字段', () => {
  it('Valkey 独有命令 since 为空且带 valkeySince；分叉后 Redis 命令不把 7.4 当成共用', () => {
    const byKey = Object.fromEntries(enCommands.map(row => [row.key, row]))
    expect(byKey['ACL SETROLE']).toMatchObject({ since: '', valkeySince: '9.2.0' })
    expect(formatCommandHelpSince(byKey['ACL SETROLE']!)).toBe('Valkey 9.2.0')
    expect(byKey.HEXPIRE).toMatchObject({ since: '7.4.0', valkeySince: '9.0.0' })
    expect(formatCommandHelpSince(byKey.HEXPIRE!)).toBe('Redis 7.4.0 / Valkey 9.0.0')
    expect(byKey.HGETDEL).toMatchObject({ since: '8.0.0', valkeySince: '9.1.0' })
    expect(byKey.MSETEX).toMatchObject({ since: '8.4.0', valkeySince: '9.1.0' })
    expect(byKey['CLUSTER SLOT-STATS']).toMatchObject({ since: '8.2.0', valkeySince: '8.0.0' })
    expect(formatCommandHelpSince(byKey.VADD!)).toBe('Redis 8.0.0')
    expect(isSharedCommandSince(byKey.GET!.since)).toBe(true)
    for (const row of enCommands) {
      if (!row.since) expect(row.valkeySince, row.key).toBeTruthy()
    }
  })
})
