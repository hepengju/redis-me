<script setup lang="ts">
// 新建键 / 新增字段时，各类型自己的创建参数和写入选项。提交仍由 FieldAdd 统一处理。
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import { isBloomType } from '@/utils/redis/bloom'
import { isCmsType, isCuckooType, isTdigestType } from '@/utils/redis/sketch'

const props = defineProps<{
  form: {
    mode: string
    type: string
    pathhashPath: string
    trieIncr: boolean
    cuckooNx: boolean
    bloomErrorRate: number | null
    bloomCapacity: number | null
    bloomExpandable: boolean
    cuckooCapacity: number | null
    cmsWidth: number | null
    cmsDepth: number | null
    tdigestCompression: number | null
    topkK: number | null
  }
}>()

const { t } = useI18n()
const bloomType = computed(() => isBloomType(props.form.type))
const cuckooType = computed(() => isCuckooType(props.form.type))
const cmsType = computed(() => isCmsType(props.form.type))
const tdigestType = computed(() => isTdigestType(props.form.type))
const topkType = computed(() => props.form.type === 'topk')
const trieType = computed(() => props.form.type === 'trie')
const pathhashType = computed(() => props.form.type === 'pathhash')
</script>

<template>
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
  <el-form-item :label="t('fieldAdd.topkK')" prop="topkK" v-if="form.mode === 'key' && topkType">
    <el-input-number
      v-model="form.topkK"
      :controls="false"
      :min="1"
      :precision="0"
      align="left"
      style="width: 100%" />
  </el-form-item>
</template>

<style scoped lang="scss">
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
// 与同行输入框同高，文字在勾选框右侧
.bloom-expandable {
  height: 32px;
}
</style>
