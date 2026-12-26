<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import type { TabName } from '@/utils/app/tabs'

/** 「恢复默认」菜单项的命令值，与页签名不会重名 */
const RESET_COMMAND = 'reset-tabs'

const props = defineProps<{
  availableTabs: TabName[]
  visibleNames: TabName[]
  /** 当前页签栏实际显示的个数；只剩 1 个时该项不能取消 */
  paneCount: number
  isDefaultVisible: boolean
  icons: Record<TabName, string>
}>()

const { t } = useI18n()

function isVisible(name: TabName): boolean {
  return props.visibleNames.includes(name)
}

/** 只剩一个页签时不允许取消，保证页签栏不空 */
function isOnlyVisible(name: TabName): boolean {
  return isVisible(name) && props.paneCount <= 1
}
</script>

<template>
  <el-dropdown-item
    v-for="name in availableTabs"
    :key="name"
    :command="name"
    :disabled="isOnlyVisible(name)">
    <me-icon :icon="icons[name]" :name="t('tabMain.' + name)" />
    <me-icon v-if="isVisible(name)" icon="el-icon-check" class="tab-menu-check" />
  </el-dropdown-item>
  <el-dropdown-item divided :command="RESET_COMMAND" :disabled="isDefaultVisible">
    <me-icon icon="el-icon-refresh-left" :name="t('tabMain.resetVisible')" />
  </el-dropdown-item>
</template>

<style scoped lang="scss">
// 已显示的页签在菜单里打勾，靠右对齐；文字较长时也能与名称留出间距
.tab-menu-check {
  margin-left: auto;
  padding-left: 8px;
  color: var(--el-color-primary);
}
</style>
