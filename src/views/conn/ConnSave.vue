<script setup lang="ts">
// #region 导入
import { ElLoading, ElMessage, type FormItemRule } from 'element-plus'
import { cloneDeep } from 'lodash'
import { nanoid } from 'nanoid'
import { computed, inject, nextTick, reactive, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import { shareProvideKey, type UiConn } from '@/types/me-interface'
import type { SystemProxyDetect } from '@/types/tauri-specta'
import {
  meCommands,
  meCommandsQuiet,
  PREDEFINE_COLORS,
  meRandomString,
  meOk,
  meErr,
  meCopy,
} from '@/utils/app/util'
import { buildRedisUrl, isUnixNetwork } from '@/utils/conn'
import {
  getConnCommandMap,
  getConnGroup,
  getConnKeySeparator,
  getConnProtocol,
  getConnUiMode,
  normalizeGroupName,
  setConnCommandMap,
  setConnGroup,
  setConnKeySeparator,
  setConnProtocol,
  setConnUiMode,
  type ConnProtocol,
} from '@/utils/conn'
import { DEFAULT_PROXY_OPTION, DEFAULT_SSL_OPTION } from '@/utils/conn/conn-compat'
const { t } = useI18n()
// #endregion

// #region 核心状态

// 与 me-icon 默认 showAfter 一致
const tipShowAfter = 1000

const emit = defineEmits(['success', 'closed'])

// 表单和校验规则
const form = reactive({
  id: '',
  name: '',

  host: '',
  port: 6379,
  network: 'tcp',
  socketPath: '',
  username: '',
  password: '',
  db: 0,

  readonly: false,
  color: '#409eff',

  // 集群模式
  cluster: false,

  // SSL连接
  ssl: false,
  sslOption: { ...DEFAULT_SSL_OPTION },

  // 哨兵模式
  sentinel: false,
  sentinelOption: { masterName: '', masterUsername: '', masterPassword: '' },

  // SSH隧道
  ssh: false,
  sshOption: {
    host: '',
    port: 22,
    loginType: 'pwd', // pwd 密码, pkfile 私钥文件, agent 本机 SSH Agent
    username: '',
    password: '',
    pkfile: '', // 私钥文件
    passphrase: '', // 私钥密码
  },

  proxy: false,
  proxyOption: { ...DEFAULT_PROXY_OPTION },

  // 其他元信息补充（db 别名等）；复制时仅保留分组
  meta: {
    // 数据库别名
    // db0: '会话登录'
    // 未来的其他扩展
  },
})

const isUnix = computed(() => isUnixNetwork(form.network))
const canDial = computed(() =>
  isUnix.value ? !!form.socketPath.trim() : !!(form.host && form.port),
)

const rules = {
  // 地址行标了 required。规则自身也带 required，否则 Element Plus 会再补一条无文案规则，
  // 输入变更（退格清空）时显示英文 "host/socketPath is required"，失焦才是下面的中文。
  host: [
    {
      required: true,
      trigger: ['blur', 'change'],
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (!isUnix.value && !value) callback(new Error(t('conn.nameRequired')))
        else callback()
      },
    },
  ],
  port: [
    {
      trigger: 'blur',
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (!isUnix.value && !value) callback(new Error(t('conn.portRequired')))
        else callback()
      },
    },
  ],
  socketPath: [
    {
      required: true,
      trigger: ['blur', 'change'],
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (!isUnix.value) {
          callback()
          return
        }
        if (!String(value ?? '').trim()) callback(new Error(t('conn.socketPathRequired')))
        else callback()
      },
    },
    {
      trigger: 'blur',
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (!isUnix.value) {
          callback()
          return
        }
        const path = String(value ?? '').trim()
        if (path && !path.startsWith('/')) callback(new Error(t('conn.socketPathAbs')))
        else callback()
      },
    },
  ],
  'sshOption.host': [
    {
      required: true,
      message: t('conn.sshOption.hostRequired'),
      trigger: 'blur',
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (form.ssh && !value) {
          callback(new Error(t('conn.sshOption.hostRequired')))
        } else {
          callback()
        }
      },
    },
  ],
  'sshOption.port': [
    {
      required: true,
      message: t('conn.sshOption.portRequired'),
      trigger: 'blur',
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (form.ssh && !value) {
          callback(new Error(t('conn.sshOption.portRequired')))
        } else {
          callback()
        }
      },
    },
  ],
  'sshOption.username': [
    {
      required: true,
      message: t('conn.sshOption.usernameRequired'),
      trigger: 'blur',
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (form.ssh && !value) {
          callback(new Error(t('conn.sshOption.usernameRequired')))
        } else {
          callback()
        }
      },
    },
  ],
  'sshOption.password': [
    {
      required: true,
      message: t('conn.sshOption.passwordRequired'),
      trigger: 'blur',
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (form.ssh && form.sshOption.loginType === 'pwd' && !value) {
          callback(new Error(t('conn.sshOption.passwordRequired')))
        } else {
          callback()
        }
      },
    },
  ],
  'sshOption.pkfile': [
    {
      required: true,
      message: t('conn.sshOption.pkfileRequired'),
      trigger: 'blur',
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (form.ssh && form.sshOption.loginType === 'pkfile' && !value) {
          callback(new Error(t('conn.sshOption.pkfileRequired')))
        } else {
          callback()
        }
      },
    },
  ],
  'proxyOption.host': [
    {
      trigger: 'blur',
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (form.proxy && form.proxyOption.proxyMode === 'manual' && !value) {
          callback(new Error(t('conn.proxyOption.hostRequired')))
        } else {
          callback()
        }
      },
    },
  ],
  'proxyOption.port': [
    {
      trigger: 'blur',
      validator: (
        _rule: FormItemRule,
        value: unknown,
        callback: (error?: string | Error) => void,
      ) => {
        if (form.proxy && form.proxyOption.proxyMode === 'manual' && !value) {
          callback(new Error(t('conn.proxyOption.portRequired')))
        } else {
          callback()
        }
      },
    },
  ],
}
// #endregion

// #region 面板操作

// 外部打开对话框
defineExpose({ open })
const visible = ref(false)
const mode = ref('add')
function open(modeValue: 'add' | 'edit', data?: UiConn) {
  visible.value = true
  mode.value = modeValue
  if (data) {
    const newData = cloneDeep(data)
    // 新增时给了数据，则是复制连接。id / name 重置；meta 仅保留分组（同组复制）
    if (modeValue === 'add') {
      newData.id = nanoid()
      newData.name = data.name + '-' + t('copy')
      const group = getConnGroup(newData)
      newData.meta = {}
      setConnGroup(newData, group)
    }
    // 集群与哨兵互斥；历史数据若同时为真，与后端建连一致：按集群处理
    if (newData.cluster && newData.sentinel) {
      newData.sentinel = false
    }
    if (newData.ssh && newData.proxy) newData.proxy = false
    Object.assign(form, newData)
    // 旧连接没有 network；套接字与集群 / 哨兵 / SSL / 代理互斥，SSH 保留
    form.network = isUnixNetwork(newData.network) ? 'unix' : 'tcp'
    form.socketPath = typeof newData.socketPath === 'string' ? newData.socketPath : ''
    if (form.network === 'unix') {
      form.cluster = false
      form.sentinel = false
      form.ssl = false
      form.proxy = false
    }
    form.proxy = !!form.proxy
    form.proxyOption = { ...DEFAULT_PROXY_OPTION, ...form.proxyOption }
    form.sslOption = { ...DEFAULT_SSL_OPTION, ...form.sslOption }
    if (typeof form.sslOption.insecure !== 'boolean') form.sslOption.insecure = true
    form.sslOption.sni = typeof form.sslOption.sni === 'string' ? form.sslOption.sni.trim() : ''
  }
}

// 提交表单
const share = inject(shareProvideKey)!
const formRef = useTemplateRef('formRef')
function submit() {
  formRef.value.validate((valid: boolean) => {
    if (!valid) return
    // db 未填时默认赋值 0
    if (form.db == null) form.db = 0
    if (mode.value === 'add') {
      form.id = nanoid()
      autoGenName()
      share.connList.push(form)
      meOk(t('addOk'))
      emit('success', form, mode.value)
    } else if (mode.value === 'edit') {
      autoGenName()
      const conn = share.connList.filter(c => c.id === form.id)[0]
      Object.assign(conn, cloneDeep(form))
      meOk(t('editOk'))
      emit('success', form, mode.value)
    }
    visible.value = false
  })
}

// 自动生成名称
function autoGenName() {
  if (!form.name) {
    form.name = isUnix.value ? form.socketPath : form.host + ':' + form.port
  }

  if (share.connList.find(c => c.name === form.name && c.id !== form.id)) {
    form.name += ' (' + meRandomString(3) + ')'
  }
}

/**
 * 主机输入框粘贴解析：自动提取连接信息。
 * 支持 unix://、redis+unix://、redis[s]://、host:port、[IPv6]:port。
 */
/** 粘贴 unix:// 或 redis+unix:// 时切到套接字，并清掉不能一起用的模式。 */
function applyUnixPaste(text: string, e: ClipboardEvent): boolean {
  if (!/^(?:unix|redis\+unix|valkey\+unix):\/\//i.test(text)) return false
  let url: URL
  try {
    url = new URL(text)
  } catch {
    return false
  }
  const path = decodeURIComponent(url.pathname || '')
  if (!path.startsWith('/')) return false
  e.preventDefault()
  form.network = 'unix'
  form.socketPath = path
  form.cluster = false
  form.sentinel = false
  form.ssl = false
  form.proxy = false
  const user =
    url.searchParams.get('user') || (url.username ? decodeURIComponent(url.username) : '')
  const pass =
    url.searchParams.get('pass') || (url.password ? decodeURIComponent(url.password) : '')
  if (user) form.username = user
  if (pass) form.password = pass
  const dbRaw = url.searchParams.get('db')
  if (dbRaw) {
    const db = Number(dbRaw)
    if (Number.isInteger(db) && db >= 0) form.db = db
  }
  const protocol = (url.searchParams.get('protocol') || '').toLowerCase()
  if (protocol === 'resp3' || protocol === '3') setConnProtocol(form as UiConn, 'resp3')
  return true
}

function onHostPaste(e: ClipboardEvent): void {
  const text = e.clipboardData?.getData('text')?.trim()
  if (!text) return
  if (applyUnixPaste(text, e)) return

  // 完整 URL 解析
  if (/^rediss?:\/\//i.test(text)) {
    try {
      const url = new URL(text)
      const isSsl = url.protocol === 'rediss:'
      let host = url.hostname
      if (host.startsWith('[') && host.endsWith(']')) host = host.slice(1, -1)
      const port = url.port ? Number(url.port) : isSsl ? 6379 : 6379
      if (!Number.isInteger(port) || port < 1 || port > 65535) return
      e.preventDefault()
      form.network = 'tcp'
      form.host = host
      form.port = port
      if (url.username) form.username = decodeURIComponent(url.username)
      if (url.password) form.password = decodeURIComponent(url.password)
      form.ssl = isSsl
      const dbStr = url.pathname.replace(/^\//, '')
      if (dbStr) {
        const db = Number(dbStr)
        if (Number.isInteger(db) && db >= 0) form.db = db
      }
      return
    } catch {
      return
    }
  }

  // 简单 host:port 格式（含 [IPv6]:port）
  let hostPart = text
  let portPart = ''
  if (text.startsWith('[')) {
    const closeBracket = text.indexOf(']')
    if (closeBracket === -1) return
    hostPart = text.slice(1, closeBracket)
    if (text[closeBracket + 1] === ':') portPart = text.slice(closeBracket + 2)
    else if (text.length > closeBracket + 1) return
  } else {
    const lastColon = text.lastIndexOf(':')
    if (lastColon <= 0) return
    hostPart = text.slice(0, lastColon)
    portPart = text.slice(lastColon + 1)
  }
  if (!portPart) {
    e.preventDefault()
    form.network = 'tcp'
    form.host = hostPart
    return
  }
  const port = Number(portPart)
  if (!Number.isInteger(port) || port < 1 || port > 65535) return
  e.preventDefault()
  form.network = 'tcp'
  form.host = hostPart
  form.port = port
}

// 根据当前表单生成 Redis URL（便于复制）
const redisUrl = computed(() =>
  buildRedisUrl({
    host: form.host,
    port: form.port,
    username: form.username,
    password: form.password,
    ssl: form.ssl,
    db: form.db,
    protocol: getConnProtocol(form as UiConn),
    network: form.network,
    socketPath: form.socketPath,
  }),
)

// 测试连接：整弹窗 loading，避免按钮变宽挤动底栏
function testConn() {
  formRef.value.validate(async (valid: boolean) => {
    if (!valid) return
    // db 未填时默认赋值 0
    if (form.db == null) form.db = 0
    const target = document.querySelector('.el-dialog.conn-save-dialog') as HTMLElement | null
    const loadingInstance = ElLoading.service({ target: target || undefined, lock: true })
    try {
      await meCommands.testConn(form)
      meOk(t('conn.testOk'))
    } finally {
      loadingInstance.close()
    }
  })
}

// 哨兵模式获取 master 名称（与 `meCommands.masters` 返回项一致：string 键值）
const masters = ref<Record<string, string>[]>([])
async function autoDiscover(alert: boolean = false) {
  // db 未填时默认赋值 0
  if (form.db == null) form.db = 0
  try {
    masters.value = await meCommandsQuiet.masters(form)
    if (!form.sentinelOption.masterName && masters.value.length > 0) {
      form.sentinelOption.masterName = masters.value[0].name
    }

    if (alert) {
      meOk(t('conn.autoDiscoverOk', { count: masters.value.length }, masters.value.length))
    }
  } catch (e: unknown) {
    masters.value = []
    if (alert) {
      meErr(e instanceof Error ? e : String(e), t('error'))
    }
  }
}

/** 切到 Unix 时关掉不能一起用的模式。SSH 保留。切换本身不报校验。 */
function onNetworkChange(val: string | number | boolean) {
  if (val === 'unix') {
    form.cluster = false
    form.sentinel = false
    form.ssl = false
    form.proxy = false
  }
  // 点击分段器会让地址框失焦，表单项 prop 也跟着换，这两下都会带出校验
  const clearAddr = () => formRef.value?.clearValidate(['host', 'port', 'socketPath'])
  clearAddr()
  nextTick(clearAddr)
}

/** 集群 / 哨兵互斥：勾选其一则取消另一项 */
function onClusterChange(val: string | number | boolean) {
  if (val) form.sentinel = false
}
function onSentinelChange(val: string | number | boolean) {
  if (val) form.cluster = false
}

watch(
  () => [form.ssh, form.proxy] as const,
  (curr, prev) => {
    if (!curr[0] || !curr[1]) return
    ElMessage.warning(t('conn.sshProxyMutex'))
    if (prev && curr[0] !== prev[0]) form.ssh = false
    else form.proxy = false
  },
)

const systemProxy = ref<SystemProxyDetect | null>(null)
const systemProxyDetecting = ref(false)
let systemProxyDetectSeq = 0
watch(
  () => [form.proxy, form.proxyOption.proxyMode] as const,
  async ([proxy, mode]) => {
    if (!proxy || mode !== 'system') {
      systemProxyDetectSeq++
      systemProxy.value = null
      systemProxyDetecting.value = false
      return
    }
    const seq = ++systemProxyDetectSeq
    systemProxyDetecting.value = true
    systemProxy.value = null
    try {
      const result = await meCommands.detectSystemProxy()
      if (seq !== systemProxyDetectSeq) return
      systemProxy.value = result
    } catch {
      if (seq !== systemProxyDetectSeq) return
      systemProxy.value = {
        found: false,
        source: 'none',
        proxyType: '',
        host: '',
        port: 0,
        hasAuth: false,
      }
    } finally {
      if (seq === systemProxyDetectSeq) systemProxyDetecting.value = false
    }
  },
)

const systemProxyHint = computed(() => {
  if (systemProxyDetecting.value || !systemProxy.value) return t('conn.proxyDetecting')
  const d = systemProxy.value
  if (!d.found) return t('conn.proxyDetectNone')
  const source =
    d.source === 'windows'
      ? t('conn.proxySourceWindows')
      : d.source === 'macos'
        ? t('conn.proxySourceMacos')
        : t('conn.proxySourceEnv')
  const key = d.hasAuth ? 'conn.proxyDetectFoundAuth' : 'conn.proxyDetectFound'
  return t(key, { type: d.proxyType.toUpperCase(), host: d.host, port: d.port, source })
})

const proxyTypeIsSocks = computed(
  () => form.proxyOption.proxyType === 'socks5' || form.proxyOption.proxyType === 'socks5h',
)

// 哨兵模式自动发现
watch(
  () => form.sentinel,
  (newValue: boolean, _oldValue: boolean) => {
    if (newValue) {
      autoDiscover()
    }
  },
)

watch(
  () => form.sentinelOption.masterName,
  (newValue: string | undefined, _oldValue: string | undefined) => {
    if (newValue === undefined) {
      form.sentinelOption.masterName = ''
    }
  },
)
// #endregion

// #region 计算属性

// 名称旁始终可选分组，值写入 form.meta.group
const connGroups = computed(() => {
  const list = meTauri.settings.connGroups
  return Array.isArray(list) ? list.map(normalizeGroupName).filter(Boolean) : []
})

// 下拉选项 = 已登记分组 + 当前连接所属分组（避免仅存在于 meta 时分组名不可选）
const connGroupOptions = computed(() => {
  const set = new Set(connGroups.value)
  const current = getConnGroup(form as UiConn)
  if (current) set.add(current)
  return [...set]
})

const connGroup = computed({
  get: () => getConnGroup(form as UiConn),
  set: (v: string) => setConnGroup(form as UiConn, v),
})

const connMinimal = computed({
  get: () => getConnUiMode(form as UiConn) === 'minimal',
  set: (v: boolean) => setConnUiMode(form as UiConn, v ? 'minimal' : 'normal'),
})

// 高级选项：键分隔符（meta.keySeparator）+ 通信协议（meta.protocol）+ CONFIG 命令映射（meta.commandMap）
const advancedVisible = ref(false)
const advancedForm = reactive({
  keySeparator: ':',
  protocol: 'resp2' as ConnProtocol,
  configMapped: '',
})

function openAdvanced() {
  advancedForm.keySeparator = getConnKeySeparator(form as UiConn)
  advancedForm.protocol = getConnProtocol(form as UiConn)
  advancedForm.configMapped = getConnCommandMap(form as UiConn).config ?? ''
  advancedVisible.value = true
}

function applyAdvanced() {
  setConnKeySeparator(form as UiConn, advancedForm.keySeparator)
  setConnProtocol(form as UiConn, advancedForm.protocol)
  const mapped = advancedForm.configMapped.trim()
  setConnCommandMap(form as UiConn, mapped ? { config: mapped } : {})
  advancedVisible.value = false
}
// #endregion
</script>

<template>
  <el-dialog
    class="conn-save-dialog"
    :title="mode === 'add' ? t('conn.addConn') : t('conn.editConn')"
    @closed="emit('closed')"
    draggable
    v-model="visible"
    :width="t('conn.dialogWidth')"
    :close-on-click-modal="false"
    :close-on-press-escape="false"
    append-to-body
    destroy-on-close
    align-center>
    <el-form
      ref="formRef"
      :model="form"
      :rules="rules"
      label-position="right"
      :label-width="t('conn.labelWidth')">
      <!-- 连接名称与分组并排 -->
      <el-row :gutter="24">
        <el-col :span="24">
          <el-form-item :label="t('conn.name')" prop="name">
            <div class="conn-name-row">
              <el-input
                v-model.trim="form.name"
                :placeholder="t('conn.nameHint')"
                clearable
                class="conn-name-input" />
              <el-select
                v-model="connGroup"
                clearable
                :placeholder="t('conn.ungrouped')"
                class="conn-name-group-select">
                <el-option :label="t('conn.ungrouped')" value="" />
                <el-option v-for="g in connGroupOptions" :key="g" :label="g" :value="g" />
              </el-select>
            </div>
          </el-form-item>
        </el-col>
      </el-row>

      <!-- TCP：主机拉满，端口贴在后面且不占标签。Unix：这一行整段是路径 -->
      <div class="conn-addr-row">
        <el-form-item class="conn-addr-main" required :prop="isUnix ? 'socketPath' : 'host'">
          <template #label>
            <el-tooltip
              v-if="isUnix"
              placement="top"
              raw-content
              :show-after="tipShowAfter"
              :content="t('conn.socketPathTip')">
              <span>{{ t('conn.socketPath') }}</span>
            </el-tooltip>
            <span v-else>{{ t('conn.host') }}</span>
          </template>
          <div class="conn-addr-line">
            <el-segmented
              v-model="form.network"
              :validate-event="false"
              :options="[
                { label: 'TCP', value: 'tcp' },
                { label: 'Unix', value: 'unix' },
              ]"
              @change="onNetworkChange" />
            <me-file-input
              v-if="isUnix"
              v-model="form.socketPath"
              placeholder="/var/run/redis/redis.sock"
              @paste="onHostPaste" />
            <el-input
              v-else
              v-model.trim="form.host"
              placeholder="IP or paste redis://URL"
              clearable
              @paste="onHostPaste" />
          </div>
        </el-form-item>
        <span v-if="!isUnix" class="conn-addr-colon">:</span>
        <el-form-item v-if="!isUnix" class="conn-addr-port" prop="port" label-width="0">
          <el-input-number
            :min="1"
            :max="65535"
            v-model="form.port"
            :controls="false"
            align="left"
            placeholder="6379" />
        </el-form-item>
      </div>

      <!-- 用户名、密码 -->
      <el-row :gutter="24">
        <el-col :span="12">
          <el-form-item :label="t('conn.username')">
            <el-input v-model.trim="form.username" placeholder="ACL in Redis >= 6.0" clearable />
          </el-form-item>
        </el-col>
        <el-col :span="12">
          <el-form-item :label="t('conn.password')">
            <el-input
              type="password"
              v-model.trim="form.password"
              placeholder="Password"
              clearable
              show-password />
          </el-form-item>
        </el-col>
      </el-row>

      <!-- 其他：颜色 + db + 模式复选框；右：高级更多 -->
      <div class="conn-other-row">
        <el-form-item :label="t('conn.other')" class="conn-other-form-item">
          <div class="conn-other-content">
            <el-color-picker v-model="form.color" :predefine="PREDEFINE_COLORS" />
            <div class="conn-db-input-group">
              <div class="conn-db-input-group__prepend">
                <me-icon
                  icon="me-icon-db"
                  name="db"
                  :info="t('conn.dbTip')"
                  placement="top"
                  raw-content />
              </div>
              <el-input-number
                v-model="form.db"
                :min="0"
                :controls="false"
                align="left"
                class="conn-db-input"
                placeholder="0" />
            </div>
            <div class="conn-mode-checkboxes">
              <el-checkbox v-model="form.cluster" :disabled="isUnix" @change="onClusterChange">
                <el-tooltip
                  placement="top"
                  raw-content
                  :show-after="tipShowAfter"
                  :content="t('conn.clusterTip')">
                  <span>{{ t('conn.cluster') }}</span>
                </el-tooltip>
              </el-checkbox>
              <el-checkbox v-model="form.sentinel" :disabled="isUnix" @change="onSentinelChange">
                <el-tooltip
                  placement="top"
                  raw-content
                  :show-after="tipShowAfter"
                  :content="t('conn.sentinelTip')">
                  <span>{{ t('conn.sentinel') }}</span>
                </el-tooltip>
              </el-checkbox>
              <el-checkbox v-model="form.ssl" :disabled="isUnix">
                <el-tooltip
                  placement="top"
                  raw-content
                  :show-after="tipShowAfter"
                  :content="t('conn.sslTip')">
                  <span>TLS</span>
                </el-tooltip>
              </el-checkbox>
              <el-checkbox v-model="form.ssh">
                <el-tooltip
                  placement="top"
                  raw-content
                  :show-after="tipShowAfter"
                  :content="t('conn.sshTip')">
                  <span>SSH</span>
                </el-tooltip>
              </el-checkbox>
              <el-checkbox v-model="form.proxy" :disabled="isUnix">
                <el-tooltip
                  placement="top"
                  raw-content
                  :show-after="tipShowAfter"
                  :content="t('conn.proxyTip')">
                  <span>{{ t('conn.proxy') }}</span>
                </el-tooltip>
              </el-checkbox>
            </div>
          </div>
        </el-form-item>

        <me-button
          class="conn-advanced-btn"
          icon="el-icon-more-filled"
          :info="t('conn.advancedTitle')"
          placement="top"
          @click="openAdvanced" />
      </div>

      <!-- 哨兵模式 -->
      <div v-show="form.sentinel" class="conn-block">
        <el-divider content-position="left">{{ t('conn.sentinelConfig') }}</el-divider>
        <el-form-item
          :label="t('conn.sentinelOption.masterName')"
          :label-width="t('conn.sentinelLabelWidth')">
          <div class="conn-master-query">
            <el-select
              v-model="form.sentinelOption.masterName"
              clearable
              filterable
              allow-create
              :placeholder="t('conn.sentinelOption.masterNameHint')">
              <el-option v-for="item in masters" :key="item.name" :value="item.name">
                <span style="float: left">{{ item.name }}</span>
                <span style="float: right; color: var(--el-text-color-secondary)">{{
                  item.ip + ':' + item.port
                }}</span>
              </el-option>
            </el-select>
            <el-button plain @click="autoDiscover(true)">{{ t('conn.autoDiscover') }}</el-button>
          </div>
        </el-form-item>
        <el-row :gutter="24">
          <el-col :span="12">
            <el-form-item
              :label="t('conn.sentinelOption.masterUsername')"
              :label-width="t('conn.sentinelLabelWidth')">
              <el-input
                v-model.trim="form.sentinelOption.masterUsername"
                :placeholder="t('conn.sentinelOption.masterUsername')"
                clearable />
            </el-form-item>
          </el-col>
          <el-col :span="12">
            <el-form-item
              :label="t('conn.sentinelOption.masterPassword')"
              :label-width="t('conn.sentinelLabelWidth')">
              <el-input
                v-model.trim="form.sentinelOption.masterPassword"
                :placeholder="t('conn.sentinelOption.masterPassword')"
                type="password"
                clearable
                show-password />
            </el-form-item>
          </el-col>
        </el-row>
      </div>

      <!-- SSL加密 -->
      <div v-show="form.ssl" class="conn-block">
        <el-divider content-position="left">{{ t('conn.ssl') }}</el-divider>
        <!-- SSL 标签列单独加宽，避免把上面表单的列宽撑开 -->
        <el-form-item :label="t('conn.sslOption.cert')" :label-width="t('conn.sslLabelWidth')">
          <me-file-input
            v-model="form.sslOption.cert"
            :placeholder="t('conn.sslOption.certHint')" />
        </el-form-item>
        <el-form-item :label="t('conn.sslOption.key')" :label-width="t('conn.sslLabelWidth')">
          <me-file-input v-model="form.sslOption.key" :placeholder="t('conn.sslOption.keyHint')" />
        </el-form-item>
        <el-form-item :label="t('conn.sslOption.ca')" :label-width="t('conn.sslLabelWidth')">
          <me-file-input v-model="form.sslOption.ca" :placeholder="t('conn.sslOption.caHint')" />
        </el-form-item>
        <el-form-item :label-width="t('conn.sslLabelWidth')">
          <template #label>
            <el-tooltip
              placement="top"
              raw-content
              :show-after="tipShowAfter"
              :content="t('conn.sslOption.sniTip')">
              <span>{{ t('conn.sslOption.sni') }}</span>
            </el-tooltip>
          </template>
          <div class="conn-ssl-sni">
            <el-input
              v-model.trim="form.sslOption.sni"
              :placeholder="t('conn.sslOption.sniHint')"
              clearable />
            <el-checkbox v-model="form.sslOption.insecure">
              <el-tooltip
                placement="top"
                raw-content
                :show-after="tipShowAfter"
                :content="t('conn.sslOption.insecureTip')">
                <span>{{ t('conn.sslOption.insecure') }}</span>
              </el-tooltip>
            </el-checkbox>
          </div>
        </el-form-item>
      </div>

      <!-- SSH隧道 -->
      <div v-show="form.ssh" class="conn-block">
        <el-divider content-position="left">{{ t('conn.ssh') }}</el-divider>

        <!-- SSH主机、端口 -->
        <el-row :gutter="24">
          <el-col :span="12">
            <el-form-item :label="t('conn.sshOption.host')" prop="sshOption.host">
              <el-input v-model.trim="form.sshOption.host" placeholder="SSH Host" clearable />
            </el-form-item>
          </el-col>
          <el-col :span="12">
            <el-form-item :label="t('conn.sshOption.port')" prop="sshOption.port">
              <el-input-number
                :min="1"
                :max="65535"
                v-model="form.sshOption.port"
                :controls="false"
                align="left"
                style="width: 100%"
                placeholder="22" />
            </el-form-item>
          </el-col>
        </el-row>

        <!-- 登录方式 -->
        <el-form-item :label="t('conn.loginType')">
          <div class="conn-login-row">
            <el-segmented
              v-model="form.sshOption.loginType"
              :options="[
                { label: t('conn.sshOption.loginTypePwd'), value: 'pwd' },
                { label: t('conn.sshOption.loginTypePkfile'), value: 'pkfile' },
                { label: t('conn.sshOption.loginTypeAgent'), value: 'agent' },
              ]" />
            <el-text
              v-if="form.sshOption.loginType === 'agent'"
              type="info"
              class="conn-agent-hint">
              {{ t('conn.sshOption.agentHint') }}
            </el-text>
          </div>
        </el-form-item>

        <!-- 密码模式 -->
        <template v-if="form.sshOption.loginType === 'pwd'">
          <el-row :gutter="24">
            <el-col :span="12">
              <el-form-item :label="t('conn.sshOption.username')" prop="sshOption.username">
                <el-input
                  v-model.trim="form.sshOption.username"
                  placeholder="SSH Username"
                  clearable />
              </el-form-item>
            </el-col>
            <el-col :span="12">
              <el-form-item :label="t('conn.sshOption.password')" prop="sshOption.password">
                <el-input
                  v-model.trim="form.sshOption.password"
                  type="password"
                  placeholder="SSH Password"
                  clearable
                  show-password />
              </el-form-item>
            </el-col>
          </el-row>
        </template>

        <!-- 私钥模式 -->
        <template v-if="form.sshOption.loginType === 'pkfile'">
          <el-form-item :label="t('conn.sshOption.username')" prop="sshOption.username">
            <el-input v-model.trim="form.sshOption.username" placeholder="SSH Username" clearable />
          </el-form-item>
          <el-form-item :label="t('conn.sshOption.pkfile')" prop="sshOption.pkfile">
            <me-file-input
              v-model="form.sshOption.pkfile"
              :placeholder="t('conn.sshOption.pkfileHint')" />
          </el-form-item>
          <el-form-item :label="t('conn.sshOption.passphrase')">
            <el-input
              v-model.trim="form.sshOption.passphrase"
              type="password"
              :placeholder="t('conn.sshOption.passphraseHint')"
              clearable
              show-password />
          </el-form-item>
        </template>

        <!-- Agent：只填远端用户名，签名交给本机 ssh-agent / OpenSSH Agent / Pageant -->
        <template v-if="form.sshOption.loginType === 'agent'">
          <el-form-item :label="t('conn.sshOption.username')" prop="sshOption.username">
            <el-input v-model.trim="form.sshOption.username" placeholder="SSH Username" clearable />
          </el-form-item>
        </template>
      </div>

      <!-- 网络代理 -->
      <div v-show="form.proxy" class="conn-block">
        <el-divider content-position="left">{{ t('conn.proxy') }}</el-divider>
        <el-form-item>
          <el-segmented
            v-model="form.proxyOption.proxyMode"
            :options="[
              { label: t('conn.proxyModeSystem'), value: 'system' },
              { label: t('conn.proxyModeManual'), value: 'manual' },
            ]" />
        </el-form-item>
        <el-form-item v-if="form.proxyOption.proxyMode === 'system'">
          <el-text type="info" class="conn-proxy-hint">{{ systemProxyHint }}</el-text>
        </el-form-item>
        <template v-else>
          <!-- 类型 + 主机 + 端口同一行：下拉 | 主机 : 端口 -->
          <el-form-item :label="t('conn.proxyOption.config')" class="conn-proxy-addr-wrap">
            <div class="conn-proxy-addr">
              <el-select v-model="form.proxyOption.proxyType" class="conn-proxy-type">
                <el-option :label="t('conn.proxyOption.typeHttp')" value="http" />
                <el-option :label="t('conn.proxyOption.typeHttps')" value="https" />
                <el-option :label="t('conn.proxyOption.typeSocks5')" value="socks5" />
                <el-option :label="t('conn.proxyOption.typeSocks5h')" value="socks5h" />
              </el-select>
              <el-form-item prop="proxyOption.host" label-width="0" class="conn-proxy-host-item">
                <el-input
                  v-model.trim="form.proxyOption.host"
                  :placeholder="t('conn.proxyOption.host')"
                  clearable />
              </el-form-item>
              <span class="conn-proxy-colon">:</span>
              <el-form-item prop="proxyOption.port" label-width="0" class="conn-proxy-port-item">
                <el-input-number
                  v-model="form.proxyOption.port"
                  :min="1"
                  :max="65535"
                  :controls="false"
                  align="left"
                  :placeholder="proxyTypeIsSocks ? '1080' : '7897'" />
              </el-form-item>
            </div>
          </el-form-item>
          <el-row :gutter="24">
            <el-col :span="12">
              <el-form-item :label="t('conn.proxyOption.username')">
                <el-input
                  v-model.trim="form.proxyOption.username"
                  :placeholder="t('conn.proxyOption.username')"
                  clearable />
              </el-form-item>
            </el-col>
            <el-col :span="12">
              <el-form-item :label="t('conn.proxyOption.password')">
                <el-input
                  v-model.trim="form.proxyOption.password"
                  type="password"
                  :placeholder="t('conn.proxyOption.password')"
                  clearable
                  show-password />
              </el-form-item>
            </el-col>
          </el-row>
        </template>
      </div>
    </el-form>

    <el-dialog
      v-model="advancedVisible"
      :title="t('conn.advancedTitle')"
      width="520"
      draggable
      append-to-body
      destroy-on-close
      align-center>
      <el-form label-position="right" :label-width="t('conn.advancedLabelWidth')">
        <el-form-item>
          <template #label>
            <me-icon
              :name="t('conn.keySeparator')"
              icon="el-icon-question-filled"
              :info="t('conn.keySeparatorTip')"
              :icon-left="false"
              placement="top" />
          </template>
          <el-input
            v-model="advancedForm.keySeparator"
            :placeholder="t('conn.keySeparatorPlaceholder')"
            style="width: 120px" />
        </el-form-item>
        <el-form-item>
          <template #label>
            <me-icon
              :name="t('conn.protocol')"
              icon="el-icon-question-filled"
              :info="t('conn.protocolTip')"
              :icon-left="false"
              placement="top" />
          </template>
          <el-segmented
            v-model="advancedForm.protocol"
            :options="[
              { label: 'RESP2', value: 'resp2' },
              { label: 'RESP3', value: 'resp3' },
            ]" />
        </el-form-item>
        <el-form-item>
          <template #label>
            <me-icon
              :name="t('conn.commandMap')"
              icon="el-icon-question-filled"
              :info="t('conn.commandMapTip')"
              :icon-left="false"
              placement="top" />
          </template>
          <div class="conn-command-map-row">
            <span class="conn-command-map-cmd">CONFIG</span>
            <span class="conn-command-map-arrow">→</span>
            <el-input
              v-model.trim="advancedForm.configMapped"
              :placeholder="t('conn.commandMapMappedHint')" />
          </div>
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="advancedVisible = false">{{ t('cancel') }}</el-button>
        <el-button type="primary" @click="applyAdvanced">{{ t('ok') }}</el-button>
      </template>
    </el-dialog>

    <template #footer>
      <div class="conn-footer">
        <div class="conn-footer-left">
          <el-button type="success" :disabled="!canDial" @click="testConn">{{
            t('conn.testConn')
          }}</el-button>
          <el-checkbox v-model="form.readonly" border>
            <el-tooltip
              placement="top"
              raw-content
              :show-after="tipShowAfter"
              :content="t('conn.readonlyTip')">
              <span>{{ t('conn.readonly') }}</span>
            </el-tooltip>
          </el-checkbox>
          <el-checkbox v-model="connMinimal" border>
            <el-tooltip
              placement="top"
              raw-content
              :show-after="tipShowAfter"
              :content="t('conn.uiModeTip')">
              <span>{{ t('conn.uiModeMinimal') }}</span>
            </el-tooltip>
          </el-checkbox>
        </div>
        <div>
          <me-button :info="redisUrl" :disabled="!canDial" @click="meCopy(redisUrl)">
            URL
          </me-button>
          <el-button @click="visible = false">{{ t('cancel') }}</el-button>
          <el-button type="primary" @click="submit">{{ t('ok') }}</el-button>
        </div>
      </div>
    </template>
  </el-dialog>
</template>

<style scoped lang="scss">
.conn-addr-row {
  display: flex;
  align-items: flex-start;
}

.conn-addr-colon {
  display: flex;
  align-items: center;
  height: 32px;
  padding: 0 6px;
  color: var(--el-text-color-regular);
}

.conn-addr-main {
  flex: 1;
  min-width: 0;
}

.conn-addr-line {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
}

.conn-addr-line .el-input {
  flex: 1;
  min-width: 0;
}

.conn-addr-port {
  width: 96px;
  flex: none;
}

.conn-addr-port :deep(.el-input-number) {
  width: 100%;
}

.conn-other-row {
  display: flex;
  align-items: center;
  width: 100%;
  gap: 12px;
}

.conn-other-form-item {
  margin-bottom: 0;
  flex: 1;
  min-width: 0;
}

.conn-other-content {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}

.conn-db-input-group {
  display: inline-flex;
  width: 88px;
  flex-shrink: 0;

  &__prepend {
    display: flex;
    align-items: center;
    padding: 0 8px;
    color: var(--el-text-color-regular);
    background-color: var(--el-fill-color-light);
    box-shadow:
      1px 0 0 0 var(--el-border-color) inset,
      0 1px 0 0 var(--el-border-color) inset,
      0 -1px 0 0 var(--el-border-color) inset;
    border-radius: var(--el-input-border-radius, var(--el-border-radius-base)) 0 0
      var(--el-input-border-radius, var(--el-border-radius-base));
  }
}

.conn-db-input {
  width: 0;
  flex: 1;

  :deep(.el-input__wrapper) {
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
    padding-left: 8px;
    padding-right: 8px;
  }
}

/* 下拉与查询按钮合成一组：相接处去圆角，边框叠 1px */
.conn-master-query {
  display: flex;
  width: 100%;

  .el-select {
    flex: 1;
    min-width: 0;
  }

  :deep(.el-select__wrapper) {
    border-top-right-radius: 0;
    border-bottom-right-radius: 0;
  }

  :deep(.el-select__wrapper.is-focused) {
    position: relative;
    z-index: 1;
  }

  .el-button {
    flex-shrink: 0;
    margin-left: -1px;
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;

    &:hover,
    &:focus {
      position: relative;
      z-index: 1;
    }
  }
}

.conn-name-row {
  display: flex;
  align-items: center;
  width: 100%;
  gap: 10px;
}

.conn-name-input {
  flex: 1;
  min-width: 0;
}

.conn-name-group-select {
  width: 150px;
  flex-shrink: 0;
}

/* class 落在 me-button 内部的 el-button 上，需穿透才能保持原来的图标按钮宽度 */
:deep(.conn-advanced-btn) {
  min-width: 32px;
  padding: 8px 10px;
  flex-shrink: 0;
}

.conn-command-map-row {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;

  .el-input {
    flex: 1;
  }
}

.conn-command-map-cmd {
  flex-shrink: 0;
  font-family: var(--el-font-family);
  color: var(--el-text-color-regular);
}

.conn-command-map-arrow {
  color: var(--el-text-color-secondary);
  flex-shrink: 0;
}

.conn-mode-checkboxes {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 0 10px;
}

.conn-proxy-hint {
  color: var(--el-text-color-secondary);
  font-size: 12px;
  line-height: 1.5;
}

.conn-login-row {
  display: flex;
  align-items: center;
  width: 100%;
  gap: 12px;
}

.conn-agent-hint {
  margin-left: auto;
  line-height: 1.4;
  text-align: right;
}

.conn-ssl-sni {
  display: flex;
  align-items: center;
  gap: 12px;
  width: 100%;
}

.conn-ssl-sni .el-input {
  flex: 1;
  min-width: 0;
}

.conn-ssl-sni .el-checkbox {
  flex-shrink: 0;
}

.conn-proxy-addr-wrap {
  margin-bottom: 18px;
}

.conn-proxy-addr {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  width: 100%;
}

.conn-proxy-type {
  width: 118px;
  flex-shrink: 0;
}

.conn-proxy-host-item {
  flex: 1;
  min-width: 0;
  margin-bottom: 0;
}

.conn-proxy-colon {
  display: flex;
  align-items: center;
  height: var(--el-component-size);
  color: var(--el-text-color-placeholder);
  flex-shrink: 0;
}

.conn-proxy-port-item {
  width: 92px;
  flex-shrink: 0;
  margin-bottom: 0;

  :deep(.el-input-number) {
    width: 100%;
  }
}

/* 末项下边距清零：普通项会和后面分割线合并，清零后空隙不变；
   el-row 是 flex，合并不了，不清零会多出一截。单独打开时底部也因此对齐。 */
.conn-block > :deep(.el-form-item:last-child),
.conn-block > :deep(.el-row:last-child .el-form-item) {
  margin-bottom: 0;
}

.conn-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.conn-footer-left {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-left: 20px;
}

:deep(.el-checkbox) {
  margin-right: 0;
}
</style>
