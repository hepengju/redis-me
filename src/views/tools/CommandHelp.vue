<script setup lang="ts">
// #region 导入
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import type { MeColumn } from '@/components/me-table/column'
import { commandHelp, type CommandHelpRow } from '@/locales/cmd'
import { meCopy } from '@/utils/app/util'
import {
  commandHelpMatchesMeta,
  countCommandHelpByGroup,
  sortCommandHelpGroups,
} from '@/utils/redis/command-help-list'
import {
  commandSinceFilterKeys,
  formatCommandHelpSince,
  formatCommandSinceFilter,
  sortCommandSinceFilterKeys,
} from '@/utils/redis/redis-version'
// #endregion

// #region 核心状态

const { t, te } = useI18n()

const visible = ref(false)

const keyword = ref('')
const group = ref('')
// 版本单选；只读勾选后只看可在只读模式执行的命令
const sinceFilter = ref('')
const readonlyOnly = ref(false)

// 版本筛选项按产品拆开：同一命令可同时命中 Redis 与 Valkey 两侧引入版本
const sinceFilters = computed(() =>
  sortCommandSinceFilterKeys([...new Set(commandHelp.value.flatMap(commandSinceFilterKeys))]).map(
    value => ({ text: formatCommandSinceFilter(value), value }),
  ),
)

const metaFilter = computed(() => ({
  keyword: keyword.value,
  since: sinceFilter.value,
  readonlyOnly: readonlyOnly.value,
}))

// 先按关键词/版本/只读过滤，左栏计数用这一批；再按当前分类得到右侧列表
const metaRows = computed(() =>
  commandHelp.value.filter(row => commandHelpMatchesMeta(row, metaFilter.value)),
)
const groupCounts = computed(() => countCommandHelpByGroup(metaRows.value))
const groupKeys = computed(() =>
  sortCommandHelpGroups([...new Set(commandHelp.value.map(row => row.group))]),
)
const visibleRows = computed(() => {
  const rows = group.value
    ? metaRows.value.filter(row => row.group === group.value)
    : metaRows.value
  return [...rows].sort((a, b) => a.key.localeCompare(b.key))
})

const totalText = computed(() => {
  const filtered = visibleRows.value.length
  const total = commandHelp.value.length
  return filtered === total
    ? t('meTable.total', { total })
    : t('meTable.totalFiltered', { filtered, total })
})

/** 分类显示名：有文案用文案，否则回落原始 group key */
function groupLabel(name: string): string {
  const key = `redisTerminal.commandGroups.${name}`
  return te(key) ? t(key) : name
}

// 界面不再单列版本/只读，导出仍带上这两列
const exportColumns = computed<MeColumn<CommandHelpRow>[]>(() => [
  {
    key: 'group',
    prop: 'group',
    title: t('redisTerminal.group'),
    formatter: row => groupLabel(row.group),
  },
  { key: 'key', prop: 'key', title: t('redisTerminal.command') },
  { key: 'usage', prop: 'usage', title: t('redisTerminal.usage') },
  { key: 'summary', prop: 'summary', title: t('redisTerminal.summary') },
  {
    key: 'since',
    prop: 'since',
    title: t('redisTerminal.since'),
    formatter: row => formatCommandHelpSince(row),
  },
  {
    key: 'readonly',
    prop: 'readonly',
    title: t('redisTerminal.readonly'),
    formatter: row =>
      row.readonly ? t('redisTerminal.readonlyYes') : t('redisTerminal.readonlyNo'),
  },
])

/** 说明后跟版本；只读命令再跟「只读」 */
function summaryMeta(row: CommandHelpRow): string {
  const since = formatCommandHelpSince(row)
  const readonly = row.readonly ? t('redisTerminal.readonly') : ''
  return [since, readonly].filter(Boolean).join(' ')
}
// #endregion

// #region 虚拟列表（行高随换行变化，只渲染可视区）
const ESTIMATED_ROW_HEIGHT = 64
const OVERSCAN = 8
const bodyRef = ref<HTMLElement>()
const scrollTop = ref(0)
const viewportHeight = ref(0)
const rowHeights = ref<Record<string, number>>({})
const rowObservers = new Map<string, ResizeObserver>()
let bodyObserver: ResizeObserver | undefined

function rowHeight(key: string): number {
  return rowHeights.value[key] ?? ESTIMATED_ROW_HEIGHT
}

const rowOffsets = computed(() => {
  const rows = visibleRows.value
  const offsets = Array.from({ length: rows.length + 1 }, () => 0)
  for (let i = 0; i < rows.length; i++) offsets[i + 1] = offsets[i]! + rowHeight(rows[i]!.key)
  return offsets
})

const totalHeight = computed(() => rowOffsets.value[visibleRows.value.length] ?? 0)

function findStartIndex(top: number): number {
  const offsets = rowOffsets.value
  let lo = 0
  let hi = visibleRows.value.length
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if ((offsets[mid + 1] ?? 0) <= top) lo = mid + 1
    else hi = mid
  }
  return lo
}

const windowRange = computed(() => {
  const count = visibleRows.value.length
  if (!count) return { start: 0, end: 0 }
  const start = Math.max(0, findStartIndex(scrollTop.value) - OVERSCAN)
  let end = start
  const limit = scrollTop.value + Math.max(viewportHeight.value, ESTIMATED_ROW_HEIGHT)
  while (end < count && (rowOffsets.value[end] ?? 0) < limit) end++
  return { start, end: Math.min(count, end + OVERSCAN) }
})

const windowRows = computed(() =>
  visibleRows.value.slice(windowRange.value.start, windowRange.value.end),
)

const offsetY = computed(() => rowOffsets.value[windowRange.value.start] ?? 0)

function onBodyScroll(event: Event) {
  scrollTop.value = (event.target as HTMLElement).scrollTop
}

function bindBody(el: HTMLElement | undefined) {
  bodyObserver?.disconnect()
  bodyObserver = undefined
  if (!el) return
  const apply = () => {
    viewportHeight.value = el.clientHeight
  }
  apply()
  bodyObserver = new ResizeObserver(apply)
  bodyObserver.observe(el)
}

function bindRowEl(key: string, el: unknown) {
  rowObservers.get(key)?.disconnect()
  rowObservers.delete(key)
  if (!(el instanceof HTMLElement)) return
  const apply = () => {
    const height = Math.ceil(el.getBoundingClientRect().height)
    if (height > 0 && rowHeights.value[key] !== height)
      rowHeights.value = { ...rowHeights.value, [key]: height }
  }
  apply()
  const observer = new ResizeObserver(apply)
  observer.observe(el)
  rowObservers.set(key, observer)
}

function resetScroll() {
  scrollTop.value = 0
  if (bodyRef.value) bodyRef.value.scrollTop = 0
}

watch(bodyRef, el => bindBody(el ?? undefined))
watch([keyword, group, sinceFilter, readonlyOnly], () => {
  void nextTick(resetScroll)
})

onBeforeUnmount(() => {
  bodyObserver?.disconnect()
  for (const observer of rowObservers.values()) observer.disconnect()
  rowObservers.clear()
})
// #endregion

// #region 面板操作

// 外部调用打开弹窗；键值页可带当前类型对应的分类
function open(options?: { group?: string }) {
  keyword.value = ''
  group.value = options?.group ?? ''
  sinceFilter.value = ''
  readonlyOnly.value = false
  visible.value = true
}

defineExpose({ open })
// #endregion
</script>

<template>
  <me-dialog
    v-model="visible"
    icon="el-icon-reading"
    :title="t('redisTerminal.commandTitle')"
    width="88vw"
    body-height="72vh">
    <div class="cmd-help">
      <aside class="cmd-help-side">
        <el-input v-model="keyword" :placeholder="t('redisTerminal.keywordHint')" clearable>
          <template #prefix>
            <me-icon icon="el-icon-search" />
          </template>
        </el-input>
        <div class="cmd-help-groups">
          <button
            type="button"
            class="cmd-help-group"
            :class="{ 'is-active': !group }"
            @click="group = ''">
            <span>{{ t('redisTerminal.commandGroupAll') }}</span>
            <span class="cmd-help-count">{{ metaRows.length }}</span>
          </button>
          <button
            v-for="item in groupKeys"
            :key="item"
            type="button"
            class="cmd-help-group"
            :class="{ 'is-active': group === item }"
            @click="group = item">
            <span>{{ groupLabel(item) }}</span>
            <span class="cmd-help-count">{{ groupCounts[item] ?? 0 }}</span>
          </button>
        </div>
      </aside>

      <section class="cmd-help-main">
        <div class="cmd-help-head">
          <span>{{ t('redisTerminal.command') }}</span>
          <span>{{ t('redisTerminal.usage') }}</span>
          <span>{{ t('redisTerminal.summary') }}</span>
        </div>
        <div v-if="visibleRows.length" ref="bodyRef" class="cmd-help-body" @scroll="onBodyScroll">
          <div class="cmd-help-phantom" :style="{ height: `${totalHeight}px` }">
            <div class="cmd-help-window" :style="{ transform: `translateY(${offsetY}px)` }">
              <div
                v-for="row in windowRows"
                :key="row.key"
                class="cmd-help-row"
                :ref="el => bindRowEl(row.key, el)">
                <!-- 命令名为文档链接（路径统一为小写+空格转连字符） -->
                <div class="cmd-help-name">
                  <me-website to="command" :command="row.key" :label="row.key" placement="right" />
                </div>
                <div class="cmd-help-usage">
                  <span>{{ row.usage }}</span>
                  <!-- 悬停行时显示；点击复制该行用法 -->
                  <button
                    type="button"
                    class="cmd-help-copy icon-btn"
                    @click.stop="meCopy(row.usage)"
                    @mousedown.prevent>
                    <me-icon icon="el-icon-document-copy" hint :name="t('copy')" />
                  </button>
                </div>
                <div class="cmd-help-summary">
                  {{ row.summary }}
                  <span v-if="summaryMeta(row)" class="cmd-help-meta">{{ summaryMeta(row) }}</span>
                </div>
              </div>
            </div>
          </div>
        </div>
        <el-empty v-else />
        <div class="cmd-help-footer">
          <span class="cmd-help-total">{{ totalText }}</span>
          <div class="cmd-help-footer-right">
            <el-checkbox v-model="readonlyOnly">{{ t('redisTerminal.readonly') }}</el-checkbox>
            <el-select
              v-model="sinceFilter"
              class="cmd-help-since"
              clearable
              size="small"
              :placeholder="t('redisTerminal.since')">
              <el-option
                v-for="item in sinceFilters"
                :key="item.value"
                :label="item.text"
                :value="item.value" />
            </el-select>
            <me-website to="command" />
            <me-copy-export :data="visibleRows" :columns="exportColumns" export-name="command">
              <me-icon icon="el-icon-more-filled" class="cmd-help-more icon-btn" />
            </me-copy-export>
          </div>
        </div>
      </section>
    </div>
  </me-dialog>
</template>

<style scoped lang="scss">
.cmd-help {
  height: 100%;
  display: flex;
  gap: 12px;
  min-height: 0;
}

.cmd-help-side {
  width: 200px;
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-height: 0;
}

.cmd-help-side :deep(.el-input) {
  height: 32px;
  /* 与下方分类列表滚动条占位对齐 */
  padding-right: 6px;
}

.cmd-help-groups {
  flex: 1;
  min-height: 0;
  overflow: auto;
}

.cmd-help-group {
  width: 100%;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border: none;
  background: none;
  padding: 5px 10px;
  cursor: pointer;
  font-family: inherit;
  font-size: 13px;
  color: var(--el-text-color-regular);
  text-align: left;

  &:hover {
    background: var(--el-fill-color-light);
  }

  &.is-active {
    background: var(--el-color-primary-light-9);
    color: var(--el-color-primary);
    font-weight: 600;
  }
}

.cmd-help-count {
  flex-shrink: 0;
  color: var(--el-text-color-secondary);
  font-weight: 400;
}

.cmd-help-main {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  /* 只把右侧表格下沿往下延，左侧搜索分类不动 */
  align-self: flex-start;
  height: calc(100% + 10px);
  /* 与左侧分类列表同为 13px，避免表格仍停在正文 14px */
  font-size: 13px;
}

.cmd-help-head,
.cmd-help-row {
  display: grid;
  grid-template-columns: 150px minmax(160px, 1.2fr) minmax(180px, 1.5fr);
  gap: 8px;
  padding: 6px;
  align-items: start;
}

.cmd-help-head {
  flex-shrink: 0;
  height: 32px;
  /* 行高和底线仍与左侧搜索对齐；文字靠上 */
  padding-top: 2px;
  padding-bottom: 0;
  align-items: flex-start;
  font-weight: 600;
  color: var(--el-text-color-secondary);
  border-bottom: 1px solid var(--el-border-color-lighter);
}

.cmd-help-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
}

.cmd-help-phantom {
  position: relative;
}

.cmd-help-window {
  position: absolute;
  top: 0;
  right: 0;
  left: 0;
}

.cmd-help-row {
  border-bottom: 1px solid var(--el-border-color-lighter);
  user-select: text;
}

.cmd-help-name {
  font-family: var(--code-font);
  word-break: break-word;

  :deep(.el-link) {
    font-family: var(--code-font);
    font-size: 13px;
    font-weight: 400;
    color: var(--el-color-primary);
    white-space: normal;
    height: auto;
    line-height: 1.45;
  }
}

.cmd-help-usage,
.cmd-help-summary {
  white-space: pre-wrap;
  word-break: break-word;
  line-height: 1.45;
}

.cmd-help-usage {
  position: relative;
  /* 右侧留给复制按钮，避免长用法盖住图标 */
  padding-right: 20px;
  font-family: var(--code-font);
}

.cmd-help-copy {
  /* 固定在用法列右侧；高度跟三列首行一致，图标落在这一行中间，换行时位置不变 */
  position: absolute;
  top: 0;
  right: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: calc(13px * 1.45);
  padding: 0;
  border: none;
  background: none;
  color: var(--el-text-color-placeholder);
  font-size: 14px;
  line-height: 1;
  opacity: 0;
  user-select: none;

  :deep(.icon-main),
  :deep(.el-icon) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
}

.cmd-help-row:hover .cmd-help-copy,
.cmd-help-copy:focus-visible {
  opacity: 0.7;
}

.cmd-help-copy:hover,
.cmd-help-copy:focus-visible {
  opacity: 1;
}

.cmd-help-meta {
  /* 与用法列复制按钮默认可见色一致：placeholder 再乘 0.7 */
  color: var(--el-text-color-placeholder);
  opacity: 0.7;
}

.cmd-help-main :deep(.el-empty) {
  flex: 1;
}

.cmd-help-footer {
  flex-shrink: 0;
  height: 40px;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 0 12px;
  border-top: 1px solid var(--el-border-color-lighter);
  background-color: var(--el-bg-color);
}

.cmd-help-total {
  flex: 1;
  min-width: 0;
}

.cmd-help-footer-right {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;

  .el-checkbox {
    flex-shrink: 0;
    margin-right: 0;
    height: auto;
  }
}

.cmd-help-since {
  /* 小尺寸下放下最长项 Redis 8.12.0 / Valkey 9.2.0，含箭头与内边距 */
  width: 110px;
}

.cmd-help-more {
  font-size: 16px;
  line-height: 1;
}
</style>
