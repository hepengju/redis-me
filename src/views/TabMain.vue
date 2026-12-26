<script setup lang="ts">
import {
  computed,
  inject,
  onMounted,
  onUnmounted,
  useTemplateRef,
  watch,
  type Component,
} from 'vue'

import { shareProvideKey } from '@/types/me-interface'
import {
  DEFAULT_TABS_VISIBLE,
  TAB_NAMES,
  isTabAvailable,
  isTabName,
  normalizeTabsVisible,
  resolveTabsVisible,
  type TabAvailabilityCtx,
  type TabName,
} from '@/utils/app/tabs'
import { isConnMinimalMode } from '@/utils/conn'
import RedisACL from '@/views/tab/RedisACL/index.vue'
import RedisChart from '@/views/tab/RedisChart.vue'
import RedisClient from '@/views/tab/RedisClient.vue'
import RedisConfig from '@/views/tab/RedisConfig.vue'
import RedisInfo from '@/views/tab/RedisInfo/index.vue'
import RedisMemory from '@/views/tab/RedisMemory.vue'
import RedisMonitor from '@/views/tab/RedisMonitor.vue'
import RedisNotify from '@/views/tab/RedisNotify.vue'
import RedisPubsub from '@/views/tab/RedisPubsub.vue'
import RedisSearch from '@/views/tab/RedisSearch.vue'
import RedisSlow from '@/views/tab/RedisSlow.vue'
import RedisTerminal from '@/views/tab/RedisTerminal.vue'
import RedisValue from '@/views/tab/RedisValue/index.vue'
import RedisWorkbench from '@/views/tab/RedisWorkbench.vue'
import TabVisibleMenu from '@/views/TabVisibleMenu.vue'

const share = inject(shareProvideKey)!

/** 「恢复默认」菜单项的命令值，与页签名不会重名 */
const RESET_COMMAND = 'reset-tabs'

const moreDropdownRef = useTemplateRef<{ handleClose: () => void }>('moreDropdownRef')
const tabContextRef = useTemplateRef<{ showMenu: (e: MouseEvent) => void; closeMenu: () => void }>(
  'tabContextRef',
)
const tabWrapRef = useTemplateRef<HTMLElement>('tabWrapRef')
let tabHeader: HTMLElement | null = null

/** 页签注册表：键值/信息不 lazy（切连接后立即要可见），其余首次进入再挂载 */
const TAB_META: Record<TabName, { icon: string; component: Component; lazy?: boolean }> = {
  info: { icon: 'el-icon-info-filled', component: RedisInfo },
  value: { icon: 'me-icon-table', component: RedisValue },
  terminal: { icon: 'me-icon-terminal', component: RedisTerminal, lazy: true },
  memory: { icon: 'me-icon-memory', component: RedisMemory, lazy: true },
  slow: { icon: 'me-icon-slow', component: RedisSlow, lazy: true },
  pubsub: { icon: 'me-icon-pubsub', component: RedisPubsub, lazy: true },
  chart: { icon: 'el-icon-data-line', component: RedisChart, lazy: true },
  acl: { icon: 'el-icon-user', component: RedisACL, lazy: true },
  config: { icon: 'el-icon-set-up', component: RedisConfig, lazy: true },
  search: { icon: 'el-icon-search', component: RedisSearch, lazy: true },
  workbench: { icon: 'el-icon-edit-pen', component: RedisWorkbench, lazy: true },
  client: { icon: 'me-icon-conn', component: RedisClient, lazy: true },
  notify: { icon: 'el-icon-bell', component: RedisNotify, lazy: true },
  monitor: { icon: 'el-icon-view', component: RedisMonitor, lazy: true },
}

/** 下拉菜单用的图标表，与页签栏同一套 */
const TAB_ICONS = Object.fromEntries(TAB_NAMES.map(name => [name, TAB_META[name].icon])) as Record<
  TabName,
  string
>

/** 可用性：极简模式只留键值/终端/工作台；其余按 INFO / ACL / RediSearch / MEMORY USAGE 能力位 */
const ctx = computed<TabAvailabilityCtx>(() => ({
  minimal: isConnMinimalMode(share.conn),
  infoSupported: share.capabilities.infoSupported,
  searchSupported: share.capabilities.redisSearchSupported,
  memorySupported: share.capabilities.memoryUsageSupported,
  aclSupported: share.capabilities.aclSupported,
}))

/** 可见集合持久化在全局设置里；渲染顺序统一按注册顺序（与下拉菜单一致），集合只决定开关 */
const visibleNames = computed(() => resolveTabsVisible(meTauri.settings.tabsVisible))

/** 「更多页签」菜单：按注册顺序列出可用页签，勾选只切换对号，项的位置不随勾选变化 */
const availableTabs = computed(() => TAB_NAMES.filter(name => isTabAvailable(name, ctx.value)))

/** 页签栏：可见且当前连接可用的页签；全不可用时兜底第一个可用页签，避免页签栏空白 */
const paneTabs = computed(() => {
  const list = availableTabs.value.filter(name => visibleNames.value.includes(name))
  return list.length ? list : availableTabs.value.slice(0, 1)
})

function isVisible(name: TabName): boolean {
  return visibleNames.value.includes(name)
}

/** 当前已是默认集合时「恢复默认」置灰 */
const isDefaultVisible = computed(
  () =>
    visibleNames.value.length === DEFAULT_TABS_VISIBLE.length &&
    visibleNames.value.every((name, index) => name === DEFAULT_TABS_VISIBLE[index]),
)

function setVisible(list: TabName[]): void {
  meTauri.settings.tabsVisible = normalizeTabsVisible(list, DEFAULT_TABS_VISIBLE)
}

/** 恢复默认页签集合；当前页签被隐藏时由 paneTabs 的 watch 落到第一个页签 */
function resetTabs(): void {
  if (isDefaultVisible.value) return
  setVisible([...DEFAULT_TABS_VISIBLE])
}

/** 更多页签菜单：未显示则加入可见集合并切过去，已显示则从可见集合移除 */
function onTabMenuCommand(command: string | number | object): void {
  if (command === RESET_COMMAND) {
    resetTabs()
    return
  }
  if (!isTabName(command) || !isTabAvailable(command, ctx.value)) return
  if (!isVisible(command)) {
    setVisible([...visibleNames.value, command])
    share.tabName = command
    return
  }
  const list = paneTabs.value
  if (list.length <= 1) return
  // 隐藏当前页签时切到左邻，无左邻取右邻
  const idx = list.indexOf(command)
  // 基于可见集合而不是页签栏：可见集合里可能还有当前连接用不上的页签（如连了无 INFO 权限的服务），必须保留
  setVisible(visibleNames.value.filter(name => name !== command))
  if (share.tabName === command) {
    const remain = list.filter(name => name !== command)
    share.tabName = remain[Math.max(0, idx - 1)] ?? 'value'
  }
}

// 跨页跳转（值区创建索引、搜索点键、内存/工作台回键值、信息页 openTab）目标未显示时自动打开
watch(
  () => share.tabName,
  name => {
    if (!isTabName(name)) return
    if (!isTabAvailable(name, ctx.value)) {
      // 目标页签当前连接用不上（跳转入口的能力位条件漏判）：回落到第一个页签，不让页签区空白
      share.tabName = paneTabs.value[0] ?? 'value'
      return
    }
    if (!visibleNames.value.includes(name)) setVisible([...visibleNames.value, name])
  },
)

// 能力或可见集合变化后当前页签被过滤掉时，落到第一个页签
watch(
  paneTabs,
  list => {
    if (!list.some(name => name === share.tabName)) share.tabName = list[0] ?? 'value'
  },
  { immediate: true },
)

/** 页签栏右键：只认顶栏这一行（含页签、空白、滚动箭头、更多按钮）；信息页内部页签不抢 */
function onTabBarContextMenu(e: MouseEvent): void {
  const el = e.target
  if (!(el instanceof Element)) return
  const header = el.closest('.el-tabs__header')
  // 信息页内部还有一层 el-tabs，不能把内层页签栏当成顶栏
  const onMainHeader = !!header?.parentElement?.classList.contains('redis-tab')
  if (!onMainHeader && !el.closest('.tab-menu-entry')) return
  moreDropdownRef.value?.handleClose()
  tabContextRef.value?.showMenu(e)
}

/** 横向页签只认 deltaX；普通鼠标滚轮是 deltaY，转成横向事件交给 EP 自己滚 */
function onTabBarWheel(e: WheelEvent): void {
  if (e.shiftKey || e.deltaX || !e.deltaY) return
  const nav = tabHeader?.querySelector('.el-tabs__nav')
  if (!(nav instanceof HTMLElement)) return
  e.preventDefault()
  nav.dispatchEvent(new WheelEvent('wheel', { deltaX: e.deltaY, bubbles: true }))
}

onMounted(() => {
  tabHeader = tabWrapRef.value?.querySelector('.redis-tab > .el-tabs__header') ?? null
  tabHeader?.addEventListener('wheel', onTabBarWheel, { passive: false })
})
onUnmounted(() => {
  tabHeader?.removeEventListener('wheel', onTabBarWheel)
})
</script>

<template>
  <div ref="tabWrapRef" class="redis-tab-wrap" @contextmenu="onTabBarContextMenu">
    <el-tabs v-model="share.tabName" class="redis-tab">
      <me-tab-pane
        v-for="name in paneTabs"
        :key="name"
        :name
        :icon="TAB_META[name].icon"
        :lazy="TAB_META[name].lazy">
        <component :is="TAB_META[name].component" />
      </me-tab-pane>
    </el-tabs>

    <!-- 页签按需显示：勾选即显示并切换，取消即隐藏；页签多时可滚动 -->
    <el-dropdown
      ref="moreDropdownRef"
      class="tab-menu-entry"
      trigger="click"
      placement="bottom-end"
      max-height="70vh"
      :hide-on-click="false"
      @command="onTabMenuCommand">
      <button type="button" class="tab-menu-btn">
        <me-icon icon="el-icon-more-filled" />
      </button>
      <template #dropdown>
        <el-dropdown-menu>
          <TabVisibleMenu
            :available-tabs="availableTabs"
            :visible-names="visibleNames"
            :pane-count="paneTabs.length"
            :is-default-visible="isDefaultVisible"
            :icons="TAB_ICONS" />
        </el-dropdown-menu>
      </template>
    </el-dropdown>

    <!-- 页签栏右键与「更多」同一份菜单，跟鼠标位置弹出；勾选后保持展开便于连点 -->
    <me-context
      ref="tabContextRef"
      class="tab-context-menu"
      :hide-on-click="false"
      max-height="70vh"
      @handle-command="onTabMenuCommand">
      <TabVisibleMenu
        :available-tabs="availableTabs"
        :visible-names="visibleNames"
        :pane-count="paneTabs.length"
        :is-default-visible="isDefaultVisible"
        :icons="TAB_ICONS" />
    </me-context>
  </div>
</template>

<style scoped lang="scss">
.redis-tab-wrap {
  position: relative;
  height: 100%;
  // 页签文字、箭头、「更多」共用这一档上移，改一处即可
  --tab-shift: -4px;
}

// MeContext 根节点是 el-dropdown，默认在文档流里；页签区已是 100% 高，再占一点就会撑出右侧滚动条
.tab-context-menu {
  position: absolute;
  width: 0;
  height: 0;
  overflow: hidden;
}

.redis-tab {
  // border: 1px solid var(--el-border-color);
  // border-radius: var(--el-border-radius-base);
  padding: 0 5px 0 3px;

  height: 100%;

  :deep(.el-tab-pane) {
    height: 100%;
  }

  :deep(.el-tabs__item) {
    height: 32px;
    padding: 0 12px;
  }

  // 钉住文字行盒，避免中英文高度不同带动图标上下跳；16px 比 14px 字号多留一点，免得微软雅黑被裁
  :deep(.el-tabs__item .icon-label) {
    height: 16px;
    line-height: 16px;
  }

  :deep(.el-tabs__item .icon-main) {
    transform: translateY(var(--tab-shift));
  }

  :deep(.el-tabs__header) {
    margin: 0 0 10px;
    height: 32px;
  }

  // EP 的 nav-wrap 内置 margin-bottom:-1px，会让右列内容顶边比左列高 1px；归零后左右对齐。
  // 右侧留出 30px 给「更多页签」入口，宽度不够时 EP 的左右箭头停在入口左侧，不会钻到按钮下面
  :deep(.el-tabs__nav-wrap) {
    margin-bottom: 0;
    margin-right: 30px;
  }

  // 箭头与 32px 页签同高，内部 flex 居中，避免 line-height 把图标压偏
  :deep(.el-tabs__nav-prev),
  :deep(.el-tabs__nav-next) {
    top: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    height: 32px;
    font-size: 14px;
    transform: translateY(var(--tab-shift));
  }
}

// 22px 按钮在 32px 行内居中后再跟上移量
.tab-menu-entry {
  position: absolute;
  top: calc(5px + var(--tab-shift));
  right: 5px;
}

.tab-menu-btn {
  display: flex;
  align-items: center;
  justify-content: center;

  width: 22px;
  height: 22px;
  padding: 0;
  border: none;
  border-radius: 4px;
  background: transparent;
  color: var(--el-text-color-secondary);
  cursor: pointer;

  &:hover {
    background: var(--el-fill-color-light);
    color: var(--el-color-primary);
  }
}
</style>
