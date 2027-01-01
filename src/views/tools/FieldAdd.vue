<script setup lang="ts">
// #region 导入
import type { FormItemRule } from 'element-plus'
import { cloneDeep } from 'lodash'
import { computed, inject, ref, toRaw, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import { shareProvideKey } from '@/types/me-interface'
import type { RedisFieldAdd_Deserialize, RedisKey_Deserialize } from '@/types/tauri-specta'
import { meCommands, meErr, meOk, meJsonParse, meJsonNormal } from '@/utils/app/util'
import {
  BYTES_FORMAT,
  IPC_WIRE_FORMAT,
  meViewToWire,
  type ViewBytesFormat,
} from '@/utils/codec/format'
import {
  BLOOM_DEFAULT_CAPACITY,
  BLOOM_DEFAULT_ERROR_RATE,
  isBloomType,
  validateBloomReserve,
} from '@/utils/redis/bloom'
import {
  keyTypeAddList,
  meType,
  toKeyTypeLabel,
  toRedisTypeName,
} from '@/utils/redis/redis-display'
import { redisKeyWireBase64 } from '@/utils/redis/redis-key'
import {
  CMS_DEFAULT_DEPTH,
  CMS_DEFAULT_WIDTH,
  CUCKOO_DEFAULT_CAPACITY,
  isCmsType,
  isCuckooType,
  isTdigestType,
  TDIGEST_DEFAULT_COMPRESSION,
  validateCmsDim,
  validateCmsItems,
  validateCuckooCapacity,
  validateTdigestCompression,
  validateTdigestItems,
} from '@/utils/redis/sketch'
import { TOPK_DEFAULT_K, TOPK_INCREMENT_MAX, validateTopkItems } from '@/utils/redis/topk'
import { validateTrieItems } from '@/utils/redis/trie'
import { normalizeTsRangeBound } from '@/utils/redis/ts-range'
import { parseAttrsInput, parseVectorInput } from '@/utils/redis/vector'
// #endregion

// #region 核心状态
const { t } = useI18n()
const emit = defineEmits(['success', 'closed'])
defineExpose({ open })

function open(
  data: Partial<
    RedisFieldAdd_Deserialize & {
      viewValFmt?: ViewBytesFormat
      vectorDim?: number | null
      pathhashPathWire?: string
    }
  >,
) {
  visible.value = true
  Object.assign(form.value, cloneDeep(toRaw(initForm.value)))
  const { viewValFmt, vectorDim, pathhashPathWire: pathWire, ...rest } = data
  Object.assign(form.value, rest)
  if (viewValFmt) {
    form.value.valFmt = viewValFmt
  }
  // 进入路径后新增：展示可能无法还原二进制路径，未改路径时提交原 wire
  pathhashPathWire.value = pathWire ?? ''
  pathhashPathDisplay0.value = form.value.pathhashPath ?? ''
  expectedVectorDim.value = vectorDim ?? null
  resetFieldScore()
}

// 共享数据
const share = inject(shareProvideKey)!

// 表单数据
const visible = ref(false)
const isSaving = ref(false)
const initForm = computed(() => ({
  mode: 'key', // key-新增键，field-新增字段
  key: { key: '', bytes: '' } satisfies RedisKey_Deserialize,
  type: 'string',
  ttl: -1,
  value: '',

  streamId: '*', // stream 格式的 id, 默认为*，表示由 redis 生成

  listPushMethod: 'rpush',
  listPushOptions: [
    { label: t('fieldAdd.append'), value: 'rpush' },
    { label: t('fieldAdd.prepend'), value: 'lpush' },
  ],
  // Array：arset 指定索引 / arinsert 游标插入（非末尾追加）
  arrayWriteMethod: 'arset',
  arrayWriteOptions: [
    { label: t('fieldAdd.arrayWriteArset'), value: 'arset' },
    { label: t('fieldAdd.arrayWriteArinsert'), value: 'arinsert' },
  ],
  fieldValueList: [{ fieldKey: '', fieldValue: '', fieldScore: 0, fieldTtl: -1 }],
  // Vector Set：编辑区文本；提交前 parseVectorInput → IPC vector:number[]
  vectorText: '',
  // Vector Set：attrs JSON 文本；空=不带 SETATTR
  attrsText: '',
  // TopK 新建键：TOPK.RESERVE 的 k
  topkK: TOPK_DEFAULT_K as number | null,
  // Trie：FT.SUGADD INCR，已有词条累加分数
  trieIncr: false,
  // Bloom / BloomFltr 新建键：BF.RESERVE
  bloomErrorRate: BLOOM_DEFAULT_ERROR_RATE as number | null,
  bloomCapacity: BLOOM_DEFAULT_CAPACITY as number | null,
  bloomExpandable: true,
  // Cuckoo 新建键：CF.RESERVE 容量
  cuckooCapacity: CUCKOO_DEFAULT_CAPACITY as number | null,
  // Cuckoo 写入：CF.INSERTNX
  cuckooNx: false,
  // CMS 新建键：CMS.INITBYDIM
  cmsWidth: CMS_DEFAULT_WIDTH as number | null,
  cmsDepth: CMS_DEFAULT_DEPTH as number | null,
  // TDigest 新建键：TDIGEST.CREATE compression；空则用服务端默认 100
  tdigestCompression: TDIGEST_DEFAULT_COMPRESSION as number | null,
  // PathHash：写入路径，空串合法
  pathhashPath: '',
  keyFmt: 'utf8' as ViewBytesFormat,
  valFmt: 'utf8' as ViewBytesFormat,
}))
const form = ref(cloneDeep(toRaw(initForm.value)))
// PathHash：打开时的路径 wire / 展示，提交时未改则沿用 wire
const pathhashPathWire = ref('')
const pathhashPathDisplay0 = ref('')

/** IPC 路径须为 base64；展示串不能当 wire 提交 */
function isIpcBase64(value: string): boolean {
  if (!value || value.length % 4 !== 0) return false
  try {
    atob(value)
    return true
  } catch {
    return false
  }
}
const keyTtlRef = useTemplateRef<{ toSeconds: () => number }>('keyTtlRef')

const stringOrJsonType = computed(() => form.value.type === 'string' || form.value.type === 'json')
const jsonType = computed(() => form.value.type === 'json')
const vectorsetType = computed(() => form.value.type === 'vectorset')
const timeseriesType = computed(() => form.value.type === 'timeseries')
const topkType = computed(() => form.value.type === 'topk')
const trieType = computed(() => form.value.type === 'trie')
const bloomType = computed(() => isBloomType(form.value.type))
const cuckooType = computed(() => isCuckooType(form.value.type))
const cmsType = computed(() => isCmsType(form.value.type))
const tdigestType = computed(() => isTdigestType(form.value.type))
const pathhashType = computed(() => form.value.type === 'pathhash')
const plainNumberType = computed(() => timeseriesType.value || tdigestType.value)
// TopK / CMS 增量、Trie 分数默认 1；ZSet 分数默认 0
const defaultFieldScore = () => (topkType.value || trieType.value || cmsType.value ? 1 : 0)
function resetFieldScore() {
  for (const item of form.value.fieldValueList) item.fieldScore = defaultFieldScore()
}
// 键的 VDIM（打开时传入；非 vectorset 或未知时为 null）
const expectedVectorDim = ref<number | null>(null)
const arrayArsetMode = computed(
  () => form.value.type === 'array' && form.value.arrayWriteMethod !== 'arinsert',
)

const rules = computed(() => ({
  'key.key': [{ required: true, message: t('fieldAdd.keyRequired') }],
  type: [{ required: true, message: t('fieldAdd.typeRequired') }],
  topkK: [{ required: true, message: t('fieldAdd.topkKRequired') }],
  bloomErrorRate: [{ required: true, message: t('fieldAdd.bloomErrorRateInvalid') }],
  bloomCapacity: [{ required: true, message: t('fieldAdd.bloomCapacityInvalid') }],
  cuckooCapacity: [{ required: true, message: t('fieldAdd.cuckooCapacityInvalid') }],
  cmsWidth: [{ required: true, message: t('fieldAdd.cmsWidthInvalid') }],
  cmsDepth: [{ required: true, message: t('fieldAdd.cmsDepthInvalid') }],
  tdigestCompression: [{ required: false, message: t('fieldAdd.tdigestCompressionInvalid') }],
  ttl: [
    { required: true, message: t('fieldAdd.ttlRequired') },
    {
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        const n = keyTtlRef.value?.toSeconds() ?? form.value.ttl
        if (!(n === -1 || n > 0)) {
          callback(new Error(t('fieldAdd.ttlValidator')))
          return
        }
        callback()
      },
    },
  ],
  value: [
    {
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        // string 等类型允许空串；json 类型空串与非法 JSON 均不通过
        if (form.value.type === 'json') {
          if (value === '') {
            callback(new Error(t('fieldAdd.jsonValidator')))
            return
          }
          try {
            meJsonParse(String(value)) // json 输入支持 json5 格式，此处转换为正常 json 字符串
          } catch {
            callback(new Error(t('fieldAdd.jsonValidator')))
            return
          }
        }
        callback()
      },
    },
  ],
  streamId: [
    {
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (form.value.type === 'stream') {
          if (value) return callback()
          return callback(new Error(t('fieldAdd.streamIdRequired')))
        }
        callback()
      },
    },
  ],
}))
// #endregion

// #region 元素操作
function deleteElement(index: number) {
  form.value.fieldValueList.splice(index, 1)
}

function newElement(index: number) {
  const newValue = { fieldKey: '', fieldValue: '', fieldScore: defaultFieldScore(), fieldTtl: -1 }
  form.value.fieldValueList.splice(index + 1, 0, newValue)
}
// #endregion

// #region 提交处理
// 提交数据
const formRef = useTemplateRef('formRef')
const fieldTtlRefs = new Map<object, { toSeconds: () => number }>()
function bindFieldTtlRef(item: object) {
  return (el: unknown) => {
    if (el && typeof el === 'object' && 'toSeconds' in el) {
      fieldTtlRefs.set(item, el as { toSeconds: () => number })
    } else {
      fieldTtlRefs.delete(item)
    }
  }
}
function checkTopkItems(list: { fieldValue: string; fieldScore: number }[]): boolean {
  const error = validateTopkItems(
    list.map(item => ({ value: item.fieldValue, count: item.fieldScore })),
  )
  if (error === 'increment') {
    meErr(t('fieldAdd.topkIncrementInvalid', { max: TOPK_INCREMENT_MAX }))
  } else if (error) {
    meErr(t(error === 'nul' ? 'fieldAdd.topkNulInvalid' : 'fieldAdd.elementRequired'))
  }
  return !error
}
function checkCmsItems(list: { fieldValue: string; fieldScore: number }[]): boolean {
  const error = validateCmsItems(
    list.map(item => ({ value: item.fieldValue, count: item.fieldScore })),
  )
  if (error === 'increment') {
    meErr(t('fieldAdd.cmsIncrementInvalid'))
  } else if (error) {
    meErr(t('fieldAdd.elementRequired'))
  }
  return !error
}
function checkTdigestItems(list: { fieldValue: string }[], allowEmpty: boolean): boolean {
  const error = validateTdigestItems(
    list.map(item => ({ value: item.fieldValue })),
    allowEmpty,
  )
  if (error === 'number') {
    meErr(t('fieldAdd.tdigestValueInvalid'))
  } else if (error) {
    meErr(t('fieldAdd.tdigestValueRequired'))
  }
  return !error
}
function checkTrieItems(
  list: { fieldKey: string; fieldValue: string; fieldScore: number }[],
): boolean {
  const error = validateTrieItems(
    list.map(item => ({ value: item.fieldValue, score: item.fieldScore, payload: item.fieldKey })),
  )
  if (error === 'score') {
    meErr(t('fieldAdd.trieScoreInvalid'))
  } else if (error) {
    meErr(t(error === 'nul' ? 'fieldAdd.trieNulInvalid' : 'fieldAdd.elementRequired'))
  }
  return !error
}

function submit() {
  formRef.value?.validate(async (valid: boolean) => {
    if (!valid) return

    const keyViewFmt = form.value.keyFmt as ViewBytesFormat
    const valViewFmt = form.value.valFmt as ViewBytesFormat
    const isJson = form.value.type === 'json'

    let value = isJson ? meJsonNormal(form.value.value) : form.value.value
    let fieldValueList = form.value.fieldValueList
    let key: RedisKey_Deserialize = form.value.key
    let pathhashPath = form.value.pathhashPath ?? ''

    // Array ARSET：索引须为十进制明文，不能走值编码 wire
    if (form.value.type === 'array' && form.value.arrayWriteMethod !== 'arinsert') {
      for (const item of form.value.fieldValueList) {
        const idx = String(item.fieldKey ?? '').trim()
        if (!/^\d+$/.test(idx)) {
          meErr(t('fieldAdd.arrayIndexInvalid'))
          return
        }
      }
    }

    // Vector Set：前端解析向量 / attrs → IPC（后端不再解析多格式字符串）
    let vector: number[] = []
    let attrs = ''
    if (vectorsetType.value) {
      const elem = String(form.value.fieldValueList[0]?.fieldKey ?? '').trim()
      if (!elem) {
        meErr(t('fieldAdd.elementRequired'))
        return
      }
      const parsed = parseVectorInput(form.value.vectorText)
      if (!parsed.ok) {
        meErr(t('fieldAdd.vectorInvalid'))
        return
      }
      vector = parsed.nums
      // 维度预检：已知 VDIM 时拦截不一致，避免 Redis 服务端报错
      if (expectedVectorDim.value != null && vector.length !== expectedVectorDim.value) {
        meErr(
          t('fieldAdd.vectorDimMismatch', {
            dim: vector.length,
            expected: expectedVectorDim.value,
          }),
        )
        return
      }
      const attrsParsed = parseAttrsInput(form.value.attrsText)
      if (!attrsParsed.ok) {
        meErr(t('fieldAdd.attrsInvalid'))
        return
      }
      attrs = attrsParsed.json
    }

    // TDigest：观测值须为有限数字；新建可留空
    if (tdigestType.value) {
      if (form.value.mode === 'key' && validateTdigestCompression(form.value.tdigestCompression)) {
        meErr(t('fieldAdd.tdigestCompressionInvalid'))
        return
      }
      const isNewKey = form.value.mode === 'key'
      if (!checkTdigestItems(form.value.fieldValueList, isNewKey)) return
    }

    // TimeSeries：校验数值明文；空列表由后端 TS.ADD * 0
    if (timeseriesType.value) {
      for (const item of form.value.fieldValueList) {
        const ts = String(item.fieldKey ?? '').trim()
        const val = String(item.fieldValue ?? '').trim()
        if (!ts && !val) continue // 空行：新建键时后端落 * 0
        if (!val) {
          meErr(t('fieldAdd.tsValueRequired'))
          return
        }
      }
    }

    // 与 KeyRename 一致：提交前先做编码转换检查，失败 meErr 并 return，不打后端
    try {
      if (form.value.type === 'string') {
        value = meViewToWire(value, valViewFmt)
      }
      const isArrayArset = form.value.type === 'array' && form.value.arrayWriteMethod !== 'arinsert'
      if (pathhashType.value) {
        const keepWire =
          !!pathhashPathWire.value &&
          pathhashPath === pathhashPathDisplay0.value &&
          isIpcBase64(pathhashPathWire.value)
        pathhashPath = keepWire ? pathhashPathWire.value : meViewToWire(pathhashPath, valViewFmt)
      }
      fieldValueList = form.value.fieldValueList.map(item => ({
        ...item,
        fieldKey: isArrayArset
          ? String(item.fieldKey).trim()
          : timeseriesType.value
            ? normalizeTsRangeBound(String(item.fieldKey ?? ''))
            : tdigestType.value
              ? ''
              : meViewToWire(item.fieldKey, valViewFmt),
        // Vector Set 向量走 vector[]；TimeSeries / TDigest 明文；其余 wire
        fieldValue: vectorsetType.value
          ? ''
          : plainNumberType.value
            ? String(item.fieldValue).trim()
            : meViewToWire(item.fieldValue, valViewFmt),
      }))
      fieldValueList.forEach(item => {
        const sec = fieldTtlRefs.get(item)?.toSeconds()
        if (sec != null) item.fieldTtl = sec
        else if (item.fieldTtl === null) item.fieldTtl = -1
      })
      const badFieldTtl = fieldValueList.find(
        item => !(item.fieldTtl === -1 || (typeof item.fieldTtl === 'number' && item.fieldTtl > 0)),
      )
      if (badFieldTtl) {
        meErr(t('fieldAdd.ttlValidator'))
        return
      }
      // 新建键按 keyFmt；加字段在 SCAN 省略 bytes 时用展示名转 wire
      if (!form.value.key.bytes) {
        key =
          form.value.mode === 'key'
            ? { key: meViewToWire(form.value.key.key, keyViewFmt), bytes: '' }
            : { key: redisKeyWireBase64(form.value.key), bytes: '' }
      }
    } catch (e) {
      meErr(e instanceof Error ? e.message : String(e))
      return
    }

    if (topkType.value) {
      // 新建键跳过空行，全空时创建空 TopK
      const isNewKey = form.value.mode === 'key'
      if (isNewKey) fieldValueList = fieldValueList.filter(item => item.fieldValue)
      if ((!isNewKey || fieldValueList.length) && !checkTopkItems(fieldValueList)) return
    }
    if (trieType.value && !checkTrieItems(fieldValueList)) return
    if (bloomType.value) {
      if (form.value.mode === 'key') {
        const reserveError = validateBloomReserve(
          form.value.bloomErrorRate,
          form.value.bloomCapacity,
        )
        if (reserveError) {
          meErr(
            t(
              reserveError === 'errorRate'
                ? 'fieldAdd.bloomErrorRateInvalid'
                : 'fieldAdd.bloomCapacityInvalid',
            ),
          )
          return
        }
      }
      const isNewKey = form.value.mode === 'key'
      if (isNewKey) fieldValueList = fieldValueList.filter(item => item.fieldValue)
      else if (!fieldValueList.some(item => item.fieldValue)) {
        meErr(t('fieldAdd.elementRequired'))
        return
      }
    }
    if (cuckooType.value) {
      if (form.value.mode === 'key' && validateCuckooCapacity(form.value.cuckooCapacity)) {
        meErr(t('fieldAdd.cuckooCapacityInvalid'))
        return
      }
      const isNewKey = form.value.mode === 'key'
      if (isNewKey) fieldValueList = fieldValueList.filter(item => item.fieldValue)
      else if (!fieldValueList.some(item => item.fieldValue)) {
        meErr(t('fieldAdd.elementRequired'))
        return
      }
    }
    if (cmsType.value) {
      if (form.value.mode === 'key') {
        const dimError = validateCmsDim(form.value.cmsWidth, form.value.cmsDepth)
        if (dimError) {
          meErr(t(dimError === 'width' ? 'fieldAdd.cmsWidthInvalid' : 'fieldAdd.cmsDepthInvalid'))
          return
        }
      }
      const isNewKey = form.value.mode === 'key'
      if (isNewKey) fieldValueList = fieldValueList.filter(item => item.fieldValue)
      if ((!isNewKey || fieldValueList.length) && !checkCmsItems(fieldValueList)) return
    }

    isSaving.value = true
    try {
      const {
        vectorText: _vectorText,
        attrsText: _attrsText,
        bloomExpandable,
        ...fieldAddRest
      } = form.value
      const redisKey = await meCommands.fieldAdd(share.conn!.id, {
        ...fieldAddRest,
        bloomNonscaling: bloomType.value ? !bloomExpandable : null,
        key,
        value,
        vector,
        attrs,
        ttl: keyTtlRef.value?.toSeconds() ?? form.value.ttl,
        fieldValueList,
        pathhashPath: pathhashType.value ? pathhashPath : form.value.pathhashPath,
        keyFmt: IPC_WIRE_FORMAT,
        valFmt: isJson || plainNumberType.value ? 'utf8' : IPC_WIRE_FORMAT,
      })
      visible.value = false
      emit('success', redisKey)
      meOk(t('addOk'))
    } finally {
      isSaving.value = false
    }
  })
}

const hint = computed(() => {
  if (form.value.type === 'hash')
    return share.capabilities.httlSupported ? t('fieldAdd.hashHintTtl') : t('fieldAdd.hashHint')
  if (form.value.type === 'zset') return t('fieldAdd.zsetHint')
  if (form.value.type === 'stream') return t('fieldAdd.streamHint')
  if (topkType.value) return t('fieldAdd.topkHint')
  if (trieType.value) return t('fieldAdd.trieHint')
  if (bloomType.value && form.value.mode === 'key') return t('fieldAdd.bloomHint')
  if (cuckooType.value && form.value.mode === 'key') return t('fieldAdd.cuckooHint')
  if (cmsType.value) return t('fieldAdd.cmsHint')
  if (tdigestType.value && form.value.mode === 'key') return t('fieldAdd.tdigestHint')
  if (form.value.type === 'timeseries') return t('fieldAdd.timeseriesHint')
  if (form.value.type === 'array') {
    return arrayArsetMode.value ? t('fieldAdd.arrayHint') : t('fieldAdd.arrayInsertHint')
  }
  if (pathhashType.value) return t('fieldAdd.pathhashHint')
  return ''
})

// me-code 的值发生变化时进行自动验证
watch(
  () => form.value.value,
  () => {
    formRef?.value?.validate()
  },
)

// json / stream / timeseries / tdigest 不支持值编码（TS / TDigest 为数值明文）
function handleKeyTypeChange() {
  // 只把仍是旧默认值的分数/增量换成新类型的默认值，已改过的保留
  const next = defaultFieldScore()
  const prev = next === 1 ? 0 : 1
  for (const item of form.value.fieldValueList) {
    if (item.fieldScore === prev) item.fieldScore = next
  }
  if (jsonType.value || timeseriesType.value) {
    form.value.keyFmt = 'utf8'
    form.value.valFmt = 'utf8'
  } else if (tdigestType.value) {
    // TDigest 观测值是数值明文；键名仍可按编码解析
    form.value.valFmt = 'utf8'
  }
}
// #endregion
</script>

<template>
  <el-dialog
    :title="form.mode === 'key' ? t('fieldAdd.newKey') : t('fieldAdd.newField')"
    v-model="visible"
    :width="666"
    @closed="emit('closed')"
    destroy-on-close
    :close-on-press-escape="false"
    :close-on-click-modal="false"
    draggable>
    <el-form ref="formRef" :model="form" :rules="rules" label-position="top">
      <!-- 键类型与 TTL: 仅新建键时显示 -->
      <el-row :gutter="20" v-if="form.mode === 'key'">
        <el-col :span="12">
          <el-form-item :label="t('fieldAdd.type')" prop="type">
            <el-select
              v-model="form.type"
              class="key-type-select"
              style="width: 100%"
              @change="handleKeyTypeChange">
              <el-option
                v-for="item in keyTypeAddList(
                  share.capabilities.isValkey,
                  share.capabilities.pathhashSupported,
                )"
                :label="item.value"
                :value="toRedisTypeName(item.value)">
                <div class="key-type-option">
                  <span>{{ item.value }}</span>
                  <span class="key-type-option-hint">
                    {{ t(`fieldAdd.typeHint.${toRedisTypeName(item.value)}`) }}
                  </span>
                </div>
              </el-option>
              <template #label="{ value }">
                <div class="key-type-option">
                  <span>{{ toKeyTypeLabel(value) }}</span>
                  <span class="key-type-option-hint">
                    {{ t(`fieldAdd.typeHint.${value}`) }}
                  </span>
                </div>
              </template>
            </el-select>
          </el-form-item>
        </el-col>

        <el-col :span="12">
          <el-form-item :label="t('fieldAdd.ttl')" prop="ttl">
            <me-ttl ref="keyTtlRef" v-model="form.ttl" />
          </el-form-item>
        </el-col>
      </el-row>

      <!-- 键：新建键可编辑，新增字段时禁止编辑且前缀补充类型 -->
      <el-form-item :label="t('fieldAdd.key')" prop="key.key">
        <el-input
          class="field-add-key"
          type="text"
          v-model="form.key.key"
          :disabled="form.mode === 'field'">
          <template #prepend v-if="form.mode === 'field'">
            <el-text :type="meType(form.type)">{{ toKeyTypeLabel(form.type) }}</el-text>
          </template>
        </el-input>
      </el-form-item>

      <!-- 值：新建键且类型为 string 或 json 时显示 -->
      <el-form-item
        :label="t('fieldAdd.value')"
        prop="value"
        v-if="form.mode === 'key' && stringOrJsonType">
        <me-code v-model="form.value" style="height: 150px; width: 100%" />
      </el-form-item>

      <!-- list 类型的添加方式：rpush、lpush -->
      <el-form-item
        :label="t('fieldAdd.type')"
        v-if="form.mode === 'field' && form.type === 'list'">
        <el-segmented v-model="form.listPushMethod" :options="form.listPushOptions" />
      </el-form-item>

      <!-- Array：ARSET 指定索引 / ARINSERT 游标插入 -->
      <el-form-item :label="t('fieldAdd.type')" v-if="form.type === 'array'">
        <div>
          <el-segmented v-model="form.arrayWriteMethod" :options="form.arrayWriteOptions" />
          <div v-if="!arrayArsetMode" class="array-write-hint">
            {{ t('fieldAdd.arrayWriteArinsertTip') }}
          </div>
        </div>
      </el-form-item>

      <!-- PathHash：路径，空串合法 -->
      <el-form-item :label="t('fieldAdd.pathhashPath')" v-if="pathhashType">
        <el-input v-model="form.pathhashPath" :placeholder="t('redisValue.pathhashEmptyPath')" />
      </el-form-item>

      <!-- Trie 新增字段：已有词条累加分数 -->
      <el-form-item v-if="form.mode === 'field' && trieType">
        <el-checkbox v-model="form.trieIncr">{{ t('fieldAdd.trieIncr') }}</el-checkbox>
      </el-form-item>

      <!-- Cuckoo 新增字段：已存在则跳过 -->
      <el-form-item v-if="form.mode === 'field' && cuckooType">
        <el-checkbox v-model="form.cuckooNx">{{ t('fieldAdd.cuckooNx') }}</el-checkbox>
      </el-form-item>

      <!-- Bloom / BloomFltr 新建键：错误率、容量均分剩余宽度，可扩展只占自身宽度 -->
      <div class="bloom-reserve" v-if="form.mode === 'key' && bloomType">
        <el-form-item
          class="bloom-reserve-field"
          :label="t('fieldAdd.bloomErrorRate')"
          prop="bloomErrorRate">
          <el-input-number
            v-model="form.bloomErrorRate"
            :controls="false"
            :min="0"
            :max="1"
            :step="0.01"
            align="left"
            style="width: 100%" />
        </el-form-item>
        <el-form-item
          class="bloom-reserve-field"
          :label="t('fieldAdd.bloomCapacity')"
          prop="bloomCapacity">
          <el-input-number
            v-model="form.bloomCapacity"
            :controls="false"
            :min="1"
            :precision="0"
            align="left"
            style="width: 100%" />
        </el-form-item>
        <!-- 空标签占位，让复选框和左侧输入框对齐；文字跟在勾选框右侧 -->
        <el-form-item class="bloom-reserve-check">
          <template #label>&nbsp;</template>
          <el-checkbox v-model="form.bloomExpandable" class="bloom-expandable">
            {{ t('fieldAdd.bloomExpandable') }}
          </el-checkbox>
        </el-form-item>
      </div>

      <!-- Cuckoo 新建键：其余参数用服务端默认值 -->
      <el-form-item
        :label="t('fieldAdd.cuckooCapacity')"
        prop="cuckooCapacity"
        v-if="form.mode === 'key' && cuckooType">
        <el-input-number
          v-model="form.cuckooCapacity"
          :controls="false"
          :min="1"
          :precision="0"
          align="left"
          style="width: 100%" />
      </el-form-item>

      <!-- CMS 新建键：INITBYDIM 的 width / depth -->
      <div class="bloom-reserve" v-if="form.mode === 'key' && cmsType">
        <el-form-item class="bloom-reserve-field" :label="t('fieldAdd.cmsWidth')" prop="cmsWidth">
          <el-input-number
            v-model="form.cmsWidth"
            :controls="false"
            :min="1"
            :precision="0"
            align="left"
            style="width: 100%" />
        </el-form-item>
        <el-form-item class="bloom-reserve-field" :label="t('fieldAdd.cmsDepth')" prop="cmsDepth">
          <el-input-number
            v-model="form.cmsDepth"
            :controls="false"
            :min="1"
            :precision="0"
            align="left"
            style="width: 100%" />
        </el-form-item>
      </div>

      <!-- TDigest 新建键：compression 可选，默认 100 -->
      <el-form-item
        :label="t('fieldAdd.tdigestCompression')"
        prop="tdigestCompression"
        v-if="form.mode === 'key' && tdigestType">
        <el-input-number
          v-model="form.tdigestCompression"
          :controls="false"
          :min="1"
          :precision="0"
          align="left"
          style="width: 100%" />
      </el-form-item>

      <!-- TopK 新建键：其余参数用服务端默认值 -->
      <el-form-item
        :label="t('fieldAdd.topkK')"
        prop="topkK"
        v-if="form.mode === 'key' && topkType">
        <el-input-number
          v-model="form.topkK"
          :controls="false"
          :min="1"
          :precision="0"
          align="left"
          style="width: 100%" />
      </el-form-item>

      <!-- streamId: 仅 stream 类型显示 -->
      <el-form-item :label="t('fieldAdd.streamId')" prop="streamId" v-if="form.type === 'stream'">
        <el-input v-model="form.streamId" clearable />
      </el-form-item>

      <!-- Vector Set：元素 → 向量 → 属性（提交前归一为 number[]） -->
      <template v-if="vectorsetType">
        <el-form-item :label="t('fieldAdd.element')">
          <el-input
            type="text"
            v-model="form.fieldValueList[0].fieldKey"
            :placeholder="t('fieldAdd.element')"
            :validate-event="false" />
        </el-form-item>
        <el-form-item>
          <template #label>
            {{ t('fieldAdd.vector') }}
            <span class="label-hint">{{ t('fieldAdd.vectorValueHint') }}</span>
          </template>
          <el-input
            type="textarea"
            v-model="form.vectorText"
            :rows="4"
            :placeholder="'[0.1, 0.2, 0.3]'"
            :validate-event="false" />
        </el-form-item>
        <el-form-item :label="t('fieldAdd.attrs')">
          <el-input
            type="textarea"
            v-model="form.attrsText"
            :rows="3"
            placeholder='{"year":2021}'
            :validate-event="false" />
        </el-form-item>
      </template>

      <!-- key, value, score: 非 string / json / vectorset -->
      <el-form-item
        :label="(tdigestType ? t('fieldAdd.tdigestValue') : t('fieldAdd.element')) + ' ' + hint"
        v-if="!stringOrJsonType && !vectorsetType">
        <div
          v-for="(item, index) in form.fieldValueList"
          class="me-flex"
          style="margin-bottom: 10px; width: 100%"
          :key="index">
          <el-input
            type="text"
            v-model="item.fieldKey"
            :placeholder="
              form.type === 'array'
                ? t('fieldAdd.arrayIndex')
                : form.type === 'hash' || form.type === 'pathhash'
                  ? t('fieldAdd.hashKey')
                  : form.type === 'timeseries'
                    ? t('fieldAdd.timestamp')
                    : t('fieldAdd.field')
            "
            style="margin-right: 10px"
            v-if="
              form.type === 'hash' ||
              form.type === 'pathhash' ||
              form.type === 'stream' ||
              form.type === 'timeseries' ||
              (form.type === 'array' && arrayArsetMode)
            "
            :validate-event="false" />
          <el-input
            type="text"
            v-model="item.fieldValue"
            :placeholder="
              form.type === 'timeseries' || tdigestType
                ? t('fieldAdd.tsValue')
                : trieType
                  ? t('redisValue.trieTerm')
                  : t('fieldAdd.value')
            "
            style="margin-right: 10px"
            :validate-event="false" />
          <el-input-number
            :controls="false"
            v-model="item.fieldScore"
            style="margin-right: 10px"
            v-if="form.type === 'zset' || topkType || trieType || cmsType"
            :validate-event="false" />
          <!-- Trie：Payload 可选，放在分数后面，与表格列顺序一致 -->
          <el-input
            type="text"
            v-model="item.fieldKey"
            :placeholder="t('fieldAdd.triePayload')"
            style="margin-right: 10px"
            v-if="trieType"
            :validate-event="false" />
          <me-ttl
            v-if="form.type === 'hash' && share.capabilities.httlSupported"
            :ref="bindFieldTtlRef(item)"
            v-model="item.fieldTtl"
            compact />
          <el-button
            icon="el-icon-delete"
            circle
            @click="deleteElement(index)"
            v-if="form.fieldValueList.length > 1" />
          <el-button icon="el-icon-plus" circle @click="newElement(index)" />
        </div>
      </el-form-item>
    </el-form>
    <template #footer>
      <div class="me-flex">
        <div>
          <!-- 键编码：仅新建键时显示 -->
          <el-text v-show="form.mode === 'key'" type="info"> {{ t('fieldAdd.keyCodec') }}</el-text>
          <el-select
            v-show="form.mode === 'key'"
            v-model="form.keyFmt"
            style="width: 100px; margin: 0 20px 0 10px"
            :disabled="jsonType || timeseriesType">
            <el-option v-for="item in BYTES_FORMAT" :label="item" :value="item.toLowerCase()" />
          </el-select>

          <!-- 值编码；Vector Set 仅元素名走 wire，文案改为元素编码；TimeSeries / TDigest 数值明文 -->
          <el-text v-show="!plainNumberType" type="info">{{
            vectorsetType ? t('fieldAdd.elementCodec') : t('fieldAdd.valueCodec')
          }}</el-text>
          <el-select
            v-show="!plainNumberType"
            v-model="form.valFmt"
            style="width: 100px; margin: 0 20px 0 10px"
            :disabled="jsonType">
            <el-option v-for="item in BYTES_FORMAT" :label="item" :value="item.toLowerCase()" />
          </el-select>
        </div>

        <!-- 操作按钮 -->
        <div>
          <el-button @click="visible = false">{{ t('cancel') }}</el-button>
          <el-button type="primary" :loading="isSaving" @click="submit()">{{
            t('save')
          }}</el-button>
        </div>
      </div>
    </template>
  </el-dialog>
</template>

<style scoped lang="scss">
:deep(.field-add-key .el-input-group__prepend) {
  padding: 0 16px;
}
.array-write-hint {
  margin-top: 6px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
  line-height: 1.4;
}
.bloom-reserve {
  display: flex;
  gap: 20px;
  align-items: flex-start;
}
.bloom-reserve-field {
  flex: 1;
  min-width: 0;
}
.bloom-reserve-check {
  flex: none;
}
.key-type-option {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  width: 100%;
}
.key-type-option-hint {
  color: var(--el-text-color-secondary);
}
.key-type-select :deep(.el-select__selected-item) {
  width: 100%;
}
// 与同行输入框同高，文字在勾选框右侧
.bloom-expandable {
  height: 32px;
}
.label-hint {
  margin-left: 6px;
  font-size: 12px;
  font-weight: normal;
  color: var(--el-text-color-secondary);
}
</style>
