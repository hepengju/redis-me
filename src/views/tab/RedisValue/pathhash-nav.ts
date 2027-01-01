// PathHash 两层浏览：路径列表 / 进入路径，以及祖先查询。扫描和表格仍由详情页壳负责。
import { computed, inject, ref, type ComputedRef } from 'vue'

import { shareProvideKey } from '@/types/me-interface'
import { meCommands, meErr } from '@/utils/app/util'
import { IPC_WIRE_FORMAT, meViewToWire, type ViewBytesFormat } from '@/utils/codec/format'

/** 查询串未改时沿用打开弹框时的 wire，避免二进制路径被展示串改掉 */
export function resolvePathhashPrefixQuery(
  display: string,
  display0: string,
  wire0: string,
  viewFmt: ViewBytesFormat,
): string {
  if (wire0 !== '' && display === display0) return wire0
  return meViewToWire(display, viewFmt)
}

export function usePathHashNav(options: {
  type: ComputedRef<string | undefined>
  displayBytesFormat: () => ViewBytesFormat
  wireDisplay: (raw: unknown) => string
  fieldKeyword: () => string
}) {
  const share = inject(shareProvideKey)!
  const pathhashType = computed(() => options.type.value === 'pathhash')
  // null 列路径；字符串（含空串）进入该路径。wire 与 fieldScan 行 key 一致
  const pathhashSelected = ref<string | null>(null)
  const pathhashInPath = computed(() => pathhashType.value && pathhashSelected.value != null)
  const pathhashPathList = computed(() => pathhashType.value && pathhashSelected.value == null)

  const prefixesVisible = ref(false)
  const prefixesQuery = ref('')
  const prefixesRows = ref<string[]>([])
  const prefixesLoading = ref(false)
  const prefixesQueried = ref(false)
  // 打开弹框时的路径 wire / 展示；未改查询串时沿用 wire
  const prefixesQueryWire = ref('')
  const prefixesDisplay0 = ref('')

  function reset() {
    pathhashSelected.value = null
    prefixesVisible.value = false
  }

  function enterPath(path: string) {
    pathhashSelected.value = path
  }

  function leavePath() {
    pathhashSelected.value = null
  }

  async function queryPrefixes() {
    const conn = share.conn
    const key = share.redisKey
    if (!conn || !key) return
    prefixesLoading.value = true
    try {
      const query = resolvePathhashPrefixQuery(
        prefixesQuery.value,
        prefixesDisplay0.value,
        prefixesQueryWire.value,
        options.displayBytesFormat(),
      )
      prefixesRows.value = await meCommands.pathhashPrefixes(conn.id, {
        key,
        query,
        valFmt: IPC_WIRE_FORMAT,
      })
      prefixesQueried.value = true
    } catch (e) {
      meErr(e instanceof Error ? e.message : String(e))
    } finally {
      prefixesLoading.value = false
    }
  }

  function openPrefixes() {
    if (pathhashSelected.value != null) {
      prefixesQueryWire.value = pathhashSelected.value
      prefixesQuery.value = options.wireDisplay(pathhashSelected.value)
    } else {
      prefixesQueryWire.value = ''
      prefixesQuery.value = options.fieldKeyword()
    }
    prefixesDisplay0.value = prefixesQuery.value
    prefixesRows.value = []
    prefixesQueried.value = false
    prefixesVisible.value = true
    // 空路径的展示和 wire 都是空串，进入路径后仍要立刻查祖先
    if (pathhashSelected.value != null || prefixesQuery.value) {
      void queryPrefixes()
    }
  }

  function closePrefixes() {
    prefixesVisible.value = false
  }

  /** 新增字段时带上当前路径；路径列表层给空串，由用户在表单里填 */
  function addDraft(): { pathhashPath: string; pathhashPathWire: string } {
    const selected = pathhashSelected.value
    return {
      pathhashPath: selected != null ? options.wireDisplay(selected) : '',
      pathhashPathWire: selected ?? '',
    }
  }

  return {
    pathhashType,
    pathhashSelected,
    pathhashInPath,
    pathhashPathList,
    prefixesVisible,
    prefixesQuery,
    prefixesRows,
    prefixesLoading,
    prefixesQueried,
    reset,
    enterPath,
    leavePath,
    queryPrefixes,
    openPrefixes,
    closePrefixes,
    addDraft,
  }
}
