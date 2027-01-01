// Trie 写入校验。词条和 payload 在 IPC 上恒为 base64 wire。

/** 打开 Trie 时 FT.SUGGET 的默认 MAX；Redis 默认 5，界面一次多取一些 */
export const TRIE_DEFAULT_MAX = 20

export type TrieInputError = 'required' | 'nul' | 'score'

function hasNul(wire: string): boolean {
  try {
    return atob(wire).includes('\0')
  } catch {
    // 用户手填的非法 base64 交给后端报解码错误
    return false
  }
}

/** 校验一批已编码的词条；全部合法返回 null */
export function validateTrieItems(
  items: { value: string; score: number | null | undefined; payload?: string }[],
): TrieInputError | null {
  if (!items.length) return 'required'
  for (const { value, score } of items) {
    if (!value) return 'required'
    // 服务端按 C 字符串保存，0 字节之后会被截断
    if (hasNul(value)) return 'nul'
    if (score == null || !Number.isFinite(score)) return 'score'
  }
  return null
}
