<script setup lang="ts">
// #region 导入
import { listen } from '@tauri-apps/api/event'
import { save } from '@tauri-apps/plugin-dialog'
import { useIntervalFn, useNow } from '@vueuse/core'
import {
  computed,
  inject,
  nextTick,
  onMounted,
  onUnmounted,
  ref,
  useTemplateRef,
  watch,
  watchEffect,
} from 'vue'
import { useI18n } from 'vue-i18n'

import { type MeColumn, truncateCellDisplay } from '@/components/me-table/column'
import MeSelectUpDownIcon from '@/components/MeSelectUpDownIcon.vue'
import { shareProvideKey, connUiProvideKey } from '@/types/me-interface'
import type {
  FieldScanResult,
  RedisFieldAsCommand_Deserialize,
  RedisFieldDel_Deserialize,
  RedisFieldGet_Deserialize,
  RedisFieldValue,
  RedisKey_Deserialize,
  ScanCursor,
} from '@/types/tauri-specta'
import { defaultSettings } from '@/utils/app/settings-defaults'
import {
  bus,
  KEY_DELETE,
  KEY_REFRESH,
  requestSearchCreate,
  meCommands,
  meCommandsQuiet,
  meConfirm,
  meCopy,
  meDeleteKey,
  meErr,
  formatSpectaErrorForUser,
  meHumanSeconds,
  estimateStringMemory,
  meHumanSize,
  meFormatDisplayValue,
  meJsonNormal,
  meOk,
  meWarn,
  sleep,
} from '@/utils/app/util'
import {
  detectViewFormatAuto,
  detectedCustomLabel,
  detectedViewLabel,
  type DetectedViewAuto,
  type DetectedViewFormat,
} from '@/utils/codec/detect-view-format'
import {
  IPC_WIRE_FORMAT,
  VIEW_FORMAT_OPTIONS,
  autoCustomCodecs,
  customFormatName,
  customFormatValue,
  isCustomView,
  probeAutoCustomCodecs,
  isReadonlyView,
  isStringOnlyView,
  isViewDecodeError,
  meFormatViewValue,
  meFormatViewValueAsync,
  meViewToWire,
  meViewToWireAsync,
  needsJsonNormalize,
  readonlyViewTip,
  viewFmtForField,
  type ViewBytesFormat,
} from '@/utils/codec/format'
import { isConnMinimalMode } from '@/utils/conn'
import { useFavorites, addFavorite, removeFavorite, isFavorited } from '@/utils/redis/favorite'
import { captureKeyMemoryWrite, invalidateKeyMemory } from '@/utils/redis/key-memory-cache'
import { invalidateKeyTtl } from '@/utils/redis/key-ttl-cache'
import { invalidateKeyType, resolveKeyType } from '@/utils/redis/key-type-cache'
import { hasValueView, supportsCopyAsCommand, toRedisRawType } from '@/utils/redis/redis-display'
import {
  buildScanPattern,
  buildLocalFilterPattern,
  compileRedisGlobFilter,
  computeScanProgress,
} from '@/utils/redis/redis-glob'
import { indexCreateDraft, type IndexDraftField } from '@/utils/redis/search-ddl'
import { TRIE_DEFAULT_MAX } from '@/utils/redis/trie'
import { normalizeTsRangeBound } from '@/utils/redis/ts-range'
import { meTtlFromAt, meTtlToAt } from '@/utils/redis/ttl'
import KeyRename from '@/views/key/KeyRename.vue'
import CommandHelp from '@/views/tools/CommandHelp.vue'
import FieldAdd from '@/views/tools/FieldAdd.vue'
import TTLSet from '@/views/tools/TTLSet.vue'

import CustomCodec from './CustomCodec.vue'
import FieldSet from './FieldSet.vue'
import FieldTtlHint from './FieldTtlHint.vue'
import {
  KEY_TYPE_TO_GROUP,
  KEY_INFO_COMMAND,
  fieldValueRows,
  formatTtlExpireTooltip,
  formatFieldTtlCell,
  isAppErrorCode,
  isStringLikeType,
  listRowRedisIndex,
  mergeFieldScanPage,
  parseListIndexInput,
  removeScannedFieldRow,
  pinFieldExpireAt,
  shouldFieldScanAuto,
  streamIdToDate,
  tsTimestampToDate,
  supportsFieldDelete,
  supportsFieldEdit,
  supportsFieldRowRefresh,
  supportsFieldServerScan,
  isSketchType,
  isTdigestType,
  supportsTableView,
  toViewState,
  type FieldScanViewState,
  type ValueTableRow,
} from './helpers'
import SketchDetail from './SketchDetail.vue'
import TableArLastItems from './TableArLastItems.vue'
import TableGroup from './TableGroup.vue'
import TableHashKeys from './TableHashKeys.vue'
import TableInfo from './TableInfo.vue'
import TableTsChart from './TableTsChart.vue'
import TableVSim from './TableVSim.vue'
import TableZsetRange from './TableZsetRange.vue'
import TdigestDetail from './TdigestDetail.vue'
import ValueShortcut from './ValueShortcut.vue'
// #endregion

// 键值详情页：fieldScan 拉取（IPC 恒 base64）→ 前端按数据编码展示 → set / field* 写回。
// 数据流：srcWire 不被展示覆盖；切编码只重算展示，不打 Redis。

// #region 共享上下文与权限
const { t } = useI18n()
const share = inject(shareProvideKey)!
const connUi = inject(connUiProvideKey)!
const canEdit = computed(() => !share.readonly)
// #endregion

// #region 核心状态与键类型
// 基础
const redisValue = ref<FieldScanViewState | null>(null)
const cursor = ref<ScanCursor | null>(null) // list/hash/set/zset/stream 分页游标
let cursorScanKey = '' // 游标产生时的扫描条件快照（方向/区间/MATCH）；续扫不匹配则降级整键重扫
const loading = ref(false)
const isSavingValue = ref(false) // STRING/JSON 保存中，底栏保存钮转圈
const isPretty = ref(true)

// 键类型派生
const stringType = computed(() => 'string' === redisValue.value?.type)
const jsonType = computed(() => 'json' === redisValue.value?.type)
const streamType = computed(() => 'stream' === redisValue.value?.type)
const timeseriesType = computed(() => 'timeseries' === redisValue.value?.type)
const hashType = computed(() => 'hash' === redisValue.value?.type)
const listType = computed(() => 'list' === redisValue.value?.type)
const arrayType = computed(() => 'array' === redisValue.value?.type)
const vectorsetType = computed(() => 'vectorset' === redisValue.value?.type)
const setType = computed(() => 'set' === redisValue.value?.type)
const zsetType = computed(() => 'zset' === redisValue.value?.type)
const topkType = computed(() => 'topk' === redisValue.value?.type)
const trieType = computed(() => 'trie' === redisValue.value?.type)
const pathhashType = computed(() => 'pathhash' === redisValue.value?.type)
// PathHash：null 列路径；字符串（含空串）进入该路径。wire 与 fieldScan 行 key 一致
const pathhashSelected = ref<string | null>(null)
const pathhashInPath = computed(() => pathhashType.value && pathhashSelected.value != null)
const pathhashPathList = computed(() => pathhashType.value && pathhashSelected.value == null)
const pathhashPrefixesVisible = ref(false)
const pathhashPrefixesQuery = ref('')
const pathhashPrefixesRows = ref<string[]>([])
const pathhashPrefixesLoading = ref(false)
const pathhashPrefixesQueried = ref(false)
// 打开弹框时的路径 wire / 展示；未改查询串时沿用 wire，避免二进制路径被展示串改掉
const pathhashPrefixesQueryWire = ref('')
const pathhashPrefixesDisplay0 = ref('')
const sketchType = computed(() => isSketchType(redisValue.value?.type))
const tdigestType = computed(() => isTdigestType(redisValue.value?.type))
const cmsType = computed(() => redisValue.value?.type === 'cms')
const placeholderType = computed(() => !hasValueView(redisValue.value?.type))
// 未知类型、Bloom 家族和 TDigest 没有可复制、美化或改编码的原始内容
const showValueTools = computed(
  () => !placeholderType.value && !sketchType.value && !tdigestType.value,
)
const canEditRow = computed(
  () => canEdit.value && supportsFieldEdit(redisValue.value?.type) && !pathhashPathList.value,
)
const canDeleteRow = computed(() => canEdit.value && supportsFieldDelete(redisValue.value?.type))
const canCopyAsCommand = computed(() => supportsCopyAsCommand(redisValue.value?.type))
const keyInfoCommand = computed(() => KEY_INFO_COMMAND[redisValue.value?.type ?? ''] ?? '')

// Hash 字段 TTL（HTTL）：与 settings.hashFieldTtl 同步，换键/刷新不重置
const scanHashFieldTtl = computed({
  get: () => !!meTauri.settings.hashFieldTtl,
  set: v => {
    meTauri.settings.hashFieldTtl = v
  },
})
const showHashFieldTtlOption = computed(() => hashType.value && share.capabilities.httlSupported)

// 表格工具栏：关键词（Hash/Set/ZSet 兼扫描+本地过滤；List/Stream/TopK 仅本地过滤）
const fieldKeyword = ref('')
const fieldExact = ref(false)
const fieldMatch = computed(() => buildScanPattern(fieldKeyword.value, fieldExact.value))

// 扫描过程状态（暂停 / 批次数 / 每批条数）
const scanCancelled = ref(false)
const scanPaused = ref(false)
const scanLoadAll = ref(false)
const scanBatchCount = ref(0)
const FIELD_SCAN_FETCH_COUNT = computed(() => meTauri.settings.fieldScanCount as number)

// 扫描工具栏展示（进度环、精确勾选、占位符）
const SCAN_CONTROL_MIN_BATCHES = 10
const showScanControl = computed(() => {
  if (!supportsTableView(redisValue.value?.type)) return false
  return scanPaused.value || (loading.value && scanBatchCount.value >= SCAN_CONTROL_MIN_BATCHES)
})
const showFieldExactCheckbox = computed(() => supportsFieldServerScan(redisValue.value?.type))
// Array / VectorSet 无服务端 MATCH：输入框仅本地过滤；精确勾选走 ARGET / VISMEMBER
const fieldScanInputPlaceholder = computed(() => {
  if (trieType.value) return t('redisValue.triePrefixPlaceholder')
  if (pathhashPathList.value) return t('redisValue.pathhashPrefixPlaceholder')
  return listType.value ||
    streamType.value ||
    arrayType.value ||
    vectorsetType.value ||
    topkType.value
    ? t('redisValue.listStreamFilterPlaceholder')
    : t('redisValue.fieldScanPlaceholder')
})
const fieldExactSearchTip = computed(() => {
  if (arrayType.value) return t('redisValue.fieldExactSearchArray')
  if (vectorsetType.value) return t('redisValue.fieldExactSearchVectorSet')
  if (pathhashType.value) return t('redisValue.fieldExactSearchPathHash')
  return t('redisValue.fieldExactSearch')
})
const scanToggleTip = computed(() =>
  loading.value ? t('keyMain.pauseScan') : t('keyMain.resumeScan'),
)
const scanProgress = computed(() =>
  computeScanProgress(
    scanBatchCount.value,
    FIELD_SCAN_FETCH_COUNT.value,
    redisValue.value?.length ?? 0,
    Boolean(cursor.value?.finished),
  ),
)

// 加载结果同步到编辑器 / 「加载更多」按钮
const suppressCodeUpdate = ref(false)
const valueEditorRemountKey = ref(0) // fieldScan 后强制 me-code remount
const showMore = ref(false) // 手动控制，避免 cursor 变化导致按钮闪现

// VectorSet 浏览模式：随机采样（默认，全版本支持）/ 范围查询（需 ≥ 8.4，不支持时报错提示）
const vectorsetSample = ref(true)
const vectorsetBrowseOptions = computed(() => [
  { label: t('redisValue.vectorsetSample'), value: true },
  { label: t('redisValue.vectorsetRange'), value: false },
])

// STRING 大值截断预览
const VALUE_BYTE_LIMIT = computed(
  () =>
    ((window.meTauri.settings.valueByteLimitMB as number) ?? defaultSettings.valueByteLimitMB) *
    1024 *
    1024,
)
const VALUE_PREVIEW_BYTES = computed(
  () => (window.meTauri.settings.valuePreviewBytes as number) ?? defaultSettings.valuePreviewBytes,
)
const forceFullValue = ref(false) // 用户确认后 GET 全量
const fullValueLoading = ref(false) // 「仍要加载全部」专用，与换键 loading 分离
const valueTruncatedDismissed = ref(false)
const valueDownloading = ref(false) // 大值下载中，防重复点击
const valueDownloadPercent = ref(0) // 下载进度百分比，后端每块 emit 更新
const valueTruncated = computed(() => redisValue.value?.valueTruncated ?? false)
const showValueTruncatedAlert = computed(
  () => stringType.value && valueTruncated.value && !valueTruncatedDismissed.value,
)

// List / Stream / ZSet / TimeSeries 扫描范围与方向
const meta = ref({ maxId: '', minId: '' }) // Stream minId / maxId
const listIndexMin = ref('')
const listIndexMax = ref('')
const listDescAsc = ref(true) // true=升序
const streamDescAsc = ref(false) // true=XRANGE 升序；默认降序（XREVRANGE，新→旧），与后端默认一致
const tsDescAsc = ref(false) // true=TS.RANGE；默认倒序（TS.REVRANGE，新→旧）
const zsetScoreMin = ref('')
const zsetScoreMax = ref('')
// TimeSeries：时间戳 / 值区间（明文；空=不限）；无本地关键词过滤，省出工具栏宽度
const tsMin = ref('')
const tsMax = ref('')
const tsMinValue = ref('')
const tsMaxValue = ref('')
// Trie：前缀走服务端 FT.SUGGET，不包 glob；MAX 默认 20
const trieFuzzy = ref(false)
const trieMax = ref(TRIE_DEFAULT_MAX)

function toggleListSortOrder() {
  listDescAsc.value = !listDescAsc.value
  void restartFieldScan()
}
function toggleStreamSortOrder() {
  streamDescAsc.value = !streamDescAsc.value
  void restartFieldScan()
}
function toggleTsSortOrder() {
  tsDescAsc.value = !tsDescAsc.value
  void restartFieldScan()
}
// #endregion

// #region 视图模式（JSON / 表格）
type FieldViewType = 'json' | 'table'
const viewTypeList: FieldViewType[] = ['json', 'table']
const viewType = ref<FieldViewType>('json')

// 默认视图（settings.fieldShow；可传入刚拿到的 type）
function applyDefaultViewType(type?: string) {
  const keyType = type ?? redisValue.value?.type
  if (!keyType || isStringLikeType(keyType) || !supportsTableView(keyType)) {
    viewType.value = 'json'
    return
  }
  if (meTauri.settings.fieldShow === 'table') {
    viewType.value = 'table'
    return
  }
  // auto：沿用上次手动选择的 fieldShowView
  viewType.value = meTauri.settings.fieldShowView === 'json' ? 'json' : 'table'
}

function commitFieldScanReplace(data: FieldScanResult, resetView: boolean) {
  redisValue.value = toViewState(data)
  if (resetView) applyDefaultViewType(data.type) // 换键时同步校正，避免先闪 JSON
}

function onViewTypeChange(val: string | number | boolean) {
  // auto 模式下记录 segmented 手动切换
  if (meTauri.settings.fieldShow !== 'auto') return
  if (val === 'json' || val === 'table') {
    meTauri.settings.fieldShowView = val
  }
}

watchEffect(() => {
  // string / json 仅 JSON 视图
  if (stringType.value || jsonType.value) {
    viewType.value = 'json'
  }
})
// #endregion

// #region 字节格式与展示快照
// 原则：切编码只重算展示，不打 Redis；displayWire 恒为 fieldScan 的 base64，不被展示覆盖

// 下拉与 Auto 探测（STRING 默认 Auto）
const bytesFormat = ref<ViewBytesFormat>('auto')
const pendingAutoDetect = ref(false) // KEY_REFRESH 置位，开跑时领到局部变量
const detectedView = ref<DetectedViewFormat>('utf8')
const detectedGzip = ref(false) // Auto 剥过一层 Gzip → 只读，标签为 Gzip · 内层
const detectedInnerWire = ref('') // 剥壳后的 base64；无壳为空串
const detectedCustomName = ref('') // Auto 试解命中的自定义编码名；下拉仍为 Auto
const customProbePending = ref(false) // 自定义编码识别中：编辑区先留空，只显示 loading
const customProbeName = ref('') // 当前正在试的编码名
const customProbeApplied = ref(false) // 已用试解 stdout 展示，避免再跑一遍 decode
let customProbeGen = 0 // 换键 / 手动切编码时递增，丢弃过期试解
const effectiveViewFormat = computed<ViewBytesFormat>(() => {
  if (bytesFormat.value !== 'auto') return bytesFormat.value
  if (detectedCustomName.value) return customFormatValue(detectedCustomName.value)
  return detectedView.value
})
// 非 STRING 始终可切（JSON 视图缩进 / 同步字段面板初始值）；STRING 仅 utf8·strjson·vector32
const prettyEnabled = computed(() => {
  if (!stringType.value) return true
  const fmt = effectiveViewFormat.value
  return fmt === 'utf8' || fmt === 'strjson' || fmt === 'vector32'
})
const gzipReadonly = computed(
  () => bytesFormat.value === 'auto' && stringType.value && detectedGzip.value,
)
const detectedViewText = computed(() => {
  if (bytesFormat.value !== 'auto' || !stringType.value) return ''
  // 识别中只在编辑区 loading，编码框旁不显示
  if (customProbePending.value) return ''
  if (detectedCustomName.value)
    return detectedCustomLabel(detectedCustomName.value, detectedGzip.value)
  return detectedViewLabel(detectedView.value, detectedGzip.value)
})
const formatOptions = computed(() => {
  // Auto / string-only 项仅 STRING 可用；顺序由 VIEW_FORMAT_OPTIONS 固定
  const builtin = [
    { label: 'Auto', value: 'auto' as ViewBytesFormat, disabled: !stringType.value },
    ...VIEW_FORMAT_OPTIONS.map(item => ({
      ...item,
      disabled: isStringOnlyView(item.value) && !stringType.value,
    })),
  ]
  const custom = (window.meTauri.settings.customCodecs ?? []).map(f => ({
    label: f.name,
    value: customFormatValue(f.name),
    disabled: !stringType.value,
  }))
  return { builtin, custom }
})

function commitBytesFormat(next: ViewBytesFormat) {
  if (bytesFormat.value !== next) bytesFormat.value = next
}
function commitDetectedView(next: DetectedViewFormat) {
  if (detectedView.value !== next) detectedView.value = next
}
function commitDetectedAuto(next: DetectedViewAuto) {
  commitDetectedView(next.view)
  if (detectedGzip.value !== next.gzip) detectedGzip.value = next.gzip
  const inner = next.gzip ? next.wire : ''
  if (detectedInnerWire.value !== inner) detectedInnerWire.value = inner
}

// 展示层快照（STRING 编辑器 / 表格单元格共用）
const displayWire = ref('') // 权威 base64
const displayBytesFormat = ref<ViewBytesFormat>('utf8') // Auto 时=探测结果
const resolvedWireView = ref('') // custom 异步 decode 文本
const customCodecFailed = ref(false)
const customCodecVisible = ref(false)
/** Auto 剥壳后用内层展示；手动选编码仍看原始 wire */
const viewSourceWire = computed(() =>
  bytesFormat.value === 'auto' && detectedGzip.value ? detectedInnerWire.value : displayWire.value,
)

const viewDecodeFailed = computed(() => {
  if (!stringType.value) return false
  const fmt = displayBytesFormat.value
  if (fmt === 'utf8' || fmt === 'hex' || fmt === 'binary' || fmt === 'base64') return false
  const wire = viewSourceWire.value
  if (!wire) return false
  if (isCustomView(fmt)) return customCodecFailed.value
  return isViewDecodeError(meFormatViewValue(wire, fmt))
})

// 保存按钮 / 编辑器只读
const showSave = computed(
  () =>
    canEdit.value &&
    (stringType.value || jsonType.value) &&
    !(valueTruncated.value && !forceFullValue.value),
)
const editorReadOnly = computed(
  () =>
    !canEdit.value ||
    gzipReadonly.value ||
    customProbePending.value ||
    isReadonlyView(effectiveViewFormat.value) ||
    viewDecodeFailed.value ||
    (valueTruncated.value && !forceFullValue.value),
)
const saveDisabled = computed(
  () =>
    viewDecodeFailed.value ||
    !valueDirty.value ||
    gzipReadonly.value ||
    isReadonlyView(effectiveViewFormat.value) ||
    isSavingValue.value,
)
const saveTip = computed(() => {
  if (gzipReadonly.value) return t('util.gzipReadonly')
  if (isReadonlyView(effectiveViewFormat.value)) return readonlyViewTip(effectiveViewFormat.value)
  if (viewDecodeFailed.value) return t('util.saveDecodeFailed')
  if (!valueDirty.value) return t('util.saveNoChange')
  return ''
})

// 同步快照 / 切换编码 / custom 解码
function setCustomCodecError(message: string) {
  resolvedWireView.value = message
  customCodecFailed.value = true
}

function syncDisplaySnapshot() {
  // 展示以本次内置识别为准；自定义试解在其后异步补上
  detectedCustomName.value = ''
  customProbeApplied.value = false
  customProbePending.value = false
  customProbeName.value = ''
  const rv = redisValue.value
  if (!rv || rv.value === null || rv.value === undefined) {
    displayWire.value = ''
    if (bytesFormat.value === 'auto' && stringType.value) {
      commitDetectedAuto({ view: 'utf8', gzip: false, wire: '' })
      displayBytesFormat.value = 'utf8'
    } else if (stringType.value) {
      // STRING：下拉即展示格式（勿经 viewFmtForField，避免 JdkSerial 被降成 utf8）
      displayBytesFormat.value = bytesFormat.value
    } else {
      displayBytesFormat.value = viewFmtForField(bytesFormat.value)
    }
    return
  }
  if (streamType.value) {
    displayWire.value = JSON.stringify(rv.value)
    displayBytesFormat.value = bytesFormat.value
    return
  }

  const wire = String(rv.value)
  displayWire.value = wire

  if (bytesFormat.value === 'auto' && stringType.value) {
    const nextDetected = detectViewFormatAuto(wire, { truncated: valueTruncated.value })
    commitDetectedAuto(nextDetected)
    displayBytesFormat.value = nextDetected.view
    // 即将试自定义编码时先占住 loading，避免编辑器先画出 Hex
    armCustomProbe()
    return
  }

  // STRING 保持用户所选；非 STRING 键级仅基础视图
  displayBytesFormat.value = stringType.value
    ? bytesFormat.value
    : viewFmtForField(bytesFormat.value)
}

async function refreshResolvedWireView() {
  // 试解已经写入 stdout，不要再起一次进程
  if (customProbeApplied.value) return
  if (!stringType.value || !isCustomView(displayBytesFormat.value)) {
    resolvedWireView.value = ''
    customCodecFailed.value = false
    return
  }
  const wire = displayWire.value
  if (!wire) {
    resolvedWireView.value = ''
    customCodecFailed.value = false
    return
  }
  try {
    resolvedWireView.value = await meFormatViewValueAsync(wire, displayBytesFormat.value)
    customCodecFailed.value = false
  } catch (e) {
    setCustomCodecError(e instanceof Error ? e.message : String(e))
  }
}

// 切换编码：只重算展示，不请求 Redis
async function onBytesFormatChange() {
  customProbeGen++ // 丢掉进行中的试解，避免盖住这次手动选择
  if (!stringType.value && isStringOnlyView(bytesFormat.value)) {
    commitBytesFormat('utf8')
  }
  if (redisValue.value) redisValue.value.newValue = null // 丢弃未保存编辑，避免 dirty 错乱
  syncDisplaySnapshot()
  await refreshResolvedWireView()
  valueEditorRemountKey.value++
  void runCustomProbe()
}

watch(
  () => window.meTauri.settings.customCodecs,
  list => {
    if (isCustomView(bytesFormat.value)) {
      // 自定义编解码被删/改名：回退并重算展示
      const name = customFormatName(bytesFormat.value)
      if (!name || !list?.some(f => f.name === name)) {
        bytesFormat.value = stringType.value ? 'auto' : 'utf8'
        void onBytesFormatChange()
      }
      return
    }
    // 勾选变化：当前键若是 Hex，重新试解
    if (bytesFormat.value === 'auto' && stringType.value) void runCustomProbe()
  },
  { deep: true },
)

watch(stringType, isString => {
  if (!isString && isStringOnlyView(bytesFormat.value)) {
    commitBytesFormat('utf8')
  }
})

// 单元格 / JSON 视图解码（表格行 wire → 可读文本）
function stringWireDisplayText(wire: string): string {
  try {
    // 识别完成前不写入编辑器，避免 Hex 撑出滚动条、成功后又收回
    if (stringType.value && customProbePending.value) return ''
    if (stringType.value && isCustomView(displayBytesFormat.value)) {
      return resolvedWireView.value
    }
    return meFormatViewValue(wire, displayBytesFormat.value)
  } catch (e) {
    return e instanceof Error ? e.message : String(e)
  }
}

function formatTableCell(raw: unknown): string {
  return stringWireDisplayText(String(raw ?? ''))
}

function wireToUtf8JsonText(wire: unknown): string {
  if (wire == null) return ''
  return meFormatViewValue(String(wire), 'utf8')
}

function fieldScanValueForJsonView(type: string, value: unknown): unknown {
  if (value == null) return value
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
        key: String(row.key ?? ''),
        value: String(row.value ?? ''),
      }))
    case 'pathhash':
      // 路径列表只有路径；进入路径后与 Hash 相同
      if (pathhashPathList.value) {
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
// #endregion

// #region 编辑器内容（showValue）
// me-code 展示文本
const showValue = computed(() => {
  const rv = redisValue.value
  const obj = rv?.value
  if (obj === null || obj === undefined || !rv) return ''

  if (stringType.value) {
    const str = stringWireDisplayText(viewSourceWire.value)
    return isPretty.value ? meFormatDisplayValue(str, true) : str
  }

  // 集合类型：JSON 视图用 UTF-8，不直接 dump base64
  if (supportsTableView(rv.type)) {
    const display = fieldScanValueForJsonView(rv.type, obj)
    return JSON.stringify(display, null, isPretty.value ? 2 : undefined)
  }

  return JSON.stringify(obj, null, isPretty.value ? 2 : undefined)
})

function onCodeUpdate(newValue: string) {
  // 识别中编辑器是空的，回写不算用户修改，否则失败落到 Hex 时会误亮保存
  if (suppressCodeUpdate.value || customProbePending.value || !redisValue.value) return
  redisValue.value.newValue = newValue // 保存时 setValue 读回
}

// 未保存修改（''=主动清空；null=未编辑）
const valueDirty = computed(() => {
  const rv = redisValue.value
  if (!rv || rv.newValue === null) return false
  return rv.newValue !== showValue.value
})
// #endregion

// #region 表格数据与筛选
// 原始行
const dataList = computed(() => {
  const rv = redisValue.value
  if (rv === null || rv === undefined || rv.value === null || rv.value === undefined) return []

  const data: ValueTableRow[] = []
  fieldValueRows(rv.value).forEach(value => {
    // set 为裸字符串；其余类型已是对象
    if (setType.value) {
      data.push({ value })
    } else if (vectorsetType.value) {
      // VectorSet：{ name, vector, attrs } 对象
      const el = value as { name: string; vector: string; attrs: string }
      data.push({ value: el.name, vector: el.vector, attrs: el.attrs })
    } else {
      data.push(value as ValueTableRow)
    }
  })
  return data
})

/**
 * 字段表 wire→展示文本：随 dataList / 编码（及 formatTableCell 同源依赖）整表解一次，
 * 渲染 / 过滤 / 排序只查表，避免每格反复解码 MB 级值。Stream 的 value 是对象，不进此缓存。
 */
const fieldWireDisplayText = computed(() => {
  const map = new Map<string, string>()
  const put = (raw: unknown) => {
    if (raw == null || raw === '') return
    const wire = String(raw)
    if (map.has(wire)) return
    map.set(wire, formatTableCell(wire))
  }
  for (const row of dataList.value) {
    put(row.key)
    if (typeof row.value === 'string') put(row.value)
    if (typeof row.payload === 'string') put(row.payload)
  }
  return map
})

function wireDisplay(raw: unknown): string {
  const wire = String(raw ?? '')
  if (!wire) return ''
  return fieldWireDisplayText.value.get(wire) ?? formatTableCell(wire)
}

// List/Stream：关键词本地包含过滤（TimeSeries 无本地过滤框，靠时间/数值区间）
const filterDataList = computed(() => {
  const key = fieldKeyword.value.toLowerCase()
  return dataList.value.filter(row => {
    if (!key) return true
    if (timeseriesType.value) return true
    if ((wireDisplay(row.key).toLowerCase() ?? '').indexOf(key) > -1) return true
    if ((row.id?.toLowerCase() ?? '').indexOf(key) > -1) return true
    const cell = streamType.value ? JSON.stringify(row.value) : wireDisplay(row.value)
    if (cell.toLowerCase().indexOf(key) > -1) return true
    if ((row.score?.toString() ?? '').indexOf(key) > -1) return true
    if ((row.count?.toString() ?? '').indexOf(key) > -1) return true
    if ((row.payload ? wireDisplay(row.payload).toLowerCase() : '').indexOf(key) > -1) return true
    if (String(row.index ?? '').indexOf(key) > -1) return true
    return false
  })
})

// Hash/Set/ZSet：本地 Redis glob（未 Enter 时不依赖服务端 MATCH）
const filterFieldPattern = computed(() =>
  buildLocalFilterPattern(fieldKeyword.value, fieldExact.value, fieldMatch.value),
)
const filterFieldMatch = computed(() => compileRedisGlobFilter(filterFieldPattern.value))
const filterFieldList = computed(() => {
  const matchFn = filterFieldMatch.value
  if (!matchFn) return dataList.value
  // Vector Set：按元素名（row.value）本地过滤（向量浮点无检索意义；相似度走 VSIM）
  if (vectorsetType.value) {
    return dataList.value.filter(
      row => row.value != null && row.value !== '' && matchFn(wireDisplay(row.value)),
    )
  }
  return dataList.value.filter(row => {
    if (row.key != null && row.key !== '') {
      if (matchFn(wireDisplay(row.key))) return true
    }
    if (row.value != null && row.value !== '') {
      if (matchFn(wireDisplay(row.value))) return true
    }
    if (row.score != null && matchFn(String(row.score))) {
      return true
    }
    return false
  })
})

const tableDisplayList = computed(() => {
  // Trie 前缀已由服务端过滤，不再做本地包含匹配
  if (trieType.value) return dataList.value
  if (pathhashPathList.value) return dataList.value
  if (
    hashType.value ||
    pathhashInPath.value ||
    setType.value ||
    zsetType.value ||
    vectorsetType.value
  ) {
    return filterFieldList.value
  }
  return filterDataList.value
})

// 默认排序列（List / TopK 不设，保持 fieldScan 返回顺序）
const tableDefaultSort = computed(
  (): { prop: string; order: 'ascending' | 'descending' } | undefined => {
    switch (redisValue.value?.type) {
      case 'hash':
      case 'pathhash':
        return { prop: 'key', order: 'ascending' }
      case 'zset':
        return { prop: 'score', order: 'ascending' }
      case 'set':
      case 'vectorset':
        return { prop: 'value', order: 'ascending' }
      default:
        return undefined
    }
  },
)
// #endregion

// #region TTL
// 过期时刻钉死为唯一数据源；展示/写回用计算属性从墙上时钟推导，不再每秒改 rv.ttl
const expireAtMs = ref<number | null>(null)
const {
  now,
  pause: pauseTtlClock,
  resume: resumeTtlClock,
} = useNow({ scheduler: update => useIntervalFn(update, 1000), controls: true })

function applyTtl(seconds: number) {
  const rv = redisValue.value
  if (!rv) return
  rv.ttl = seconds
  expireAtMs.value = seconds > 0 ? meTtlToAt(seconds).getTime() : null
}

const ttlRemain = computed(() => {
  const exp = expireAtMs.value
  if (exp == null) return redisValue.value?.ttl ?? -1
  return meTtlFromAt(exp, now.value.getTime())
})

watch(
  expireAtMs,
  exp => {
    if (exp != null && meTtlFromAt(exp) > 0) resumeTtlClock()
    else pauseTtlClock()
  },
  { immediate: true },
)
watch(ttlRemain, n => {
  if (expireAtMs.value != null && n <= 0) pauseTtlClock()
})

const ttlSetRef = useTemplateRef('ttlSetRef')
function updateTTL() {
  if (!canEdit.value || ttlExpired.value) return
  if (!redisValue.value) return
  const at = expireAtMs.value != null ? new Date(expireAtMs.value) : undefined
  ttlSetRef.value?.open({ ttl: ttlRemain.value, at })
}
const ttlExpired = computed(() => {
  const n = ttlRemain.value
  return n !== -1 && n <= 0
})
const ttlDisplayText = computed(() => {
  if (!redisValue.value) return ''
  const n = ttlRemain.value
  if (n === -1) return t('redisValue.ttlForever')
  if (n <= 0) return '00:00:00'
  return meHumanSeconds(n)
})
const ttlIconHint = computed(() => {
  if (!redisValue.value) return ''
  return formatTtlExpireTooltip(ttlRemain.value, expireAtMs.value)
})
// #endregion

// #region 键刷新（fieldScan）
// 工具栏入口：暂停 / 继续 / 重扫
function pauseFieldScan() {
  scanCancelled.value = true
  scanPaused.value = true
}
function onFieldScanAction() {
  if (loading.value) pauseFieldScan()
  else if (scanPaused.value) {
    scanPaused.value = false
    void refreshKey(false, true, scanLoadAll.value, false)
  }
}
function restartFieldScan() {
  return refreshKey(false, false, false, true) // 保留 keyword，可中断进行中的扫描
}
async function onFieldSearch() {
  await restartFieldScan()
}
function onTrieFuzzyChange() {
  // 换键 resetParam 会改回默认值，这时不要再扫一遍
  if (paramResetting || !trieType.value) return
  void restartFieldScan()
}
function onTrieMaxChange() {
  if (paramResetting || !trieType.value) return
  void restartFieldScan()
}
const showTrieTruncated = computed(() => {
  if (!trieType.value) return false
  const max = trieMax.value || TRIE_DEFAULT_MAX
  return dataList.value.length >= max
})
function manualRefreshKey() {
  prepareManualKeyRefresh()
  return restartFieldScan()
}

// 参数与辅助
let paramResetting = false
function resetParam() {
  paramResetting = true
  fieldKeyword.value = ''
  fieldExact.value = false
  listIndexMin.value = ''
  listIndexMax.value = ''
  listDescAsc.value = true
  streamDescAsc.value = false
  tsDescAsc.value = false
  zsetScoreMin.value = ''
  zsetScoreMax.value = ''
  trieFuzzy.value = false
  trieMax.value = TRIE_DEFAULT_MAX
  pathhashSelected.value = null
  vectorsetSample.value = true
  tsMin.value = ''
  tsMax.value = ''
  tsMinValue.value = ''
  tsMaxValue.value = ''
  paramResetting = false
}
function fieldScanIncludeMeta(): boolean {
  return cursor.value == null // 续扫跳过 TYPE/TTL/MEMORY 等
}
function buildFieldScanParam() {
  const type = redisValue.value?.type
  const serverScan = supportsFieldServerScan(type)
  const includeMeta = fieldScanIncludeMeta()
  return {
    key: share.redisKey!,
    count: meTauri.settings.fieldScanCount ?? 20,
    cursor: cursor.value,
    match:
      pathhashPathList.value && !fieldExact.value
        ? fieldKeyword.value
        : serverScan
          ? fieldMatch.value
          : '*',
    exact: serverScan ? fieldExact.value : false,
    meta: {
      ...meta.value,
      pathhashPath: pathhashSelected.value,
      listMinIndex: parseListIndexInput(listIndexMin.value),
      listMaxIndex: parseListIndexInput(listIndexMax.value),
      // 方向/模式恒送：首扫时键类型未定，不送则后端默认生效；前后端默认已对齐（Stream 降序、List 升序、TS 降序）
      listDesc: !listDescAsc.value,
      streamDesc: !streamDescAsc.value,
      vectorsetSample: vectorsetSample.value,
      zsetMinScore: zsetScoreMin.value.trim() || null,
      zsetMaxScore: zsetScoreMax.value.trim() || null,
      tsMin: normalizeTsRangeBound(tsMin.value) || null,
      tsMax: normalizeTsRangeBound(tsMax.value) || null,
      tsMinValue: tsMinValue.value.trim() || null,
      tsMaxValue: tsMaxValue.value.trim() || null,
      tsDesc: !tsDescAsc.value,
      // 首扫时键类型未定，Trie 参数也恒送；非 Trie 后端忽略。前缀原样发送，不能走 buildScanPattern
      triePrefix: fieldKeyword.value,
      trieFuzzy: trieFuzzy.value,
      trieMax: trieMax.value,
      valueByteLimit: VALUE_BYTE_LIMIT.value,
      valuePreviewBytes: VALUE_PREVIEW_BYTES.value,
      forceFullValue: forceFullValue.value,
    },
    bytesFormat: IPC_WIRE_FORMAT, // IPC 恒 base64
    includeMeta,
    keyType: includeMeta ? null : (type ?? null),
    includeFieldTtl: scanHashFieldTtl.value,
  }
}

function toggleHashFieldTtl() {
  scanHashFieldTtl.value = !scanHashFieldTtl.value
  void restartFieldScan()
}

// VectorSet 浏览模式切换：重置游标重扫（采样无分页，范围查询从头遍历）
function onVectorsetBrowseChange() {
  void restartFieldScan()
}

// STRING 截断预览
function dismissValueTruncated() {
  valueTruncatedDismissed.value = true
}
function prepareManualKeyRefresh() {
  valueTruncatedDismissed.value = false // 手动刷新重新展示大值提示
}
async function loadFullValue() {
  if (loading.value || fullValueLoading.value) return
  forceFullValue.value = true
  fullValueLoading.value = true
  try {
    await refreshKey(false)
  } finally {
    fullValueLoading.value = false
  }
}

/** 默认文件名取键名最后一段 + .txt，过滤各系统非法字符 */
function downloadFileName(keyName: string): string {
  const seg = keyName.split(':').filter(Boolean).pop() ?? keyName
  return `${seg.replace(/[\\/:*?"<>|]/g, '_').trim() || 'value'}.txt`
}

/** 与后端 ValueDownloadEvent 一致；后台线程 emit，命令立即返回 */
interface ValueDownloadProgressPayload {
  id: string
  percent: number
  finished: boolean
  error?: string
}

// 下载到本地：先选路径（取消则不拉数据），再交后端 STRLEN+分块 GETRANGE 直写盘，不占前端内存
async function downloadValue() {
  if (!share.conn || !share.redisKey || valueDownloading.value) return
  // 不限定扩展名时不传 filters：macOS 保存面板会把 `*` 过滤器追加成 `name.txt.*`
  const path = await save({ defaultPath: downloadFileName(share.redisKey.key) })
  if (!path) return
  const connId = share.conn.id
  valueDownloading.value = true
  valueDownloadPercent.value = 0
  let resolveDone!: () => void
  let rejectDone!: (reason: Error) => void
  const waitFinished = new Promise<void>((resolve, reject) => {
    resolveDone = resolve
    rejectDone = reject
  })
  // 只在本次下载期间监听进度，结束后立即卸载；事件名为后端 EVENT_VALUE_DOWNLOAD 的 "value-download"
  const unlisten = await listen<ValueDownloadProgressPayload>('value-download', e => {
    const p = e.payload
    if (p.id !== connId) return
    valueDownloadPercent.value = p.percent
    if (!p.finished) return
    if (p.error) rejectDone(new Error(p.error))
    else resolveDone()
  })
  try {
    await meCommands.valueDownload(connId, { key: share.redisKey, file: path })
    await waitFinished
    meOk(t('redisValue.valueTruncatedDownloadOk'))
  } catch (e) {
    // 线程内失败经 rejectDone；invoke 失败为 string 且已由 meCommands 弹窗
    if (e instanceof Error && e.message) meErr(formatSpectaErrorForUser(e.message))
  } finally {
    unlisten()
    valueDownloading.value = false
  }
}

// 内置识别落到 Hex 后，按列表顺序试勾选的自定义编码。成功的 stdout 直接当展示。
function customProbeWire(): string {
  if (detectedGzip.value) return detectedInnerWire.value
  return displayWire.value
}

function stopCustomProbe() {
  customProbePending.value = false
  customProbeName.value = ''
}

/** 内置结果是 Hex、且有勾了 Auto 的自定义编码时才试。 */
function canCustomProbe(): boolean {
  return (
    !valueDirty.value &&
    bytesFormat.value === 'auto' &&
    stringType.value &&
    detectedView.value === 'hex' &&
    !valueTruncated.value &&
    !!customProbeWire() &&
    autoCustomCodecs(window.meTauri.settings.customCodecs).length > 0
  )
}

/** 满足试解条件时先占住 loading，编辑器保持空白。 */
function armCustomProbe() {
  const codecs = autoCustomCodecs(window.meTauri.settings.customCodecs)
  if (!canCustomProbe()) {
    stopCustomProbe()
    return
  }
  customProbeName.value = codecs[0]?.name ?? ''
  customProbePending.value = true
}

async function runCustomProbe() {
  const gen = ++customProbeGen
  // 正在编辑、或不是 STRING 的 Auto：不试，也不改当前展示
  if (valueDirty.value || bytesFormat.value !== 'auto' || !stringType.value) {
    if (gen === customProbeGen) stopCustomProbe()
    return
  }
  const wasCustom = isCustomView(displayBytesFormat.value)
  detectedCustomName.value = ''
  customProbeApplied.value = false
  displayBytesFormat.value = detectedView.value
  resolvedWireView.value = ''
  customCodecFailed.value = false
  if (wasCustom) valueEditorRemountKey.value++

  const codecs = autoCustomCodecs(window.meTauri.settings.customCodecs)
  const wire = customProbeWire()
  if (!canCustomProbe()) {
    if (gen === customProbeGen) stopCustomProbe()
    return
  }

  // 编辑区保持空白，成功后再写入解码文本；失败则回到 Hex
  customProbeName.value = codecs[0]?.name ?? ''
  customProbePending.value = true
  try {
    const hit = await probeAutoCustomCodecs(wire, codecs, undefined, codec => {
      if (gen === customProbeGen) customProbeName.value = codec.name
    })
    if (gen !== customProbeGen) return
    if (bytesFormat.value !== 'auto' || !stringType.value || valueTruncated.value) return
    if (detectedView.value !== 'hex' || customProbeWire() !== wire || !hit) return
    if (redisValue.value) redisValue.value.newValue = null
    detectedCustomName.value = hit.name
    displayBytesFormat.value = customFormatValue(hit.name)
    resolvedWireView.value = hit.text
    customCodecFailed.value = false
    customProbeApplied.value = true
    suppressCodeUpdate.value = true
    valueEditorRemountKey.value++
    void nextTick(() => {
      suppressCodeUpdate.value = false
    })
  } finally {
    if (gen === customProbeGen) stopCustomProbe()
  }
}

// 单次拉取 / 自动续扫 / 收尾
async function finalizeAfterFieldScan(reset: boolean, replaceData?: FieldScanResult) {
  if (replaceData) {
    commitFieldScanReplace(replaceData, reset)
  } else if (reset) {
    // 换键路径若中途已 commit，这里再校正一次；失败清空时仍落到 json
    applyDefaultViewType()
  }
  // 清空未保存编辑；fieldScan 结果即当前权威内容
  if (redisValue.value) {
    redisValue.value.newValue = null
  }
  suppressCodeUpdate.value = false

  // 键类型可能在 scan 后才确定，nextTick 等 computed 更新后再校正编码下拉
  await nextTick(() => {
    if (jsonType.value) {
      commitBytesFormat('utf8')
    } else if (!stringType.value && isStringOnlyView(bytesFormat.value)) {
      commitBytesFormat('utf8')
    }
  })
  // displayWire / displayBytesFormat 与 resolvedWireView 对齐，供 me-code 渲染
  syncDisplaySnapshot()
  await refreshResolvedWireView()
  // 强制 me-code remount：未保存时 modelValue 字符串可能不变，子组件 watch 不触发
  valueEditorRemountKey.value++
  loading.value = false
  void runCustomProbe()
}

async function fieldScanCore(
  useCursor: boolean,
): Promise<{ count: number; replaceData?: FieldScanResult }> {
  let param = buildFieldScanParam()
  // MATCH 空串与 * 后端等价（都不加 MATCH），快照前归一，避免首扫/续扫误判为条件变化
  const pageKey = JSON.stringify([param.match === '' ? '*' : param.match, param.exact, param.meta])
  if (useCursor && pageKey !== cursorScanKey) {
    // 游标是旧条件（换向/改区间/改 MATCH 前的残留）产生的：续扫会并入旧方向的页，降级整键重扫
    useCursor = false
    param = { ...param, cursor: null, includeMeta: true, keyType: null }
  }
  const includeMeta = param.includeMeta === true // 仅首扫/降级重扫带 meta；续扫页 length/ttl/size 为 null，不能覆盖已有值
  // 首屏带 MEMORY USAGE。写回列表缓存，编辑后的新大小盖掉列表里的旧值。
  const writeMemory = captureKeyMemoryWrite(share.conn?.id, share.conn?.db, share.redisKey)
  const data = await meCommands.fieldScan(share.conn!.id, param)
  if (includeMeta) writeMemory(data.size)
  cursor.value = data.cursor
  cursorScanKey = pageKey
  scanBatchCount.value++

  if (useCursor) {
    const prev = redisValue.value
    if (prev && mergeFieldScanPage(prev, data, includeMeta)) {
      return { count: fieldValueRows(data.value).length }
    }
  }
  return { count: fieldValueRows(data.value).length, replaceData: data }
}

async function fieldScanAuto(fetchedCount = 0): Promise<void> {
  if (!cursor.value || cursor.value.finished) return
  if (scanCancelled.value) return
  if (fetchedCount >= FIELD_SCAN_FETCH_COUNT.value) return

  const { count } = await fieldScanCore(true)
  await fieldScanAuto(fetchedCount + count)
}

async function fieldScanAll(): Promise<void> {
  if (!cursor.value || cursor.value.finished) return
  if (scanCancelled.value) return

  await fieldScanCore(true)
  await fieldScanAll()
}

// 主入口：reset=换键清空 keyword；restart=保留 keyword 并中断扫描（值面板无 F5）
async function refreshKey(
  reset: boolean = true,
  useCursor: boolean = false,
  loadAll: boolean = false,
  restart: boolean = false,
) {
  if (!share.conn || !share.redisKey) return

  // 换键：立刻停掉「仍要加载全部」转圈（提示条不收起，等新结果自然替换）
  if (reset) fullValueLoading.value = false

  if (loading.value) {
    if (!restart) return
    scanCancelled.value = true
    scanPaused.value = false
    while (loading.value) {
      await sleep(20)
    }
  }
  // 换键 / 整键重拉：丢掉上一键还没回来的自定义试解
  if (!useCursor) customProbeGen++

  // 等上一轮结束后再领取，避免被上一轮 finally 清掉后漏探测
  let detectThisLoad = !useCursor && pendingAutoDetect.value
  if (detectThisLoad) pendingAutoDetect.value = false

  fieldSetInit()
  suppressCodeUpdate.value = true
  scanLoadAll.value = loadAll

  if (reset) {
    resetParam()
    forceFullValue.value = false
    valueTruncatedDismissed.value = false
  }
  if (!useCursor) cursor.value = null

  loading.value = true
  scanCancelled.value = false
  if (!useCursor) scanPaused.value = false

  // 换键：已知非 STRING 则键级展示默认 utf8（不再为探测单独拉一包）
  if (detectThisLoad && share.conn && share.redisKey) {
    const knownType = await resolveKeyType(share.conn.id, share.conn.db, share.redisKey)
    if (knownType && knownType !== 'STRING') {
      commitBytesFormat('utf8')
      detectThisLoad = false
    }
  }

  try {
    if (!useCursor) scanBatchCount.value = 0

    const first = await fieldScanCore(useCursor)
    if (first.replaceData) {
      commitFieldScanReplace(first.replaceData, reset)
    }

    let scanType = redisValue.value?.type
    // 换键：STRING → Auto；其它 → utf8 展示（wire 已是 base64，无需重拉）
    if (detectThisLoad) {
      const nextFormat: ViewBytesFormat = scanType === 'string' ? 'auto' : 'utf8'
      commitBytesFormat(nextFormat)
      scanType = redisValue.value?.type
    } else if (
      !useCursor &&
      scanType &&
      scanType !== 'string' &&
      isStringOnlyView(bytesFormat.value)
    ) {
      commitBytesFormat('utf8')
    }

    if (loadAll) {
      await fieldScanAll()
    } else if (shouldFieldScanAuto(scanType, fieldExact.value)) {
      await fieldScanAuto(first.count)
    }

    showMore.value = !cursor.value?.finished
    const rvDone = redisValue.value
    if (rvDone) applyTtl(rvDone.ttl)
  } catch (e) {
    // 整键刷新且键已不存在：清掉过期快照；续扫失败保留已加载页；其它错误也保留旧值
    if (!useCursor && isAppErrorCode(e, 'key_not_found')) {
      clearValueAfterKeyGone()
    }
    throw e
  } finally {
    if (!stringType.value && isStringOnlyView(bytesFormat.value)) {
      commitBytesFormat('utf8')
    }
    await finalizeAfterFieldScan(reset)
    if (cursor.value?.finished) scanPaused.value = false
  }
}

function clearValueAfterKeyGone() {
  // 键已删除/过期，清空详情
  redisValue.value = null
  cursor.value = null
  showMore.value = false
  expireAtMs.value = null
}

// 自动刷新：仅当前组件状态，不持久化；配置入口为底栏刷新图标 hover 菜单
const autoRefresh = ref(false)
const autoRefreshInterval = ref(5) // 秒，1~10
let autoRefreshTimer: ReturnType<typeof setInterval> | null = null
watch(
  [autoRefresh, autoRefreshInterval],
  ([on]) => {
    if (autoRefreshTimer) clearInterval(autoRefreshTimer)
    autoRefreshTimer = null
    if (on) {
      autoRefreshTimer = setInterval(() => {
        // 查询中跳过，避免请求堆叠
        if (loading.value) return
        void restartFieldScan()
      }, autoRefreshInterval.value * 1000)
    }
  },
  { immediate: true },
)
// #endregion

// #region 字段行操作
// 新增 / 编辑面板状态
const fieldAddRef = useTemplateRef('fieldAddRef')
const fieldSetRef = useTemplateRef('fieldSetRef')
const fieldSetIndex = ref(-1)
const fieldSetReadonly = ref(false)
const fieldEditIndex = ref(-1) // list/array：Redis 下标；hash：配合 fieldEditKey
const fieldEditKey = ref('')
const fieldSetRow = ref<ValueTableRow | null>(null) // 排序/筛选后 index 会变，行对象另存

function onFieldAddSuccess() {
  // 路径内新增后留在当前路径；FieldAdd 会把键对象传给 success，不能直接当 reset
  void refreshKey(!pathhashInPath.value)
}

function fieldAdd() {
  const rv = redisValue.value
  if (!rv || !canEdit.value) return
  // TimeSeries / TDigest：数值明文不走 wire。TimeSeries 默认时间戳 *
  const isTs = rv.type === 'timeseries'
  const plainNumber = isTs || rv.type === 'tdigest'
  fieldAddRef.value?.open({
    mode: 'field',
    type: rv.type,
    valFmt: plainNumber ? 'utf8' : IPC_WIRE_FORMAT,
    viewValFmt: plainNumber ? 'utf8' : viewFmtForField(bytesFormat.value),
    key: { ...share.redisKey! },
    vectorDim: rv.vectorDim,
    ...(isTs
      ? { fieldValueList: [{ fieldKey: '*', fieldValue: '0', fieldScore: 0, fieldTtl: -1 }] }
      : {}),
    ...(rv.type === 'pathhash'
      ? {
          pathhashPath: pathhashSelected.value != null ? wireDisplay(pathhashSelected.value) : '',
          pathhashPathWire: pathhashSelected.value ?? '',
        }
      : {}),
  })
}

function enterPathhashPath(path: string) {
  pathhashSelected.value = path
  fieldKeyword.value = ''
  fieldExact.value = false
  void restartFieldScan()
}
function leavePathhashPath() {
  pathhashSelected.value = null
  fieldKeyword.value = ''
  fieldExact.value = false
  void restartFieldScan()
}
async function queryPathhashPrefixes() {
  const conn = share.conn
  const key = share.redisKey
  if (!conn || !key) return
  pathhashPrefixesLoading.value = true
  try {
    const display = pathhashPrefixesQuery.value
    const keepWire =
      pathhashPrefixesQueryWire.value !== '' && display === pathhashPrefixesDisplay0.value
    const query = keepWire
      ? pathhashPrefixesQueryWire.value
      : meViewToWire(display, displayBytesFormat.value)
    pathhashPrefixesRows.value = await meCommands.pathhashPrefixes(conn.id, {
      key,
      query,
      valFmt: IPC_WIRE_FORMAT,
    })
    pathhashPrefixesQueried.value = true
  } catch (e) {
    meErr(e instanceof Error ? e.message : String(e))
  } finally {
    pathhashPrefixesLoading.value = false
  }
}
function openPathhashPrefixes() {
  if (pathhashSelected.value != null) {
    pathhashPrefixesQueryWire.value = pathhashSelected.value
    pathhashPrefixesQuery.value = wireDisplay(pathhashSelected.value)
  } else {
    pathhashPrefixesQueryWire.value = ''
    pathhashPrefixesQuery.value = fieldKeyword.value
  }
  pathhashPrefixesDisplay0.value = pathhashPrefixesQuery.value
  pathhashPrefixesRows.value = []
  pathhashPrefixesQueried.value = false
  pathhashPrefixesVisible.value = true
  // 空路径的展示和 wire 都是空串，进入路径后仍要立刻查祖先
  if (pathhashSelected.value != null || pathhashPrefixesQuery.value) {
    void queryPathhashPrefixes()
  }
}
function enterPathhashPrefix(path: string) {
  pathhashPrefixesVisible.value = false
  enterPathhashPath(path)
}
async function deletePathhashSubpaths(row: ValueTableRow) {
  const conn = share.conn
  const key = share.redisKey
  if (!conn || !key) return
  const path = String(row.key ?? '')
  const n = await meCommands.pathhashPathCount(conn.id, {
    key,
    query: path,
    valFmt: IPC_WIRE_FORMAT,
  })
  await meConfirm(t('redisValue.pathhashDeleteSubpathsConfirm', { n }), () => fieldDel(row, true))
}

function fieldSetInit() {
  fieldSetIndex.value = -1
  fieldSetReadonly.value = false
  fieldEditIndex.value = -1
  fieldEditKey.value = ''
  fieldSetRow.value = null
  fieldSetRef.value?.close()
}

function prepareFieldRowContext(row: ValueTableRow) {
  // VectorSet 元素名在 row.value（与 Set 一致）；TimeSeries timestamp 在 row.key
  fieldEditKey.value = vectorsetType.value ? String(row.value ?? '') : row.key || ''
  fieldEditIndex.value = -1
  if (listType.value || arrayType.value) {
    fieldEditIndex.value = listRowRedisIndex(row)
  }
}

// 展示与参数
function formatFieldTtl(ttl: number | undefined, expireAtMs?: number | null): string {
  return formatFieldTtlCell(ttl, expireAtMs)
}
function fieldRowDisplayValue(row: ValueTableRow): string {
  if (streamType.value) return JSON.stringify(row.value)
  // TimeSeries value 为数值明文，不做 base64 wire 解码
  if (timeseriesType.value) return String(row.value ?? '')
  return wireDisplay(row.value)
}
function compareFieldRowValue(a: ValueTableRow, b: ValueTableRow): number {
  return fieldRowDisplayValue(a).localeCompare(fieldRowDisplayValue(b), undefined, {
    numeric: true,
    sensitivity: 'base',
  })
}

// MeTable 列描述：按类型动态出列，展示与导出文本单一来源
const valueColumns = computed<MeColumn<ValueTableRow>[]>(() => {
  const cols: MeColumn<ValueTableRow>[] = [
    { key: 'seq', title: '#', width: 50, align: 'center', index: true },
  ]
  if (streamType.value) {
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
  if (hashType.value || timeseriesType.value || pathhashType.value) {
    cols.push({
      key: 'key',
      prop: 'key',
      title: timeseriesType.value
        ? t('redisValue.timestamp')
        : pathhashPathList.value
          ? t('fieldAdd.pathhashPath')
          : t('redisValue.key'),
      // TimeSeries 宽度对齐 Stream ID；Hash 为弹性列
      ...(timeseriesType.value ? { width: 350 } : { minWidth: 180 }),
      formatter: row => {
        const key = row.key
        if (pathhashPathList.value && !key) return t('redisValue.pathhashEmptyPath')
        if (!timeseriesType.value) return wireDisplay(key)
        const ts = String(key ?? '')
        const date = tsTimestampToDate(ts)
        return date ? `${ts} ${date}` : ts
      },
    })
  }
  if (listType.value || arrayType.value) {
    cols.push({ key: 'index', prop: 'index', title: t('redisValue.index'), width: 100 })
  }
  if (!pathhashPathList.value)
    cols.push({
      key: 'value',
      prop: 'value',
      title:
        vectorsetType.value || topkType.value
          ? t('redisValue.element')
          : trieType.value
            ? t('redisValue.trieTerm')
            : t('redisValue.value'),
      minWidth: 180,
      sortMethod: compareFieldRowValue,
      formatter: row => fieldRowDisplayValue(row),
    })
  // VectorSet：元素 → 向量 → 属性（与编辑/新增一致）
  if (vectorsetType.value) {
    cols.push({ key: 'vector', prop: 'vector', title: t('fieldSet.vector'), minWidth: 180 })
    cols.push({ key: 'attrs', prop: 'attrs', title: t('fieldSet.attrs'), minWidth: 180 })
  }
  if (zsetType.value) {
    cols.push({ key: 'score', prop: 'score', title: t('redisValue.score'), width: 140 })
  }
  if (topkType.value) {
    cols.push({ key: 'count', prop: 'count', title: t('redisValue.topkCount'), width: 160 })
  }
  if (trieType.value) {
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
  if (showHashFieldTtlOption.value && scanHashFieldTtl.value) {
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
})
function buildFieldGetParam(row?: ValueTableRow): RedisFieldGet_Deserialize | null {
  const rv = redisValue.value
  const rk = share.redisKey
  if (!rv || !rk) return null
  return {
    key: rk,
    fieldIndex: fieldEditIndex.value,
    fieldKey: fieldEditKey.value,
    fieldValue: zsetType.value && row ? String(row.value ?? '') : '',
    valFmt: IPC_WIRE_FORMAT,
    includeFieldTtl: hashType.value ? scanHashFieldTtl.value : null,
    pathhashPath: pathhashInPath.value ? pathhashSelected.value : null,
  }
}

// 打开面板 / 行点击
async function openFieldPanel(row: ValueTableRow, index: number, readonly: boolean) {
  const rv = redisValue.value
  if (!rv) return
  if (pathhashPathList.value) {
    enterPathhashPath(String(row.key ?? ''))
    return
  }
  fieldSetIndex.value = index
  fieldSetReadonly.value = readonly
  fieldSetRow.value = row
  prepareFieldRowContext(row)

  // VectorSet：扫描已含向量+属性，直接从 row 取，零 RTT
  let vectorValue = ''
  let vectorAttrs: string | undefined
  if (vectorsetType.value) {
    vectorValue = String(row.vector ?? '')
    vectorAttrs = row.attrs || undefined
  }

  const rowValWire = streamType.value
    ? meViewToWire(JSON.stringify(row.value ?? {}), 'utf8')
    : vectorsetType.value
      ? vectorValue
      : String(row.value ?? '') // TimeSeries 等明文也走此支
  const tsOrKey = timeseriesType.value ? String(row.key ?? '') : row.key || ''
  const params = {
    fieldKey: vectorsetType.value
      ? String(row.value ?? '')
      : trieType.value
        ? row.payload
          ? wireDisplay(row.payload)
          : ''
        : tsOrKey,
    fieldScore: (topkType.value ? row.count : row.score) || 0,
    fieldTtl: row.ttl ?? -1,
    fieldExpireAt:
      row.expireAtMs != null && (row.ttl ?? 0) > 0 ? new Date(row.expireAtMs) : undefined,
    srcFieldValue: rowValWire,
    wireFieldKey: vectorsetType.value ? String(row.value ?? '') : tsOrKey,
    pathhashPath: pathhashInPath.value ? pathhashSelected.value : null,
    keyWireFmt: timeseriesType.value ? ('utf8' as const) : IPC_WIRE_FORMAT,
    type: rv.type,
    key: share.redisKey!,
    fieldIndex: -1,
    streamId: row.id || '',
    readonly,
    vectorDim: rv.vectorDim,
    srcFieldAttrs: vectorAttrs,
  }
  if (listType.value || arrayType.value) {
    params.fieldIndex = fieldEditIndex.value
  }
  fieldSetRef.value?.open(params)
}

function rowClassName(row: unknown, rowIndex: number): string {
  return fieldSetIndex.value === rowIndex ? 'field-set-row' : ''
}

function rowDblClick(row: ValueTableRow, rowIndex: number, event: MouseEvent) {
  if ((event.target as HTMLElement)?.closest('.field-row-actions')) return
  openFieldPanel(row, rowIndex, !canEditRow.value)
}

function rowClick(row: ValueTableRow, rowIndex: number) {
  // PathHash 路径列表：单击进入该路径
  if (pathhashPathList.value) {
    enterPathhashPath(String(row.key ?? ''))
    return
  }
  if (fieldSetIndex.value === -1) return
  openFieldPanel(row, rowIndex, fieldSetReadonly.value)
}

function onFieldPanelOutsideClick(e: MouseEvent) {
  // 面板打开时：点行切换内容；点面板外空白/表头关闭
  if (fieldSetIndex.value === -1) return
  const el = e.target as HTMLElement | null
  if (!el) return
  if (el.closest('.field-set')) return
  if (el.closest('.el-table-v2__row')) return
  fieldSetInit()
}

// field_get 写回 / 单行刷新
function applyFieldGetResult(rv: FieldScanViewState, data: RedisFieldValue, row: ValueTableRow) {
  if (hashType.value || pathhashInPath.value) {
    const rows = fieldValueRows(rv.value) as ValueTableRow[]
    const idx = rows.findIndex(r => r.key === (row.key || fieldEditKey.value))
    if (idx >= 0) {
      const next: ValueTableRow = {
        key: data.fieldKey,
        value: data.fieldValue,
        ttl: hashType.value && scanHashFieldTtl.value ? data.fieldTtl : (rows[idx].ttl ?? row.ttl),
      }
      if (hashType.value && scanHashFieldTtl.value) pinFieldExpireAt(next)
      else next.expireAtMs = rows[idx].expireAtMs ?? row.expireAtMs
      rows[idx] = next
    }
  } else if (listType.value || arrayType.value) {
    const rows = fieldValueRows(rv.value) as ValueTableRow[]
    const redisIndex = fieldEditIndex.value >= 0 ? fieldEditIndex.value : listRowRedisIndex(row)
    const idx = rows.findIndex(r => r.index === redisIndex)
    if (idx >= 0) {
      rows[idx] = { index: rows[idx].index, value: data.fieldValue }
    }
  } else if (zsetType.value) {
    const rows = fieldValueRows(rv.value) as ValueTableRow[]
    const idx = rows.findIndex(r => r.value === row.value)
    if (idx >= 0) {
      rows[idx] = { value: data.fieldValue, score: data.fieldScore ?? row.score }
    }
  } else if (vectorsetType.value) {
    // 原始行结构为 { name, vector, attrs }（dataList 才映射成 value），按 name 匹配并写回
    const rows = fieldValueRows(rv.value) as ValueTableRow[]
    const idx = rows.findIndex(r => r.name === (row.value || fieldEditKey.value))
    if (idx >= 0) {
      rows[idx] = {
        ...rows[idx],
        name: data.fieldKey,
        vector: data.fieldValue,
        attrs: data.fieldAttrs ?? '',
      }
    }
  }
}

async function refreshFieldRow(row: ValueTableRow) {
  // 单行 field_get；不支持或失败回退 refreshKey
  const rv = redisValue.value
  const conn = share.conn
  if (!rv || !conn || !share.redisKey) return
  prepareFieldRowContext(row)

  if (supportsFieldRowRefresh(rv.type)) {
    const param = buildFieldGetParam(row)
    if (!param) return
    try {
      const data = await meCommandsQuiet.fieldGet(conn.id, param)
      applyFieldGetResult(rv, data, row)
      meOk(t('redisValue.refreshFieldRowOk'))
      return
    } catch {
      // 回退整表刷新
    }
  }
  await refreshKey(false)
}

// 行菜单：复制 / 命令 / ZSet 排名
function buildFieldAsCommandParam(row: ValueTableRow): RedisFieldAsCommand_Deserialize | null {
  const rv = redisValue.value
  const rk = share.redisKey
  if (!rv || !rk) return null
  const param: RedisFieldAsCommand_Deserialize = {
    key: rk,
    fieldKey: vectorsetType.value
      ? String(row.value ?? '')
      : timeseriesType.value
        ? String(row.key ?? '')
        : row.key || '',
    fieldValue: vectorsetType.value
      ? ''
      : timeseriesType.value
        ? String(row.value ?? '')
        : String(row.value ?? ''),
    streamId: row.id || '',
    fieldIndex: -1,
    valFmt: timeseriesType.value ? 'utf8' : IPC_WIRE_FORMAT,
    pathhashPath: pathhashInPath.value ? pathhashSelected.value : null,
  }
  if (listType.value || arrayType.value) {
    param.fieldIndex = listRowRedisIndex(row)
  }
  if (streamType.value) {
    param.fieldValue = ''
  }
  return param
}
async function copyFieldAsCommand(row: ValueTableRow) {
  const conn = share.conn
  const param = buildFieldAsCommandParam(row)
  if (!conn || !param) return
  const text = await meCommands.getFieldAsCommand(conn.id, param)
  if (!text.trim()) {
    meWarn(t('redisValue.copyCommandEmpty'))
    return
  }
  meCopy(text, t('redisValue.copyCommandOk'))
}

function onFieldRowMoreCommand(command: string, row: ValueTableRow) {
  if (command === 'deleteElement') {
    void meConfirm(t('redisValue.deleteConfirm'), () => fieldDel(row))
  } else if (command === 'refreshRow') {
    void refreshFieldRow(row)
  } else if (command === 'copyKey') {
    meCopy(timeseriesType.value ? String(row.key ?? '') : wireDisplay(row.key ?? ''))
  } else if (command === 'pathhashSubpaths') {
    void deletePathhashSubpaths(row)
  } else if (command === 'copyValue') {
    meCopy(fieldRowDisplayValue(row))
  } else if (command === 'copyAttrs') {
    meCopy(String(row.attrs ?? ''))
  } else if (command === 'copyVector') {
    meCopy(String(row.vector ?? ''))
  } else if (command === 'copyIndex') {
    meCopy(String(row.index ?? ''))
  } else if (command === 'copyStreamId') {
    meCopy(String(row.id ?? ''))
  } else if (command === 'copyScore') {
    meCopy(String(row.score ?? ''))
  } else if (command === 'copyPayload') {
    meCopy(row.payload ? wireDisplay(row.payload) : '')
  } else if (command === 'copyCount') {
    meCopy(String(row.count ?? ''))
  } else if (command === 'copyAsCommand') {
    void copyFieldAsCommand(row)
  } else if (command === 'showZsetRank') {
    showZsetRank(row)
  }
}

function onFieldSetRefreshed(data: RedisFieldValue) {
  const rv = redisValue.value
  const row = fieldSetRow.value
  if (!rv || !row) return
  applyFieldGetResult(rv, data, row)
}

function onFieldTtlSaved(ttl: number) {
  // 只改过期：刷表格行，不关面板、不回写编辑器（避免冲掉未保存的值）
  const rv = redisValue.value
  const row = fieldSetRow.value
  if (!rv || !row || !hashType.value) return
  const rows = fieldValueRows(rv.value) as ValueTableRow[]
  const idx = rows.findIndex(r => r.key === (row.key || fieldEditKey.value))
  if (idx < 0) return
  const next: ValueTableRow = { ...rows[idx], ttl }
  if (scanHashFieldTtl.value) pinFieldExpireAt(next)
  else next.expireAtMs = null
  rows[idx] = next
  fieldSetRow.value = next
}

// 字段保存成功 / 删除
async function onFieldSetSuccess() {
  // 优先 field_get 刷单行；不支持或失败回退整表
  const rv = redisValue.value
  if (!rv || !share.redisKey || !supportsFieldRowRefresh(rv.type)) {
    await refreshKey(false)
    fieldSetInit()
    return
  }

  const param = buildFieldGetParam()
  if (!param) {
    await refreshKey(false)
    fieldSetInit()
    return
  }
  try {
    const data = await meCommandsQuiet.fieldGet(share.conn!.id, param)
    const row = fieldSetRow.value
    if (row) applyFieldGetResult(rv, data, row)
    fieldSetInit()
  } catch {
    await refreshKey(false)
    fieldSetInit()
  }
}

async function fieldDel(row: ValueTableRow, withSubpaths = false) {
  const rv = redisValue.value
  if (!rv) return
  const param: RedisFieldDel_Deserialize = {
    fieldKey: vectorsetType.value
      ? String(row.value ?? '')
      : timeseriesType.value
        ? String(row.key ?? '')
        : row.key || '',
    fieldValue: vectorsetType.value ? '' : String(row.value ?? ''),
    key: share.redisKey!,
    streamId: row.id || '',
    fieldIndex: -1,
    valFmt: timeseriesType.value ? 'utf8' : IPC_WIRE_FORMAT,
    pathhashPath: pathhashInPath.value ? pathhashSelected.value : null,
    pathhashWithSubpaths: withSubpaths,
  }
  if (listType.value || arrayType.value) {
    param.fieldIndex = listRowRedisIndex(row)
  }
  if (streamType.value) {
    param.fieldValue = ''
  }

  await meCommands.fieldDel(share.conn!.id, param)
  meOk(t('deleteOk'))
  // PathHash 删掉最后一条路径后键会消失
  if (pathhashType.value) {
    if (
      pathhashPathList.value &&
      ((rv.length ?? 0) <= 1 || withSubpaths) &&
      share.conn &&
      share.redisKey
    ) {
      await refreshKey(false, false, false, true)
      return
    } else if (pathhashInPath.value) {
      await refreshKey(false, false, false, true)
      if (!redisValue.value) return
      // length 仍是路径条数。无过滤且当前路径已空，说明最后字段删掉后路径也没了
      if (!fieldKeyword.value && dataList.value.length === 0) {
        leavePathhashPath()
      }
      return
    } else {
      await refreshKey(false, false, false, true)
      return
    }
  }
  // Trie 删掉最后一条后键会消失；再 fieldScan 会弹 key_not_found，直接按键删除收尾
  if (trieType.value) {
    if ((rv.length ?? 0) <= 1 && share.conn && share.redisKey) {
      const id = share.conn.id
      const rk = share.redisKey
      invalidateKeyType(id, rk)
      invalidateKeyMemory(id, rk)
      invalidateKeyTtl(id, rk)
      bus.emit(KEY_DELETE, rk)
      return
    }
    await refreshKey(false, false, false, true)
    return
  }
  // 不整表刷新：保留扫描参数、本地过滤和表格排序，只摘掉这一行
  dropDeletedFieldRow(row)
}

function dropDeletedFieldRow(row: ValueTableRow) {
  const rv = redisValue.value
  if (!rv || !Array.isArray(rv.value)) return
  if (!removeScannedFieldRow(rv.value, rv.type, row)) return
  if (rv.length > 0) rv.length -= 1
  fieldSetInit()
}
// #endregion

// #region 顶栏键操作（收藏 / 删除 / 更多）
// 键名 / 定位 / 集群 slot
const showKey = computed(() => share.redisKey?.key ?? '')
function locateKeyInTree(): void {
  const rk = share.redisKey
  if (!rk) return
  connUi.scrollKeyToTree(rk)
}
async function showSlot() {
  const data = await meCommands.keySlot(share.conn!.id, share.redisKey!)
  meOk(String(data), true, t('redisValue.slotTitle'))
}
async function showLocation() {
  const data = await meCommands.keyNode(share.conn!.id, share.redisKey!)
  const msg = data.map(item => item.node + ' | ' + item.flags.toUpperCase()).join('<br>')
  meOk(msg, true, t('redisValue.locationTitle'), { dangerouslyUseHTMLString: true })
}

// 删除 / 重命名 / 复制
function deleteKey(_payload?: RedisKey_Deserialize) {
  redisValue.value = null
  expireAtMs.value = null
}
function delKey() {
  meDeleteKey(share.conn!.id, share.redisKey!)
}
const keyRenameRef = useTemplateRef<InstanceType<typeof KeyRename>>('keyRenameRef')
function renameKey() {
  if (!share.redisKey) return
  keyRenameRef.value?.open({ redisKey: share.redisKey })
}
function duplicateKey() {
  if (!share.redisKey) return
  connUi.openKeyCopy(share.redisKey)
}
const copyAsCommandLoading = ref(false)
async function copyAsCommand() {
  const conn = share.conn
  const rk = share.redisKey
  if (!conn || !rk || copyAsCommandLoading.value) return
  copyAsCommandLoading.value = true
  try {
    const text = await meCommands.getKeyAsCommand(conn.id, rk)
    if (!text.trim()) {
      meWarn(t('redisValue.copyCommandEmpty'))
      return
    }
    meCopy(text, t('redisValue.copyCommandOk'))
  } finally {
    copyAsCommandLoading.value = false
  }
}
async function onFooterRefreshKey() {
  await manualRefreshKey()
  meOk(t('redisValue.refreshKeyOk'))
}

// 收藏（与 KeyTree 右键一致）
const favorites = useFavorites()
const isCurrentKeyFavorited = computed(() => {
  const conn = share.conn
  const rk = share.redisKey
  if (!conn || !rk) return false
  return isFavorited(favorites.value, conn.id, conn.db, rk)
})
function toggleFavorite() {
  const conn = share.conn
  const rk = share.redisKey
  if (!conn || !rk) return
  if (isCurrentKeyFavorited.value) {
    favorites.value = removeFavorite(favorites.value, conn.id, conn.db, rk)
    meOk(t('keyTree.unfavoriteOk'))
  } else {
    favorites.value = addFavorite(favorites.value, conn.id, conn.db, rk)
    meOk(t('keyTree.favoriteOk'))
  }
}

// 更多菜单 / 快捷键 / 命令文档
const tableInfoRef = useTemplateRef<InstanceType<typeof TableInfo>>('tableInfoRef')
const tableTsChartRef = useTemplateRef<InstanceType<typeof TableTsChart>>('tableTsChartRef')
const valueShortcutRef = useTemplateRef('valueShortcutRef')
const commandHelpRef = useTemplateRef<InstanceType<typeof CommandHelp>>('commandHelpRef')
function openTsChart() {
  tableTsChartRef.value?.open(tableDisplayList.value as ValueTableRow[])
}
function showZsetRank(row: ValueTableRow) {
  tableInfoRef.value?.open('zrank', { member: String(row.value ?? '') })
}
function openKeyShortDialog() {
  valueShortcutRef.value?.open()
}
function openCommandHelp() {
  const type = redisValue.value?.type
  const group = type ? KEY_TYPE_TO_GROUP[type] : ''
  commandHelpRef.value?.open({ group })
}

// 搜索页新建索引。只带当前已加载的 Hash 字段，或 JSON 顶层字段，类型按这个键的值猜测。
const canCreateIndex = computed(
  () =>
    canEdit.value &&
    share.capabilities.redisSearchSupported &&
    !isConnMinimalMode(share.conn) &&
    (hashType.value || jsonType.value),
)

function loadedIndexFields(): IndexDraftField[] {
  if (hashType.value) {
    return dataList.value.flatMap(row => {
      try {
        const name = meFormatViewValue(String(row.key ?? ''), 'utf8').trim()
        if (!name) return []
        let value = ''
        try {
          value = meFormatViewValue(String(row.value ?? ''), 'utf8')
        } catch {
          // 值解不出来就不当数字或标签，草稿里写成 TEXT
        }
        return [{ name, value }]
      } catch {
        return []
      }
    })
  }
  const doc = redisValue.value?.value
  if (!doc || typeof doc !== 'object' || Array.isArray(doc)) return []
  return Object.entries(doc as Record<string, unknown>).map(([name, value]) => ({ name, value }))
}

function openCreateIndex(): void {
  const key = share.redisKey?.key ?? ''
  const keyType = jsonType.value ? 'JSON' : 'HASH'
  requestSearchCreate(indexCreateDraft(keyType, key, loadedIndexFields()))
  share.tabName = 'search'
}
async function onKeyMoreCommand(command: string) {
  if (command === 'refreshKey') {
    await onFooterRefreshKey()
  } else if (command === 'copyKey') {
    meCopy(showKey.value)
  } else if (command === 'copyValue') {
    meCopy(showValue.value)
  } else if (command === 'copyAsCommand') {
    void copyAsCommand()
  } else if (command === 'renameKey') {
    renameKey()
  } else if (command === 'duplicateKey') {
    duplicateKey()
  } else if (command === 'objectInfo') {
    tableInfoRef.value?.open('object')
  } else if (command === 'showSlot') {
    void showSlot()
  } else if (command === 'showLocation') {
    void showLocation()
  } else if (command === 'createIndex') {
    openCreateIndex()
  } else if (command === 'commandHelp') {
    openCommandHelp()
  } else if (command === 'keyShort') {
    openKeyShortDialog()
  }
}
// #endregion

// #region 保存整键（STRING / JSON）
async function setValue() {
  const rv = redisValue.value
  if (!rv || rv.newValue === null || isSavingValue.value) return
  if (gzipReadonly.value || isReadonlyView(effectiveViewFormat.value)) return
  let value = rv.newValue

  isSavingValue.value = true
  await nextTick() // 先亮保存钮 loading，再同步编码
  try {
    try {
      if (jsonType.value) {
        if (value === '') {
          meErr(t('fieldAdd.jsonValidator'))
          return
        }
        value = meJsonNormal(value)
      } else if (stringType.value && needsJsonNormalize(effectiveViewFormat.value)) {
        value = value === '' ? '' : meJsonNormal(value)
      }
      if (stringType.value && isCustomView(effectiveViewFormat.value)) {
        value = await meViewToWireAsync(value, effectiveViewFormat.value)
      } else if (stringType.value) {
        value = meViewToWire(value, effectiveViewFormat.value)
      }
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e)
      if (stringType.value && isCustomView(effectiveViewFormat.value)) {
        setCustomCodecError(msg)
        rv.newValue = null
        valueEditorRemountKey.value++
        return
      }
      meErr(msg)
      return
    }

    await meCommands.set(share.conn!.id, {
      key: share.redisKey!,
      value,
      ttl: expireAtMs.value == null ? rv.ttl : ttlRemain.value > 0 ? ttlRemain.value : -1,
      keyType: rv.type,
      inputFormat: jsonType.value ? 'utf8' : IPC_WIRE_FORMAT, // JSON=utf8；STRING=base64 wire
    })
    // SET 会重写过期，列表上的 TTL 缓存不能留着旧的到期时刻
    invalidateKeyTtl(share.conn!.id, share.redisKey!)
    meOk(t('saveOk'))
    await refreshKey()
  } finally {
    isSavingValue.value = false
  }
}
// #endregion

// #region 类型扩展弹窗入口
// POP / 类型专属 INFO（下拉直接显示原命令名）
async function runFieldPop(mode: string) {
  const conn = share.conn
  const key = share.redisKey
  if (!conn || !key || !canEdit.value) return
  const data = await meCommands.fieldPop(conn.id, { key, mode, valFmt: IPC_WIRE_FORMAT })
  // IPC 为 base64；toast 按键级展示格式解码（ZSet 形如 `wire (score: n)`）
  const view = viewFmtForField(bytesFormat.value)
  const scoreSuffix = data.match(/^(.*) \(score: (.+)\)$/s)
  const tip = scoreSuffix
    ? `${meFormatViewValue(scoreSuffix[1]!, view)} (score: ${scoreSuffix[2]})`
    : meFormatViewValue(data, view)
  meOk(tip)
  await restartFieldScan()
}
function openSketchInfo() {
  tableInfoRef.value?.open('keyinfo', { command: keyInfoCommand.value })
}
function onPopCommand(command: string) {
  // ARINFO / VINFO / TS.INFO / TOPK.INFO / BF.INFO / CF.INFO / CMS.INFO / TDIGEST.INFO 等只读扩展；sketch 主区按钮也走这里
  if (command === 'KEYINFO') {
    openSketchInfo()
    return
  }
  if (command === 'TSCHART') {
    openTsChart()
    return
  }
  const confirmMap: Record<string, string> = {
    LPOP: 'redisValue.listLpopConfirm',
    RPOP: 'redisValue.listRpopConfirm',
    SPOP: 'redisValue.setPopConfirm',
    ZPOPMIN: 'redisValue.zpopMinConfirm',
    ZPOPMAX: 'redisValue.zpopMaxConfirm',
  }
  meConfirm(t(confirmMap[command]), () => runFieldPop(command))
}

// Hash / Stream / ZSet / Array 弹窗
const tableGroupRef = useTemplateRef('tableGroupRef')
function showGroups() {
  tableGroupRef.value?.open()
}
const hashKeysRef = useTemplateRef('hashKeysRef')
function showAllHashKeys() {
  hashKeysRef.value?.open(IPC_WIRE_FORMAT, 'keys', displayBytesFormat.value)
}
function showAllHashValues() {
  hashKeysRef.value?.open(IPC_WIRE_FORMAT, 'values', displayBytesFormat.value)
}
const zsetRangeRef = useTemplateRef('zsetRangeRef')
function showZsetRange() {
  zsetRangeRef.value?.open(IPC_WIRE_FORMAT, displayBytesFormat.value)
}
const arLastItemsRef = useTemplateRef('arLastItemsRef')
function showArLastItems() {
  arLastItemsRef.value?.open(IPC_WIRE_FORMAT, displayBytesFormat.value)
}
const vSimRef = useTemplateRef<InstanceType<typeof TableVSim>>('vSimRef')
function showVSimWithElement(elementDisplay: string) {
  vSimRef.value?.open(displayBytesFormat.value, { elementDisplay })
}
// #endregion

// #region 底栏信息文案
// 内存 / 长度 / 已扫描条数（与底栏同一行展示）
const textMemory = computed(() => {
  const rv = redisValue.value
  if (!rv) return ''
  let sz = rv.size
  let estimated = false
  // 无 MEMORY USAGE 时 String 按键名+值长度粗估
  if (sz <= 0 && stringType.value) {
    const key = share.redisKey?.key ?? ''
    sz = estimateStringMemory(key, rv.length)
    estimated = true
  }
  if (sz <= 0) return ''
  const label = estimated ? t('redisValue.textMemoryEstimate') : t('redisValue.textMemory')
  return label + meHumanSize(sz)
})
const textLength = computed(() => {
  // String=字节长度；集合/Array=总数（Array 的 ARLEN 单独一项，用竖线分隔）
  const rv = redisValue.value
  if (!rv || jsonType.value) return ''
  // 表格视图的总数改由 MeTable footer「共 已加载 / 总数 条」展示，底栏不重复
  if (viewType.value === 'table') return ''
  // json 视图部分加载提示条已含总数与已加载，底栏不重复
  if (showPartialLoadedAlert.value) return ''
  if (stringType.value) {
    return t('redisValue.textLength') + rv.length
  }
  // CMS 的 length 是 INFO count，总计数不是元素个数
  if (cmsType.value) return t('redisValue.cmsTotalCount') + rv.length
  // TDigest 的 length 是 Observations
  if (tdigestType.value) return t('redisValue.tdigestObservations') + rv.length
  // 路径内 length 仍是整键路径条数，JSON 底栏不把它当成当前路径的字段总数
  if (pathhashInPath.value) return ''
  // 键还在就显示总数，含 0。Hash/Set 等删空后键会消失；TopK / TimeSeries / Bloom 可以空着还在
  return t('redisValue.totalCount') + rv.length
})
/** Array：ARLEN，与「总数」分开展示，中间用 el-divider */
const textArLen = computed(() => {
  const rv = redisValue.value
  if (!rv || !arrayType.value || rv.logicalLength == null) return ''
  return t('redisValue.arLen') + rv.logicalLength
})
/** Vector Set：VDIM，与 VCARD 总数分开展示 */
const textVectorDim = computed(() => {
  const rv = redisValue.value
  if (!rv || !vectorsetType.value || rv.vectorDim == null) return ''
  return t('redisValue.vectorDim') + rv.vectorDim
})
/** TopK：最多保留的元素数 */
const textTopkK = computed(() => {
  const rv = redisValue.value
  if (!rv || !topkType.value || rv.topkK == null) return ''
  return t('redisValue.topkK') + rv.topkK
})
/** 已加载字段数：底栏「已扫描」、json 视图部分加载提示共用 */
const fieldLoadedCount = computed(() => {
  const rv = redisValue.value
  return rv ? fieldValueRows(rv.value).length : 0
})
/** 字段表 footer 总数文案：总数 / 已加载 / 筛选 集中一处，按差异逐段展示（无服务端总数时不覆盖，走 MeTable 默认） */
const fieldFooterTotalText = computed(() => {
  const loaded = fieldLoadedCount.value
  const filtered = tableDisplayList.value.length
  // 路径内 length 仍是整键路径条数，不能当成当前路径的字段总数
  if (pathhashInPath.value) {
    if (loaded <= 0) return undefined
    const segs = [t('redisValue.loadedSeg', { loaded })]
    if (filtered !== loaded) segs.push(t('redisValue.filteredSeg', { filtered }))
    return segs.join(t('redisValue.totalSep'))
  }
  const total = redisValue.value?.length ?? 0
  if (total <= 0) return undefined
  const segs = [t('meTable.total', { total })]
  if (loaded !== total) segs.push(t('redisValue.loadedSeg', { loaded }))
  if (filtered !== loaded) segs.push(t('redisValue.filteredSeg', { filtered }))
  return segs.join(t('redisValue.totalSep'))
})
/** json 视图部分加载提示：JSON 只含已加载字段，需解释并给加载入口（与表格 footer 的加载按钮互补） */
const showPartialLoadedAlert = computed(() => showMore.value && viewType.value === 'json')
const textEntries = computed(() => {
  const rv = redisValue.value
  if (!rv || jsonType.value || stringType.value || !showValueTools.value) return ''
  // 表格视图的 已加载/筛选 已集中到 MeTable footer 总数文案，底栏不重复
  if (viewType.value === 'table') return ''
  // json 视图部分加载提示条已含总数与已加载，底栏不重复
  if (showPartialLoadedAlert.value) return ''
  // json 模式无法筛选，已扫描仅显示加载数量
  return t('redisValue.textEntries') + fieldLoadedCount.value
})
// #endregion

// #region 生命周期
// KEY_REFRESH=选中键加载值；与 KeyMain F5 刷新键列表无关
const onKeyRefreshBus = () => {
  pendingAutoDetect.value = true // 换键待探测展示格式；wire 恒 base64
  void refreshKey(true, false, false, true) // restart：连点不同键不丢后一次
}

onMounted(() => {
  bus.on(KEY_REFRESH, onKeyRefreshBus)
  bus.on(KEY_DELETE, deleteKey)
})

onUnmounted(() => {
  bus.off(KEY_REFRESH, onKeyRefreshBus)
  bus.off(KEY_DELETE, deleteKey)
  expireAtMs.value = null
  if (autoRefreshTimer) clearInterval(autoRefreshTimer)
})
// #endregion
</script>

<template>
  <!-- 扫描进度由搜索框内的进度环展示，避免 loading 遮罩拦截暂停/继续操作 -->
  <div class="redis-value">
    <template v-if="share.redisKey && redisValue">
      <!-- 顶栏 -->
      <div class="value-header">
        <div class="value-header-main">
          <el-input type="text" v-model="showKey" readonly class="value-header-input">
            <template #prepend>
              <me-icon
                icon="me-icon-location"
                class="suffix-ttl icon-btn"
                icon-left
                :name="toRedisRawType(redisValue.type)"
                :info="t('redisValue.locateKeyHint')"
                placement="top"
                @click.stop="locateKeyInTree" />
            </template>
            <template #suffix>
              <span class="ttl-suffix-separator">|</span>
              <el-tooltip
                :content="ttlIconHint"
                placement="top"
                raw-content
                :show-after="300"
                :disabled="!ttlIconHint">
                <span
                  class="suffix-ttl"
                  :class="{ 'icon-btn': !ttlExpired, 'is-expired': ttlExpired }"
                  @click.stop="updateTTL">
                  <me-icon icon="el-icon-timer" icon-left :name="ttlDisplayText" />
                </span>
              </el-tooltip>
            </template>
          </el-input>
        </div>

        <div class="value-header-actions">
          <me-icon
            :icon="isCurrentKeyFavorited ? 'el-icon-star-filled' : 'el-icon-star'"
            :class="['icon-btn', { 'is-favorited': isCurrentKeyFavorited }]"
            :name="isCurrentKeyFavorited ? t('keyTree.unfavoriteKey') : t('keyTree.favoriteKey')"
            hint
            placement="top"
            @click="toggleFavorite" />
          <me-icon
            v-if="canEdit"
            icon="el-icon-delete"
            class="icon-btn"
            :name="t('redisValue.deleteKey')"
            hint
            placement="top"
            @click="delKey" />
          <el-dropdown placement="bottom-end" @command="onKeyMoreCommand">
            <me-icon icon="el-icon-more-filled" class="icon-btn" />
            <template #dropdown>
              <el-dropdown-menu>
                <el-dropdown-item command="refreshKey">
                  <me-icon icon="el-icon-refresh-right" :name="t('redisValue.refreshKey')" />
                </el-dropdown-item>
                <el-dropdown-item command="copyKey">
                  <me-icon icon="el-icon-document-copy" :name="t('keyTree.copyKey')" />
                </el-dropdown-item>
                <el-dropdown-item v-if="showValueTools" command="copyValue">
                  <me-icon icon="el-icon-document-copy" :name="t('redisValue.copyValue')" />
                </el-dropdown-item>
                <el-dropdown-item
                  v-if="canCopyAsCommand"
                  command="copyAsCommand"
                  :disabled="copyAsCommandLoading">
                  <me-icon icon="me-icon-copy-command" :name="t('redisValue.copyAsCommand')" />
                </el-dropdown-item>
                <el-dropdown-item v-if="canEdit" command="renameKey">
                  <me-icon icon="el-icon-edit" :name="t('redisValue.renameKey')" />
                </el-dropdown-item>
                <el-dropdown-item v-if="canEdit" command="duplicateKey">
                  <me-icon icon="el-icon-copy-document" :name="t('redisValue.duplicateKey')" />
                </el-dropdown-item>
                <el-dropdown-item v-if="canCreateIndex" command="createIndex">
                  <me-icon icon="el-icon-circle-plus" :name="t('redisSearch.create')" />
                </el-dropdown-item>
                <el-dropdown-item v-if="share.conn?.cluster" command="showSlot" divided>
                  <me-icon icon="me-icon-slot" :name="t('redisValue.slotTitle')" />
                </el-dropdown-item>
                <el-dropdown-item v-if="share.conn?.cluster" command="showLocation">
                  <me-icon icon="el-icon-location" :name="t('redisValue.locationTitle')" />
                </el-dropdown-item>
                <el-dropdown-item command="objectInfo" divided>
                  <me-icon icon="el-icon-info-filled" :name="t('redisValue.objectInfo')" />
                </el-dropdown-item>
                <el-dropdown-item command="commandHelp">
                  <me-icon icon="el-icon-reading" :name="t('redisValue.commandHelp')" />
                </el-dropdown-item>
                <el-dropdown-item command="keyShort">
                  <me-icon icon="me-icon-keyshort" :name="t('redisValue.keyShortHint')" />
                </el-dropdown-item>
              </el-dropdown-menu>
            </template>
          </el-dropdown>
        </div>
      </div>

      <!-- 主区 -->
      <div class="value-main">
        <el-alert
          v-if="showValueTruncatedAlert"
          type="warning"
          :title="t('redisValue.valueTruncatedTitle')"
          show-icon
          :closable="false"
          class="value-truncated-alert">
          <p class="value-truncated-desc">
            {{
              t('redisValue.valueTruncatedDesc', {
                size: meHumanSize(redisValue?.length ?? 0),
                limit: meHumanSize(VALUE_BYTE_LIMIT),
                preview: VALUE_PREVIEW_BYTES,
              })
            }}
          </p>
          <div class="value-truncated-actions">
            <el-button
              size="small"
              :disabled="loading || valueDownloading"
              @click="dismissValueTruncated">
              {{ t('redisValue.valueTruncatedDismiss') }}
            </el-button>
            <el-button
              size="small"
              type="warning"
              plain
              :loading="fullValueLoading"
              :disabled="valueDownloading"
              @click="loadFullValue">
              {{ t('redisValue.valueTruncatedLoadAll') }}
            </el-button>
            <el-button
              size="small"
              plain
              :loading="valueDownloading"
              :disabled="loading"
              @click="downloadValue">
              {{ t('redisValue.valueTruncatedDownload') }}
            </el-button>
            <span v-if="valueDownloading" class="value-download-progress"
              >{{ valueDownloadPercent }}%</span
            >
          </div>
        </el-alert>
        <!-- 部分加载提示：JSON 只含已加载字段，说明并提供加载入口（与大值截断提示同模式） -->
        <el-alert
          v-if="showPartialLoadedAlert"
          type="warning"
          :title="
            pathhashInPath
              ? t('redisValue.loadedSeg', { loaded: fieldLoadedCount })
              : t('redisValue.partialLoadedTitle', {
                  loaded: fieldLoadedCount,
                  total: redisValue?.length ?? 0,
                })
          "
          show-icon
          :closable="false"
          class="value-truncated-alert">
          <div class="value-truncated-actions">
            <el-button size="small" :disabled="loading" @click="refreshKey(false, true, false)">
              {{ t('redisValue.loadMore') }}
            </el-button>
            <el-button
              size="small"
              type="warning"
              plain
              :disabled="loading"
              @click="refreshKey(false, true, true)">
              {{ t('redisValue.loadAll') }}
            </el-button>
          </div>
        </el-alert>
        <!-- 没有内容视图的类型：只认出类型，详情以后再做 -->
        <el-empty v-if="placeholderType" :description="t('redisValue.noValueView')" />

        <!-- Bloom / Cuckoo / CMS：按元素查询；INFO 点开弹框 -->
        <SketchDetail
          v-else-if="sketchType"
          :can-edit="canEdit"
          :info-command="keyInfoCommand"
          :sketch-type="redisValue?.type ?? ''"
          @insert="fieldAdd"
          @info="openSketchInfo"
          @changed="refreshKey" />

        <!-- TDigest：常用分位 + 按分位或数值查询；观测值列不出来 -->
        <TdigestDetail
          v-else-if="tdigestType"
          :can-edit="canEdit"
          :info-command="keyInfoCommand"
          :observations="redisValue?.length ?? 0"
          @insert="fieldAdd"
          @info="openSketchInfo"
          @changed="refreshKey" />

        <!-- json显示；auto 按内容特征推 json/yaml/markdown；识别中用半透明 loading 盖在 Hex 上 -->
        <me-code
          v-else-if="viewType === 'json'"
          mode="auto"
          :loading="customProbePending && stringType"
          :loading-text="t('customCodec.probing', { name: customProbeName })"
          :key="valueEditorRemountKey"
          :modelValue="showValue"
          @update:modelValue="onCodeUpdate"
          :read-only="editorReadOnly"
          :error="viewDecodeFailed" />

        <!-- 表格显示 -->
        <div class="me-flex value-table-pane" v-else @click="onFieldPanelOutsideClick">
          <el-alert
            v-if="showTrieTruncated"
            type="warning"
            :closable="false"
            :title="t('redisValue.trieTruncated')"
            style="margin-bottom: 8px" />
          <div class="me-flex table-toolbar">
            <!-- TimeSeries：去掉本地过滤，工具栏留给时间/数值区间 -->
            <el-input
              v-if="!timeseriesType"
              v-model="fieldKeyword"
              :placeholder="fieldScanInputPlaceholder"
              :readonly="loading"
              clearable
              class="field-scan-input"
              @keyup.enter="onFieldSearch"
              @clear="(trieType || pathhashType) && onFieldSearch()">
              <!-- 精确勾选在左侧，查询在右侧，与键区一致 -->
              <template v-if="showFieldExactCheckbox" #prefix>
                <el-tooltip
                  :content="fieldExactSearchTip"
                  placement="bottom"
                  raw-content
                  :show-after="1000">
                  <el-checkbox size="small" v-model="fieldExact" class="suffix-exact-checkbox" />
                </el-tooltip>
              </template>
              <template #suffix>
                <div class="keyword-suffix">
                  <me-scan-control
                    v-if="showScanControl"
                    :percentage="scanProgress"
                    :loading="loading"
                    :tip="scanToggleTip"
                    @click="onFieldScanAction" />
                  <me-icon
                    icon="me-icon-search"
                    class="suffix-icon-btn"
                    @click.stop="onFieldSearch" />
                </div>
              </template>
            </el-input>

            <div v-if="trieType" class="list-range-inputs">
              <el-checkbox v-model="trieFuzzy" @change="onTrieFuzzyChange">
                {{ t('redisValue.trieFuzzy') }}
              </el-checkbox>
              <el-input-number
                v-model="trieMax"
                :min="1"
                :precision="0"
                :controls="false"
                :placeholder="t('redisValue.trieMax')"
                style="width: 88px"
                @change="onTrieMaxChange"
                @keyup.enter="onTrieMaxChange" />
            </div>

            <div v-if="streamType" class="stream-range-inputs">
              <el-input
                @keyup.enter="restartFieldScan()"
                v-model.trim="meta.minId"
                placeholder="MinId"
                clearable />
              <span class="stream-range-sep">-</span>
              <el-input
                @keyup.enter="restartFieldScan()"
                v-model.trim="meta.maxId"
                placeholder="MaxId"
                clearable />
            </div>

            <div v-if="listType || arrayType" class="list-range-inputs">
              <el-input
                @keyup.enter="restartFieldScan()"
                v-model.trim="listIndexMin"
                :placeholder="t('redisValue.listIndexMin')"
                clearable />
              <span class="list-range-sep">-</span>
              <el-input
                @keyup.enter="restartFieldScan()"
                v-model.trim="listIndexMax"
                :placeholder="t('redisValue.listIndexMax')"
                clearable />
            </div>

            <div v-if="zsetType" class="list-range-inputs">
              <el-input
                @keyup.enter="restartFieldScan()"
                v-model.trim="zsetScoreMin"
                :placeholder="t('redisValue.zsetScoreMin')"
                clearable />
              <span class="list-range-sep">-</span>
              <el-input
                @keyup.enter="restartFieldScan()"
                v-model.trim="zsetScoreMax"
                :placeholder="t('redisValue.zsetScoreMax')"
                clearable />
            </div>

            <!-- TimeSeries：时间戳 + 数值区间常显（无本地过滤） -->
            <div v-if="timeseriesType" class="list-range-inputs">
              <el-input
                @keyup.enter="restartFieldScan()"
                v-model.trim="tsMin"
                :placeholder="t('redisValue.tsMin')"
                clearable />
              <span class="list-range-sep">~</span>
              <el-input
                @keyup.enter="restartFieldScan()"
                v-model.trim="tsMax"
                :placeholder="t('redisValue.tsMax')"
                clearable />
            </div>
            <div v-if="timeseriesType" class="list-range-inputs">
              <el-input
                @keyup.enter="restartFieldScan()"
                v-model.trim="tsMinValue"
                :placeholder="t('redisValue.tsMinValue')"
                clearable />
              <span class="list-range-sep">~</span>
              <el-input
                @keyup.enter="restartFieldScan()"
                v-model.trim="tsMaxValue"
                :placeholder="t('redisValue.tsMaxValue')"
                clearable />
            </div>

            <!-- PathHash：返回路径列表 / 当前路径。路径是字节串，不按分隔符拆成面包屑 -->
            <el-button v-if="pathhashInPath" @click="leavePathhashPath" style="margin-left: 10px">
              {{ t('redisValue.pathhashBack') }}
            </el-button>
            <el-text v-if="pathhashInPath" truncated style="margin-left: 8px; max-width: 240px">
              {{
                pathhashSelected ? wireDisplay(pathhashSelected) : t('redisValue.pathhashEmptyPath')
              }}
            </el-text>

            <!-- 右侧更多+插入行 -->
            <div class="table-toolbar-actions">
              <!-- PathHash 祖先查询：放右侧，避免随前缀框和当前路径宽度左右挪 -->
              <el-button
                v-if="pathhashType"
                style="margin-left: 10px"
                @click="openPathhashPrefixes">
                {{ t('redisValue.pathhashPrefixes') }}
              </el-button>
              <!-- VectorSet 浏览模式：随机采样 / 范围查询 -->
              <el-segmented
                v-if="vectorsetType"
                v-model="vectorsetSample"
                style="margin-left: 10px"
                :options="vectorsetBrowseOptions"
                @change="onVectorsetBrowseChange" />
              <me-button
                v-if="showHashFieldTtlOption"
                icon="el-icon-clock"
                :type="scanHashFieldTtl ? 'primary' : 'default'"
                style="margin-left: 10px"
                @click="toggleHashFieldTtl">
                HTTL
              </me-button>
              <el-button
                v-if="streamType"
                :icon="streamDescAsc ? 'el-icon-sort-up' : 'el-icon-sort-down'"
                @click="toggleStreamSortOrder"
                style="margin-left: 10px">
                {{ streamDescAsc ? t('redisValue.listSortAsc') : t('redisValue.listSortDesc') }}
              </el-button>
              <el-button
                v-if="timeseriesType"
                :icon="tsDescAsc ? 'el-icon-sort-up' : 'el-icon-sort-down'"
                @click="toggleTsSortOrder"
                style="margin-left: 10px">
                {{ tsDescAsc ? t('redisValue.listSortAsc') : t('redisValue.listSortDesc') }}
              </el-button>
              <el-button
                icon="el-icon-grid"
                @click="showGroups"
                style="margin-left: 10px"
                v-if="streamType">
                Groups
              </el-button>
              <el-button
                v-if="hashType"
                icon="el-icon-key"
                @click="showAllHashKeys"
                style="margin-left: 10px">
                {{ t('redisValue.allHashKeys') }}
              </el-button>
              <el-button
                v-if="hashType"
                icon="el-icon-document"
                @click="showAllHashValues"
                style="margin-left: 10px">
                {{ t('redisValue.allHashValues') }}
              </el-button>
              <el-button
                v-if="listType"
                :icon="listDescAsc ? 'el-icon-sort-up' : 'el-icon-sort-down'"
                @click="toggleListSortOrder"
                style="margin-left: 10px">
                {{ listDescAsc ? t('redisValue.listSortAsc') : t('redisValue.listSortDesc') }}
              </el-button>
              <me-button
                v-if="zsetType"
                icon="me-icon-rank"
                @click="showZsetRange"
                style="margin-left: 10px">
                {{ t('redisValue.zsetRange') }}
              </me-button>
              <me-button
                v-if="arrayType"
                icon="me-icon-rank"
                @click="showArLastItems"
                style="margin-left: 10px">
                {{ t('redisValue.arLastItems') }}
              </me-button>
              <el-dropdown
                v-if="((listType || setType || zsetType) && canEdit) || keyInfoCommand"
                placement="bottom-end"
                @command="onPopCommand"
                style="margin-left: 10px">
                <el-button icon="el-icon-arrow-down">
                  {{ t('redisValue.fieldCommands') }}
                </el-button>
                <template #dropdown>
                  <el-dropdown-menu>
                    <el-dropdown-item v-if="listType" command="LPOP">LPOP</el-dropdown-item>
                    <el-dropdown-item v-if="listType" command="RPOP">RPOP</el-dropdown-item>
                    <el-dropdown-item v-if="setType" command="SPOP">SPOP</el-dropdown-item>
                    <el-dropdown-item v-if="zsetType" command="ZPOPMIN">ZPOPMIN</el-dropdown-item>
                    <el-dropdown-item v-if="zsetType" command="ZPOPMAX">ZPOPMAX</el-dropdown-item>
                    <el-dropdown-item v-if="keyInfoCommand" command="KEYINFO">{{
                      keyInfoCommand
                    }}</el-dropdown-item>
                    <el-dropdown-item v-if="timeseriesType" command="TSCHART">{{
                      t('redisValue.tsChartTitle')
                    }}</el-dropdown-item>
                  </el-dropdown-menu>
                </template>
              </el-dropdown>
              <el-button
                v-if="canEdit"
                icon="el-icon-plus"
                style="margin-left: 10px"
                @click="fieldAdd">
                {{ t('redisValue.insertRow') }}
              </el-button>
            </div>
          </div>
          <div class="table-view">
            <!-- 类型或键变化时重建：滚动位置与排序回到初始 -->
            <!-- 溢出 tooltip 关闭：大值靠点行/双击进 FieldSet→me-code 查看（迁 MeTable 前即如此） -->
            <me-table
              :key="`${redisValue?.type ?? ''}\0${share.redisKey?.key ?? ''}`"
              :data="tableDisplayList"
              :columns="valueColumns"
              :default-sort="tableDefaultSort"
              :show-overflow-tooltip="false"
              export-name="value"
              :total-text="fieldFooterTotalText"
              :row-class="rowClassName"
              @row-click="rowClick"
              @row-dblclick="rowDblClick">
              <!-- 加载更多/加载全部：进表格 footer 右侧主动作区（紧邻导出菜单）；el-link 图标+文字，比按钮轻量 -->
              <template #footer>
                <template v-if="showMore">
                  <el-link
                    type="primary"
                    underline="never"
                    class="footer-load-link"
                    @click="refreshKey(false, true, false)">
                    <me-icon icon="me-icon-load-more" :name="t('redisValue.loadMore')" />
                  </el-link>
                  <el-link
                    type="primary"
                    underline="never"
                    class="footer-load-link"
                    @click="refreshKey(false, true, true)">
                    <me-icon icon="me-icon-load-all" :name="t('redisValue.loadAll')" />
                  </el-link>
                </template>
              </template>
              <!-- 序号：当前编辑行改显图标 -->
              <template #cell-seq="{ index }">
                <div class="index-cell">
                  <template v-if="fieldSetIndex !== index">{{ index + 1 }}</template>
                  <me-icon
                    v-else
                    :icon="fieldSetReadonly ? 'el-icon-view' : 'el-icon-edit'"
                    :style="{ color: share.color }"></me-icon>
                </div>
              </template>

              <!-- Stream ID：附带可读时间 -->
              <template #cell-id="{ row }">
                <div class="me-flex" style="width: 100%">
                  <span>{{ row.id }}</span>
                  <span v-if="streamIdToDate(row.id)" style="color: var(--el-color-info)">
                    {{ streamIdToDate(row.id) }}
                  </span>
                </div>
              </template>

              <!-- Hash 键 / TimeSeries 时间戳（附带可读时间）；Hash 键可能很大，进 DOM 须截断 -->
              <template #cell-key="{ row }">
                <div v-if="timeseriesType" class="me-flex" style="width: 100%">
                  <span>{{ row.key }}</span>
                  <span
                    v-if="tsTimestampToDate(String(row.key ?? ''))"
                    style="color: var(--el-color-info)">
                    {{ tsTimestampToDate(String(row.key ?? '')) }}
                  </span>
                </div>
                <template v-else>{{
                  truncateCellDisplay(
                    pathhashPathList && !row.key
                      ? t('redisValue.pathhashEmptyPath')
                      : wireDisplay(row.key),
                  )
                }}</template>
              </template>

              <!-- TTL：悬浮展开绝对时间 -->
              <template #cell-ttl="{ row }">
                <el-tooltip
                  placement="top"
                  :persistent="false"
                  :show-after="300"
                  :disabled="row.ttl == null || row.ttl < 0">
                  <template #content>
                    <FieldTtlHint :ttl="row.ttl" :expire-at-ms="row.expireAtMs" />
                  </template>
                  <span>{{ formatFieldTtl(row.ttl, row.expireAtMs) }}</span>
                </el-tooltip>
              </template>

              <!-- 操作 -->
              <template #cell-action="{ row, index }">
                <!-- 图标数随只读/流类型变化：3 个两端对齐铺满、2 个均布，避免少量图标挤在一侧 -->
                <div
                  class="field-row-actions me-flex"
                  :style="{
                    justifyContent:
                      canDeleteRow || vectorsetType ? 'space-between' : 'space-evenly',
                  }">
                  <me-icon
                    v-if="pathhashPathList"
                    :info="t('redisValue.pathhashEnterPath')"
                    icon="el-icon-folder-opened"
                    class="icon-btn"
                    @click.stop="enterPathhashPath(String(row.key ?? ''))" />
                  <me-icon
                    v-else-if="canEditRow"
                    :info="t('edit')"
                    icon="el-icon-edit"
                    class="icon-btn"
                    @click.stop="openFieldPanel(row, index, false)" />
                  <me-icon
                    v-else-if="!pathhashPathList"
                    :info="t('view')"
                    icon="el-icon-view"
                    class="icon-btn"
                    @click.stop="openFieldPanel(row, index, true)" />
                  <!-- VectorSet：以此元素 VSIM 查询 -->
                  <me-icon
                    v-if="vectorsetType"
                    :info="t('redisValue.vSimTitle')"
                    icon="me-icon-rank"
                    class="icon-btn"
                    @click.stop="showVSimWithElement(fieldRowDisplayValue(row))" />
                  <!-- 删除（非 VectorSet 保持现有） -->
                  <el-popconfirm
                    v-if="canDeleteRow && !vectorsetType"
                    :hide-after="0"
                    :title="t('redisValue.deleteConfirm')"
                    @confirm.stop="fieldDel(row)">
                    <template #reference>
                      <!-- 确认框在左侧弹出，提示改到上方，避免挡住确认按钮 -->
                      <me-icon
                        :info="t('delete')"
                        icon="el-icon-delete"
                        class="icon-btn"
                        placement="top" />
                    </template>
                  </el-popconfirm>
                  <el-dropdown
                    trigger="hover"
                    placement="bottom-end"
                    @command="(cmd: string) => onFieldRowMoreCommand(cmd, row)">
                    <me-icon icon="el-icon-more-filled" class="icon-btn" />
                    <template #dropdown>
                      <el-dropdown-menu>
                        <el-dropdown-item
                          v-if="supportsFieldRowRefresh(redisValue.type) && !pathhashPathList"
                          command="refreshRow">
                          <me-icon
                            icon="el-icon-refresh-right"
                            :name="t('redisValue.refreshFieldRow')" />
                        </el-dropdown-item>
                        <el-dropdown-item
                          v-if="hashType || timeseriesType || pathhashType"
                          command="copyKey">
                          <me-icon
                            icon="el-icon-document-copy"
                            :name="
                              pathhashPathList
                                ? t('fieldAdd.pathhashPath')
                                : t('redisValue.copyKey')
                            " />
                        </el-dropdown-item>
                        <el-dropdown-item
                          v-if="pathhashPathList && canDeleteRow"
                          command="pathhashSubpaths">
                          <me-icon
                            icon="el-icon-delete"
                            :name="t('redisValue.pathhashDeleteSubpaths')" />
                        </el-dropdown-item>
                        <el-dropdown-item v-if="listType || arrayType" command="copyIndex">
                          <me-icon icon="el-icon-document-copy" :name="t('redisValue.copyIndex')" />
                        </el-dropdown-item>
                        <el-dropdown-item v-if="streamType" command="copyStreamId">
                          <me-icon
                            icon="el-icon-document-copy"
                            :name="t('redisValue.copyStreamId')" />
                        </el-dropdown-item>
                        <el-dropdown-item v-if="!pathhashPathList" command="copyValue">
                          <me-icon
                            icon="el-icon-document-copy"
                            :name="
                              vectorsetType || topkType
                                ? t('redisValue.copyElement')
                                : trieType
                                  ? t('redisValue.copyTrieTerm')
                                  : t('redisValue.copyValue')
                            " />
                        </el-dropdown-item>
                        <!-- VectorSet：复制向量、复制属性（与列序一致） -->
                        <el-dropdown-item v-if="vectorsetType" command="copyVector">
                          <me-icon
                            icon="el-icon-document-copy"
                            :name="t('redisValue.copyVector')" />
                        </el-dropdown-item>
                        <el-dropdown-item v-if="vectorsetType" command="copyAttrs">
                          <me-icon icon="el-icon-document-copy" :name="t('redisValue.copyAttrs')" />
                        </el-dropdown-item>
                        <el-dropdown-item v-if="zsetType || trieType" command="copyScore">
                          <me-icon
                            icon="el-icon-document-copy"
                            :name="
                              trieType ? t('redisValue.copyTrieScore') : t('redisValue.copyScore')
                            " />
                        </el-dropdown-item>
                        <el-dropdown-item v-if="trieType" command="copyPayload">
                          <me-icon
                            icon="el-icon-document-copy"
                            :name="t('redisValue.copyTriePayload')" />
                        </el-dropdown-item>
                        <el-dropdown-item v-if="topkType" command="copyCount">
                          <me-icon
                            icon="el-icon-document-copy"
                            :name="t('redisValue.copyTopkCount')" />
                        </el-dropdown-item>
                        <el-dropdown-item v-if="canCopyAsCommand" command="copyAsCommand">
                          <me-icon
                            icon="me-icon-copy-command"
                            :name="t('redisValue.copyAsCommand')" />
                        </el-dropdown-item>
                        <el-dropdown-item v-if="zsetType" command="showZsetRank">
                          <me-icon icon="me-icon-rank" :name="t('redisValue.showZsetRank')" />
                        </el-dropdown-item>
                        <!-- VectorSet：删除放最下面，避免误操作 -->
                        <el-dropdown-item v-if="vectorsetType && canEdit" command="deleteElement">
                          <me-icon icon="el-icon-delete" :name="t('delete')" />
                        </el-dropdown-item>
                      </el-dropdown-menu>
                    </template>
                  </el-dropdown>
                </div>
              </template>
            </me-table>
            <!-- 字段编辑 -->
            <FieldSet
              ref="fieldSetRef"
              :pretty="isPretty"
              :hash-field-ttl-enabled="scanHashFieldTtl"
              @success="onFieldSetSuccess"
              @refreshed="onFieldSetRefreshed"
              @ttl-saved="onFieldTtlSaved"
              @closed="fieldSetInit"
              class="field-set" />
          </div>
        </div>
      </div>

      <!-- 底栏 -->
      <div class="value-footer me-flex" @click="onFieldPanelOutsideClick">
        <div class="me-flex" style="align-items: center">
          <!-- 美化/复制：不可美化时不展示，避免与「关闭」同色混淆。空面板没有可复制的值 -->
          <me-icon
            v-if="prettyEnabled && showValueTools"
            placement="top-start"
            :info="t('redisValue.prettyHint')"
            class="icon-btn"
            :style="{ opacity: isPretty ? 1 : 0.5 }"
            icon="el-icon-magic-stick"
            @click="isPretty = !isPretty" />

          <me-icon
            v-if="showValueTools"
            style="font-size: 18px; margin-left: 5px"
            :info="t('redisValue.copyValue')"
            class="icon-btn"
            icon="el-icon-document-copy"
            @click="meCopy(showValue)"
            placement="top-start" />

          <!-- 刷新键：点击手动刷新；hover 展开自动刷新配置（与 RedisChart 一致） -->
          <el-dropdown placement="top-start" :hide-on-click="false" :teleported="false">
            <me-icon
              class="icon-btn"
              :class="{ rotating: loading || autoRefresh }"
              style="font-size: 18px; margin-left: 5px"
              :icon="loading ? 'el-icon-loading' : 'el-icon-refresh-right'"
              @click="onFooterRefreshKey" />
            <template #dropdown>
              <el-dropdown-menu>
                <el-form
                  label-position="left"
                  :label-width="t('redisValue.autoRefreshLabelWidth')"
                  class="auto-refresh-form">
                  <el-form-item :label="t('redisValue.autoRefresh')">
                    <el-switch v-model="autoRefresh" />
                  </el-form-item>
                  <el-form-item :label="t('redisValue.autoRefreshInterval')">
                    <el-input-number
                      v-model="autoRefreshInterval"
                      :min="1"
                      :max="10"
                      size="small"
                      style="width: 80px" />
                  </el-form-item>
                </el-form>
              </el-dropdown-menu>
            </template>
          </el-dropdown>
          <!-- TimeSeries 无本地过滤框：长扫描暂停跟刷新同区，与状态文案分开 -->
          <me-scan-control
            v-if="timeseriesType && showScanControl"
            style="margin-left: 5px"
            :percentage="scanProgress"
            :loading="loading"
            :tip="scanToggleTip"
            @click="onFieldScanAction" />
          <me-icon
            v-if="timeseriesType"
            class="icon-btn"
            style="font-size: 18px; margin-left: 5px"
            icon="me-icon-line-charts"
            :info="t('redisValue.tsChartTitle')"
            placement="top-start"
            @click="openTsChart" />

          <el-divider direction="vertical" v-if="textMemory" />

          <!-- 内存占用 -->
          <el-text> {{ textMemory }} </el-text>

          <el-divider direction="vertical" v-if="textLength" />

          <!-- 字节长度 / 总数（同一位置，按类型切换标签） -->
          <el-text> {{ textLength }} </el-text>

          <el-divider direction="vertical" v-if="textEntries" />

          <!-- 已扫描：筛选 / 已加载（与总数关联，紧挨展示） -->
          <el-text> {{ textEntries }} </el-text>

          <!-- Array ARLEN / VectorSet VDIM 放最后，避免插在总数与已扫描之间 -->
          <el-divider direction="vertical" v-if="textArLen" />
          <el-text v-if="textArLen"> {{ textArLen }} </el-text>
          <el-divider direction="vertical" v-if="textVectorDim" />
          <el-text v-if="textVectorDim"> {{ textVectorDim }} </el-text>
          <el-divider direction="vertical" v-if="textTopkK" />
          <el-text v-if="textTopkK"> {{ textTopkK }} </el-text>
        </div>

        <div v-if="showValueTools" class="me-flex" style="position: relative; align-items: center">
          <!-- 底栏贴底：下拉固定向上，避免翻到窗口外 -->
          <el-select
            v-model="bytesFormat"
            class="bytes-format-select me-select-plain"
            :suffix-icon="MeSelectUpDownIcon"
            :disabled="jsonType || streamType"
            placement="top-end"
            :fallback-placements="['top', 'top-start']"
            @change="onBytesFormatChange">
            <template #header>
              <div
                class="me-flex"
                style="align-items: center; justify-content: space-evenly; width: 100%">
                <el-text style="font-weight: bold">{{ t('redisValue.viewCodec') }}</el-text>
                <me-icon
                  v-if="canEdit"
                  icon="el-icon-edit"
                  :name="t('customCodec.title')"
                  hint
                  class="icon-btn"
                  style="margin-left: 5px"
                  @click.stop="customCodecVisible = true" />
              </div>
            </template>
            <el-option
              v-for="item in formatOptions.builtin"
              :key="item.value"
              :label="item.label"
              :value="item.value"
              :disabled="item.disabled" />
            <el-option-group v-if="formatOptions.custom.length" :label="t('customCodec.group')">
              <el-option
                v-for="item in formatOptions.custom"
                :key="item.value"
                :label="item.label"
                :value="item.value"
                :disabled="item.disabled" />
            </el-option-group>
          </el-select>
          <!-- Auto 识别结果：下拉右侧，与字段弹窗一致 -->
          <el-text
            v-if="detectedViewText"
            class="bytes-format-auto-label"
            style="margin-left: 2px; white-space: nowrap"
            :title="t('redisValue.autoDetected')">
            {{ detectedViewText }}
          </el-text>
          <!-- 连接只读：隐藏；禁用时 tooltip 说明原因 -->
          <el-tooltip
            v-if="showSave"
            :content="saveTip"
            placement="top"
            :show-after="300"
            :disabled="!saveTip">
            <span style="margin-left: 10px; display: inline-flex">
              <me-button
                :disabled="saveDisabled"
                :loading="isSavingValue"
                type="primary"
                icon="me-icon-save"
                @click="setValue" />
            </span>
          </el-tooltip>
          <!-- string / json 类型不显示 -->
          <el-segmented
            style="margin-left: 10px"
            v-model="viewType"
            :options="viewTypeList"
            @change="onViewTypeChange"
            v-if="supportsTableView(redisValue?.type)">
            <template #default="scope">
              <me-icon
                :name="t('redisValue.jsonView')"
                icon="me-icon-json"
                hint
                placement="top"
                v-if="scope.item === 'json'" />
              <me-icon
                :name="t('redisValue.tableView')"
                icon="me-icon-table"
                hint
                placement="top"
                v-else />
            </template>
          </el-segmented>
        </div>
      </div>
    </template>

    <!-- 未选键 / 键已不存在（fieldScan key_not_found 清空后） -->
    <el-empty
      v-else
      :description="share.redisKey ? t('redisValue.keyGone') : t('redisValue.noKeySelected')" />

    <!-- 共享弹窗（KeyMain / Terminal 也用）：TTL / 字段新增 / 重命名 / 命令文档 -->
    <TTLSet ref="ttlSetRef" @success="applyTtl" />
    <FieldAdd ref="fieldAddRef" @success="onFieldAddSuccess" />
    <KeyRename ref="keyRenameRef" />
    <CommandHelp ref="commandHelpRef" />

    <!-- 本域弹窗：OBJECT / key_info / ZRANK / 自定义编解码 -->
    <el-dialog
      v-model="pathhashPrefixesVisible"
      :title="t('redisValue.pathhashPrefixes')"
      width="480px">
      <el-input
        v-model="pathhashPrefixesQuery"
        :placeholder="t('redisValue.pathhashPrefixesPlaceholder')"
        clearable
        @keyup.enter="queryPathhashPrefixes" />
      <el-empty
        v-if="
          pathhashPrefixesQueried && !pathhashPrefixesLoading && pathhashPrefixesRows.length === 0
        "
        :description="t('redisValue.pathhashPrefixesEmpty')" />
      <div v-else v-loading="pathhashPrefixesLoading" style="margin-top: 12px">
        <div
          v-for="(item, idx) in pathhashPrefixesRows"
          :key="idx"
          style="padding: 4px 0; cursor: pointer"
          @click="enterPathhashPrefix(item)">
          {{ item ? wireDisplay(item) : t('redisValue.pathhashEmptyPath') }}
        </div>
      </div>
    </el-dialog>
    <TableInfo ref="tableInfoRef" />
    <TableTsChart ref="tableTsChartRef" />
    <CustomCodec v-model="customCodecVisible" />

    <!-- 本域类型扩展：Stream 组 / Hash 全量 / ZSet TopN / Array 尾部 -->
    <TableGroup ref="tableGroupRef" />
    <TableHashKeys ref="hashKeysRef" />
    <TableZsetRange ref="zsetRangeRef" />
    <TableArLastItems ref="arLastItemsRef" />
    <TableVSim ref="vSimRef" />

    <!-- 本域帮助：值编辑器快捷键 -->
    <ValueShortcut ref="valueShortcutRef" />
  </div>
</template>

<style scoped lang="scss">
.redis-value {
  // 根布局：顶栏 + 主区 + 底栏
  height: 100%;
  overflow: hidden;
  display: flex;
  flex-direction: column;

  // 顶栏：键名 / TTL / 收藏删除更多
  .value-header {
    margin-right: 5px;
    display: flex;
    align-items: center;
    gap: 10px;

    :deep(.el-input-group__prepend) {
      padding: 0 12px;
      background: none;
    }

    .value-header-main {
      flex: 1;
      min-width: 0;
      display: flex;
      align-items: center;
      gap: 10px;
    }

    .value-header-input {
      flex: 1;
      min-width: 0;
    }

    .value-header-hash {
      width: 200px;
      flex-shrink: 0;
    }

    .suffix-ttl {
      display: inline-flex;
      cursor: pointer;
      font-size: 13px;
      color: var(--el-text-color-secondary);

      &:hover {
        color: var(--el-color-primary);
      }

      &.is-expired {
        cursor: default;

        &:hover {
          color: var(--el-text-color-secondary);
        }
      }
    }

    .ttl-suffix-separator {
      margin-right: 6px;
      color: var(--el-border-color);
      user-select: none;
    }

    .value-header-actions {
      display: flex;
      align-items: center;
      gap: 5px;
      flex-shrink: 0;

      :deep(.icon-btn) {
        font-size: 18px;
      }

      .is-favorited {
        color: #f7ba2a;
      }
    }
  }

  // 主区：纵向 flex。预览提示占自然高度，编辑器/表格吃剩余空间，避免 height:100% 把整块顶出视口跟着滚
  .value-main {
    margin: 10px 0 8px 0;
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;

    :deep(.me-code-wrap) {
      flex: 1;
      min-height: 0;
      height: auto;
    }

    :deep(.el-empty) {
      flex: 1;
    }

    .value-table-pane {
      flex: 1;
      min-height: 0;
      flex-direction: column;
    }

    // STRING 大值截断提示
    .value-truncated-alert {
      flex-shrink: 0;
      margin-bottom: 8px;

      .value-truncated-desc {
        margin: 0 0 8px;
        line-height: 1.5;
      }

      .value-truncated-actions {
        display: flex;
        gap: 8px;
      }

      .value-download-progress {
        align-self: center;
        font-size: 12px;
        color: var(--el-text-color-secondary);
        font-variant-numeric: tabular-nums;
      }
    }

    // 表格工具栏：扫描 / 范围 / 精确 / 更多
    .table-toolbar {
      width: 100%;
      align-items: center;

      .stream-range-inputs,
      .list-range-inputs {
        display: flex;
        gap: 5px;
        margin-left: 10px;
        flex-shrink: 0;
        align-items: center;

        // TimeSeries 等无左侧关键词时，首组区间与表格左缘对齐
        &:first-child {
          margin-left: 0;
        }

        :deep(.el-input) {
          width: 120px;
        }
      }

      .list-range-sep,
      .stream-range-sep {
        color: var(--el-text-color-secondary);
        flex-shrink: 0;
      }

      .table-toolbar-actions {
        margin-left: auto;
        display: flex;
        align-items: center;
        flex-shrink: 0;
      }

      .field-scan-input {
        width: 250px;
        flex-shrink: 0;

        // 左侧精确勾选。内层再写 :deep() 时 Vue 不会改写，lightningcss 会当成非法伪类
        :deep(.el-input__prefix .suffix-exact-checkbox) {
          height: auto;

          .el-checkbox__inner {
            border-color: var(--el-text-color-secondary);
            background-color: transparent;
          }

          &:hover .el-checkbox__inner {
            border-color: var(--el-color-primary);
          }

          &.is-checked .el-checkbox__inner {
            background-color: var(--el-color-primary);
            border-color: var(--el-color-primary);
          }
        }

        .keyword-suffix {
          display: flex;
          align-items: center;
          gap: 6px;
          margin-left: 6px;
        }

        .suffix-icon-btn {
          cursor: pointer;
          font-size: 16px;

          &:hover {
            opacity: 0.75;
          }
        }
      }
    }

    // 表格：单元格省略 / 行操作 / 字段编辑浮层
    .table-view {
      margin-top: 10px;
      flex-grow: 1;
      height: 0;
      width: 100%;
      position: relative;

      // 当前编辑行高亮：类由 rowClass 加在表格行节点（运行时添加须 :deep）；
      // 底色经 MeTable 的 --me-row-bg 变量下发（优先级斑马纹之上、hover 之下，与 el-table 一致）
      :deep(.el-table-v2__row.field-set-row) {
        --me-row-bg: var(--el-color-warning-light-9);
      }

      // 以下为本组件传给 MeTable 的插槽内容（序号列、行操作），属父作用域，直接写
      .index-cell {
        display: flex;
        align-items: center;
        justify-content: center;
      }

      .field-row-actions {
        .icon-btn {
          font-size: 16px;
        }
      }

      .field-set {
        position: absolute;
        top: 0;
        right: 0;
        z-index: 20;
        width: 60%;
        height: 100%;
      }

      // 加载更多 / 加载全部：文字链接间距与右侧「更多」都略疏于图标簇默认 8px
      :deep(.me-table-footer-actions) {
        gap: 16px;
      }
      :deep(.me-table-footer-right) {
        gap: 16px;
      }

      // footer 加载链接（el-link）：文字加粗，在 footer 信息文字中突出动作
      .footer-load-link {
        font-weight: bold;
      }
    }
  }

  // 底栏：格式下拉 / 刷新旋转 / 保存
  .value-footer {
    height: 30px;
    font-size: 20px;

    @keyframes rotate {
      from {
        transform: rotate(0deg);
      }
      to {
        transform: rotate(360deg);
      }
    }

    .rotating {
      animation: rotate 1s linear infinite;
    }

    // 刷新图标 hover 菜单：自动刷新配置
    .auto-refresh-form {
      padding: 6px 10px;

      :deep(.el-form-item) {
        margin-bottom: 6px;

        &:last-child {
          margin-bottom: 0;
        }
      }
    }

    .bytes-format-auto-label {
      color: var(--el-color-primary);
      font-weight: 600;
    }

    .bytes-format-select {
      :deep(.el-select__wrapper) {
        min-height: 0;
        height: 30px;
        padding: 4px;
      }
    }

    :deep(.el-select-dropdown__item) {
      padding: 0 20px 0 20px;
    }
  }
}
</style>
