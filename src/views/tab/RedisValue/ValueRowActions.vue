<script setup lang="ts">
// 表格行操作：编辑/查看、删除，以及按类型出现的复制和查询项。具体命令仍由键值页处理。
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import { supportsFieldRowRefresh } from './helpers'

const props = defineProps<{
  type: string
  canEdit: boolean
  canEditRow: boolean
  canDeleteRow: boolean
  canCopyAsCommand: boolean
  pathhashPathList: boolean
}>()

const emit = defineEmits<{
  enterPath: []
  edit: []
  view: []
  vsim: []
  delete: []
  command: [command: string]
}>()

const { t } = useI18n()

const hashType = computed(() => props.type === 'hash')
const listType = computed(() => props.type === 'list')
const arrayType = computed(() => props.type === 'array')
const zsetType = computed(() => props.type === 'zset')
const streamType = computed(() => props.type === 'stream')
const timeseriesType = computed(() => props.type === 'timeseries')
const vectorsetType = computed(() => props.type === 'vectorset')
const topkType = computed(() => props.type === 'topk')
const trieType = computed(() => props.type === 'trie')
const pathhashType = computed(() => props.type === 'pathhash')
</script>

<template>
  <!-- 图标数随只读/流类型变化：3 个两端对齐铺满、2 个均布，避免少量图标挤在一侧 -->
  <div
    class="field-row-actions me-flex"
    :style="{ justifyContent: canDeleteRow || vectorsetType ? 'space-between' : 'space-evenly' }">
    <me-icon
      v-if="pathhashPathList"
      :info="t('redisValue.pathhashEnterPath')"
      icon="el-icon-folder-opened"
      class="icon-btn"
      @click.stop="emit('enterPath')" />
    <me-icon
      v-else-if="canEditRow"
      :info="t('edit')"
      icon="el-icon-edit"
      class="icon-btn"
      @click.stop="emit('edit')" />
    <me-icon
      v-else-if="!pathhashPathList"
      :info="t('view')"
      icon="el-icon-view"
      class="icon-btn"
      @click.stop="emit('view')" />
    <!-- VectorSet：以此元素 VSIM 查询 -->
    <me-icon
      v-if="vectorsetType"
      :info="t('redisValue.vSimTitle')"
      icon="me-icon-rank"
      class="icon-btn"
      @click.stop="emit('vsim')" />
    <!-- 删除（非 VectorSet 保持现有） -->
    <el-popconfirm
      v-if="canDeleteRow && !vectorsetType"
      :hide-after="0"
      :title="t('redisValue.deleteConfirm')"
      @confirm.stop="emit('delete')">
      <template #reference>
        <!-- 确认框在左侧弹出，提示改到上方，避免挡住确认按钮 -->
        <me-icon :info="t('delete')" icon="el-icon-delete" class="icon-btn" placement="top" />
      </template>
    </el-popconfirm>
    <el-dropdown
      trigger="hover"
      placement="bottom-end"
      @command="(cmd: string) => emit('command', cmd)">
      <me-icon icon="el-icon-more-filled" class="icon-btn" />
      <template #dropdown>
        <el-dropdown-menu>
          <el-dropdown-item
            v-if="supportsFieldRowRefresh(type) && !pathhashPathList"
            command="refreshRow">
            <me-icon icon="el-icon-refresh-right" :name="t('redisValue.refreshFieldRow')" />
          </el-dropdown-item>
          <el-dropdown-item v-if="hashType || timeseriesType || pathhashType" command="copyKey">
            <me-icon
              icon="el-icon-document-copy"
              :name="pathhashPathList ? t('fieldAdd.pathhashPath') : t('redisValue.copyKey')" />
          </el-dropdown-item>
          <el-dropdown-item v-if="pathhashPathList && canDeleteRow" command="pathhashSubpaths">
            <me-icon icon="el-icon-delete" :name="t('redisValue.pathhashDeleteSubpaths')" />
          </el-dropdown-item>
          <el-dropdown-item v-if="listType || arrayType" command="copyIndex">
            <me-icon icon="el-icon-document-copy" :name="t('redisValue.copyIndex')" />
          </el-dropdown-item>
          <el-dropdown-item v-if="streamType" command="copyStreamId">
            <me-icon icon="el-icon-document-copy" :name="t('redisValue.copyStreamId')" />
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
            <me-icon icon="el-icon-document-copy" :name="t('redisValue.copyVector')" />
          </el-dropdown-item>
          <el-dropdown-item v-if="vectorsetType" command="copyAttrs">
            <me-icon icon="el-icon-document-copy" :name="t('redisValue.copyAttrs')" />
          </el-dropdown-item>
          <el-dropdown-item v-if="zsetType || trieType" command="copyScore">
            <me-icon
              icon="el-icon-document-copy"
              :name="trieType ? t('redisValue.copyTrieScore') : t('redisValue.copyScore')" />
          </el-dropdown-item>
          <el-dropdown-item v-if="trieType" command="copyPayload">
            <me-icon icon="el-icon-document-copy" :name="t('redisValue.copyTriePayload')" />
          </el-dropdown-item>
          <el-dropdown-item v-if="topkType" command="copyCount">
            <me-icon icon="el-icon-document-copy" :name="t('redisValue.copyTopkCount')" />
          </el-dropdown-item>
          <el-dropdown-item v-if="canCopyAsCommand" command="copyAsCommand">
            <me-icon icon="me-icon-copy-command" :name="t('redisValue.copyAsCommand')" />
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

<style scoped lang="scss">
.field-row-actions {
  .icon-btn {
    font-size: 16px;
  }
}
</style>
