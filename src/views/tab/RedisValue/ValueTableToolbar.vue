<script setup lang="ts">
// 表格工具栏：关键词扫描、各类型区间、排序和右侧命令。扫描参数仍由键值页持有。
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import { supportsFieldServerScan } from './helpers'
import PathHashNav from './PathHashNav.vue'

const props = defineProps<{
  type: string
  canEdit: boolean
  loading: boolean
  showScanControl: boolean
  scanProgress: number
  scanToggleTip: string
  showHashFieldTtl: boolean
  scanHashFieldTtl: boolean
  keyInfoCommand: string
  pathhashInPath: boolean
  pathhashPathText: string
  pathhashPathList: boolean
  pathhashType: boolean
  listDescAsc: boolean
  streamDescAsc: boolean
  tsDescAsc: boolean
}>()

const emit = defineEmits<{
  search: []
  scanAction: []
  restart: []
  trieFuzzyChange: []
  trieMaxChange: []
  pathhashBack: []
  pathhashPrefixes: []
  toggleHashTtl: []
  toggleStreamSort: []
  toggleTsSort: []
  toggleListSort: []
  vectorsetBrowseChange: []
  groups: []
  hashKeys: []
  hashValues: []
  zsetRange: []
  arLastItems: []
  popCommand: [command: string]
  insert: []
}>()

const keyword = defineModel<string>('keyword', { required: true })
const exact = defineModel<boolean>('exact', { required: true })
const trieFuzzy = defineModel<boolean>('trieFuzzy', { required: true })
const trieMax = defineModel<number>('trieMax', { required: true })
const minId = defineModel<string>('minId', { required: true })
const maxId = defineModel<string>('maxId', { required: true })
const listIndexMin = defineModel<string>('listIndexMin', { required: true })
const listIndexMax = defineModel<string>('listIndexMax', { required: true })
const zsetScoreMin = defineModel<string>('zsetScoreMin', { required: true })
const zsetScoreMax = defineModel<string>('zsetScoreMax', { required: true })
const tsMin = defineModel<string>('tsMin', { required: true })
const tsMax = defineModel<string>('tsMax', { required: true })
const tsMinValue = defineModel<string>('tsMinValue', { required: true })
const tsMaxValue = defineModel<string>('tsMaxValue', { required: true })
const vectorsetSample = defineModel<boolean>('vectorsetSample', { required: true })

const { t } = useI18n()

const hashType = computed(() => props.type === 'hash')
const listType = computed(() => props.type === 'list')
const arrayType = computed(() => props.type === 'array')
const setType = computed(() => props.type === 'set')
const zsetType = computed(() => props.type === 'zset')
const streamType = computed(() => props.type === 'stream')
const timeseriesType = computed(() => props.type === 'timeseries')
const vectorsetType = computed(() => props.type === 'vectorset')
const trieType = computed(() => props.type === 'trie')
const topkType = computed(() => props.type === 'topk')

const showFieldExactCheckbox = computed(() => supportsFieldServerScan(props.type))
const fieldScanInputPlaceholder = computed(() => {
  if (trieType.value) return t('redisValue.triePrefixPlaceholder')
  if (props.pathhashPathList) return t('redisValue.pathhashPrefixPlaceholder')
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
  if (props.pathhashType) return t('redisValue.fieldExactSearchPathHash')
  return t('redisValue.fieldExactSearch')
})
const vectorsetBrowseOptions = computed(() => [
  { label: t('redisValue.vectorsetSample'), value: true },
  { label: t('redisValue.vectorsetRange'), value: false },
])

function onKeywordClear() {
  if (trieType.value || props.pathhashType) emit('search')
}
</script>

<template>
  <div class="me-flex table-toolbar">
    <!-- TimeSeries：去掉本地过滤，工具栏留给时间/数值区间 -->
    <el-input
      v-if="!timeseriesType"
      v-model="keyword"
      :placeholder="fieldScanInputPlaceholder"
      :readonly="loading"
      clearable
      class="field-scan-input"
      @keyup.enter="emit('search')"
      @clear="onKeywordClear">
      <!-- 精确勾选在左侧，查询在右侧，与键区一致 -->
      <template v-if="showFieldExactCheckbox" #prefix>
        <el-tooltip
          :content="fieldExactSearchTip"
          placement="bottom"
          raw-content
          :show-after="1000">
          <el-checkbox size="small" v-model="exact" class="suffix-exact-checkbox" />
        </el-tooltip>
      </template>
      <template #suffix>
        <div class="keyword-suffix">
          <me-scan-control
            v-if="showScanControl"
            :percentage="scanProgress"
            :loading="loading"
            :tip="scanToggleTip"
            @click="emit('scanAction')" />
          <me-icon icon="me-icon-search" class="suffix-icon-btn" @click.stop="emit('search')" />
        </div>
      </template>
    </el-input>

    <div v-if="trieType" class="list-range-inputs">
      <el-checkbox v-model="trieFuzzy" @change="emit('trieFuzzyChange')">
        {{ t('redisValue.trieFuzzy') }}
      </el-checkbox>
      <el-input-number
        v-model="trieMax"
        :min="1"
        :precision="0"
        :controls="false"
        :placeholder="t('redisValue.trieMax')"
        style="width: 88px"
        @change="emit('trieMaxChange')"
        @keyup.enter="emit('trieMaxChange')" />
    </div>

    <div v-if="streamType" class="stream-range-inputs">
      <el-input @keyup.enter="emit('restart')" v-model.trim="minId" placeholder="MinId" clearable />
      <span class="stream-range-sep">-</span>
      <el-input @keyup.enter="emit('restart')" v-model.trim="maxId" placeholder="MaxId" clearable />
    </div>

    <div v-if="listType || arrayType" class="list-range-inputs">
      <el-input
        @keyup.enter="emit('restart')"
        v-model.trim="listIndexMin"
        :placeholder="t('redisValue.listIndexMin')"
        clearable />
      <span class="list-range-sep">-</span>
      <el-input
        @keyup.enter="emit('restart')"
        v-model.trim="listIndexMax"
        :placeholder="t('redisValue.listIndexMax')"
        clearable />
    </div>

    <div v-if="zsetType" class="list-range-inputs">
      <el-input
        @keyup.enter="emit('restart')"
        v-model.trim="zsetScoreMin"
        :placeholder="t('redisValue.zsetScoreMin')"
        clearable />
      <span class="list-range-sep">-</span>
      <el-input
        @keyup.enter="emit('restart')"
        v-model.trim="zsetScoreMax"
        :placeholder="t('redisValue.zsetScoreMax')"
        clearable />
    </div>

    <!-- TimeSeries：时间戳 + 数值区间常显（无本地过滤） -->
    <div v-if="timeseriesType" class="list-range-inputs">
      <el-input
        @keyup.enter="emit('restart')"
        v-model.trim="tsMin"
        :placeholder="t('redisValue.tsMin')"
        clearable />
      <span class="list-range-sep">~</span>
      <el-input
        @keyup.enter="emit('restart')"
        v-model.trim="tsMax"
        :placeholder="t('redisValue.tsMax')"
        clearable />
    </div>
    <div v-if="timeseriesType" class="list-range-inputs">
      <el-input
        @keyup.enter="emit('restart')"
        v-model.trim="tsMinValue"
        :placeholder="t('redisValue.tsMinValue')"
        clearable />
      <span class="list-range-sep">~</span>
      <el-input
        @keyup.enter="emit('restart')"
        v-model.trim="tsMaxValue"
        :placeholder="t('redisValue.tsMaxValue')"
        clearable />
    </div>

    <PathHashNav
      section="browse"
      :in-path="pathhashInPath"
      :path-text="pathhashPathText"
      :show-prefixes="pathhashType"
      @back="emit('pathhashBack')" />

    <!-- 右侧更多+插入行 -->
    <div class="table-toolbar-actions">
      <PathHashNav
        section="prefixes"
        :in-path="pathhashInPath"
        path-text=""
        :show-prefixes="pathhashType"
        @prefixes="emit('pathhashPrefixes')" />
      <!-- VectorSet 浏览模式：随机采样 / 范围查询 -->
      <el-segmented
        v-if="vectorsetType"
        v-model="vectorsetSample"
        style="margin-left: 10px"
        :options="vectorsetBrowseOptions"
        @change="emit('vectorsetBrowseChange')" />
      <me-button
        v-if="showHashFieldTtl"
        icon="el-icon-clock"
        :type="scanHashFieldTtl ? 'primary' : 'default'"
        style="margin-left: 10px"
        @click="emit('toggleHashTtl')">
        HTTL
      </me-button>
      <el-button
        v-if="streamType"
        :icon="streamDescAsc ? 'el-icon-sort-up' : 'el-icon-sort-down'"
        @click="emit('toggleStreamSort')"
        style="margin-left: 10px">
        {{ streamDescAsc ? t('redisValue.listSortAsc') : t('redisValue.listSortDesc') }}
      </el-button>
      <el-button
        v-if="timeseriesType"
        :icon="tsDescAsc ? 'el-icon-sort-up' : 'el-icon-sort-down'"
        @click="emit('toggleTsSort')"
        style="margin-left: 10px">
        {{ tsDescAsc ? t('redisValue.listSortAsc') : t('redisValue.listSortDesc') }}
      </el-button>
      <el-button
        icon="el-icon-grid"
        @click="emit('groups')"
        style="margin-left: 10px"
        v-if="streamType">
        Groups
      </el-button>
      <el-button
        v-if="hashType"
        icon="el-icon-key"
        @click="emit('hashKeys')"
        style="margin-left: 10px">
        {{ t('redisValue.allHashKeys') }}
      </el-button>
      <el-button
        v-if="hashType"
        icon="el-icon-document"
        @click="emit('hashValues')"
        style="margin-left: 10px">
        {{ t('redisValue.allHashValues') }}
      </el-button>
      <el-button
        v-if="listType"
        :icon="listDescAsc ? 'el-icon-sort-up' : 'el-icon-sort-down'"
        @click="emit('toggleListSort')"
        style="margin-left: 10px">
        {{ listDescAsc ? t('redisValue.listSortAsc') : t('redisValue.listSortDesc') }}
      </el-button>
      <me-button
        v-if="zsetType"
        icon="me-icon-rank"
        @click="emit('zsetRange')"
        style="margin-left: 10px">
        {{ t('redisValue.zsetRange') }}
      </me-button>
      <me-button
        v-if="arrayType"
        icon="me-icon-rank"
        @click="emit('arLastItems')"
        style="margin-left: 10px">
        {{ t('redisValue.arLastItems') }}
      </me-button>
      <el-dropdown
        v-if="((listType || setType || zsetType) && canEdit) || keyInfoCommand"
        placement="bottom-end"
        @command="(cmd: string) => emit('popCommand', cmd)"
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
        @click="emit('insert')">
        {{ t('redisValue.insertRow') }}
      </el-button>
    </div>
  </div>
</template>

<style scoped lang="scss">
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
</style>
