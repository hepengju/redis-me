# 6.x 更新日志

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
