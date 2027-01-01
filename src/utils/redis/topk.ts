// TopK 写入校验。元素在 IPC 上恒为 base64 wire。

/** TOPK.INCRBY 单项增量上限，与后端 TOPK_INCREMENT_MAX 一致 */
export const TOPK_INCREMENT_MAX = 100000

export type TopkInputError = 'required' | 'nul' | 'increment'

function hasNul(wire: string): boolean {
  try {
    return atob(wire).includes('\0')
  } catch {
    // 用户手填的非法 base64 交给后端报解码错误
    return false
  }
}

/** 校验一批已编码的元素；全部合法返回 null */
export function validateTopkItems(
  items: { value: string; count: number | null | undefined }[],
): TopkInputError | null {
  if (!items.length) return 'required'
  for (const { value, count } of items) {
    if (!value) return 'required'
    // 服务端按 C 字符串保存，0 字节之后会被截断
    if (hasNul(value)) return 'nul'
    if (count == null || !Number.isInteger(count) || count < 1 || count > TOPK_INCREMENT_MAX) {
      return 'increment'
    }
  }
  return null
}

/** 新建 TopK 时 k 的默认值 */
export const TOPK_DEFAULT_K = 10
