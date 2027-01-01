# 6.x 更新日志

## [v6.3.0 - 全类型支持](https://mp.weixin.qq.com/s/VSsn8k8x_fb0X-0AvLJdtw) <span class="changelog-date">2027-01-01 新年快乐</span>

### ✨ 新增优化

- 键值: **Redis / Valkey 官方类型全支持**，均可查看、查询和新建
  - 新增 Redis ：Bloom、Cuckoo、CMS、TopK、TDigest、Trie
  - 新增 Valkey：BloomFltr，以及 9.2+ 的 PathHash
  - Bloom / Cuckoo / CMS 无法列出成员，可按元素查询是否存在或估算计数
  - TDigest 展示常用分位，可按分位或数值查询 CDF；TopK 列出高频元素和估算计数
  - Trie 列出词条、分数和 Payload；PathHash 按路径和字段两层浏览
- 命令文档: **全新设计左右布局模式**，左侧分类、右侧命令 / 用法 / 说明
  - 搜索覆盖命令、用法、说明；底栏可按只读和版本筛选
  - 首页未连接也可打开
- 页签: 栏上 **右键可开关显示**；空间不足时滚轮左右滑动
- 键区
  - 类型筛选和新增键改为两列；新增键显示类型说明
  - 树形列表展开时，**单链子文件夹自动继续展开**
- 终端: 补齐模块命令 **只读标记**，只读模式下可执行其中的只读命令
- 其他细节
  - 补充 Redis 8.12 的 JSON 配置项，并修正 Stream IDMP 配置说明
  - JdkSerial 中 `List.of` / `Map.of` 等不可变集合按数组或对象展示
  - 字段删除提示改到上方，避免挡住部分确认框
  - 所有「更多」菜单改为悬停展开
  - 升级前后端依赖

## [v6.2.0 - 性能优化](https://mp.weixin.qq.com/s/iLEY5e56cldvM9iDr5oFmA) <span class="changelog-date">2026-12-25</span>

### ✨ 新增优化

- 扫描键: **智能分段扫描**
  - 小于 1 万按设置批次扫描，列表实时上屏
  - 超过 1 万较小扫描批次自动抬升，大库遍历更快
  - 超过 5 万扫描中暂缓刷新列表，暂停或扫完再排序上屏
  - 超过 100 万且未扫完时自动暂停一次，稳住超大库浏览
- 实时流: **合批推送**
  - 监控、通知、发布订阅约 **100ms** 或满 **1000** 条合成一批再上屏，高频消息更流畅
  - 监控 / 通知的页脚可临时调整 **保留上限**
- 同步更新 **Redis 8.12** 与 **Valkey 9.1 / 9.2** 的配置默认值、命令说明、INFO 说明
- 命令列表: 按 **Redis / Valkey** 分别标注引入版本，精确查看各版本新增命令
  - 两侧不一致时悬停可看 Valkey 版本；筛选与终端补全同步区分

### 🐞 修复问题

- 修复 Snap 下带扩展名过滤的文件选择框打不开
- 修复 Valkey 8.x 误开 Hash 字段 TTL（现为 Redis 7.4+、Valkey 9.0+）

## [v6.1.0 - SSH/TLS完善](https://mp.weixin.qq.com/s/uvDsbzfHQH4aDMnDdJtT1Q) <span class="changelog-date">2026-12-19</span>

### ✨ 新增优化

- SSH 登录支持 **SSH Agent**（macOS / Linux 的 ssh-agent，Windows 的 OpenSSH Agent 或 Pageant），连接里不存私钥
- SSH 支持代理方式连接 **跳板**
- TLS 支持 **允许不安全连接** 和 **服务器名**（SNI）
- 商店：Linux 上架 Deepin 和 SNAP 商店
- 其他细节
  - 旧连接没有「允许不安全连接」时仍默认跳过校验
  - 从 AnotherRDM、TinyRDM 导入时带上服务器名；TinyRDM 的允许不安全一并带上
  - 哨兵「查询组名」与下拉框连成一组；连接对话框各配置块间距对齐
  - 新增用户弹窗里生成密码和复制按钮不再换行

### 🐞 修复问题

- 修复 Linux 打开配置目录和日志目录无反应

## v6.0.1 <span class="changelog-date">2026-11-30</span>

- 连接: Unix 套接字路径支持 **选择文件**
- 修复运行配置的 **参考配置** 版本列表为空的问题

## [v6.0.0 - 工作台](https://mp.weixin.qq.com/s/3PJszHk_5N-LWlCFDOYK7Q) <span class="changelog-date">2026-11-27</span>

### ✨ 新增优化

- 新增 **工作台**
  - 多行编辑命令，选中一段时只执行选中文字
  - 结果以标签保留；FT.SEARCH、CLIENT LIST 等可切成表格
  - 支持命令提示和执行历史；集群可选节点
- 页签: 按需显示，右侧「更多」里勾选，可恢复默认
- 配置: 支持 **写入配置文件** 和 对比集群 **各节点配置差异**
- 信息: 补上 **官网** 与 **原文** 入口
- 标题栏: 增加 **GitHub**、**检查更新**；发现新版本后可直接更新
- 其他细节
  - 终端输出格式默认改为 Raw，并排在首位
  - 运行配置的参考配置改到表格底栏，悬停选择版本
  - 集群下打开配置、客户端时默认看首个节点
  - 自动广播的说明写清开启、关闭时命令打到哪些节点
  - 英文页签名称改为 Terminal、Slowlog、Pub/Sub
  - 多处图标更新：页签、慢日志、断开连接、标题栏月亮、官网等

### 🐞 修复问题

- 修复 Linux 更新完成后重启被权限拒绝
