# RedisME

### 一个现代、轻量、跨平台的 Redis 桌面客户端

[English](/README.md) | 简体中文 | [更多截图](/docs/zh/guide/intro/screenshots.md)

![License](https://img.shields.io/github/license/hepengju/redis-me)
![GitHub release](https://img.shields.io/github/release/hepengju/redis-me)
![GitHub All Releases](https://img.shields.io/github/downloads/hepengju/redis-me/total)

![连接列表空状态](docs/public/images/empty-zh.png)
![浅色主题](docs/public/images/light-zh.png)
![深色主题](docs/public/images/dark-zh.png)

## 功能

- 极度轻量：基于 Webview，无内嵌浏览器，安装包小于 10M（感谢 [Tauri](https://tauri.app/zh-cn)）
- 界面美观：提供浅色/深色主题（感谢 [ElementPlus](https://cn.element-plus.org/zh-CN/), [CodeMirror](https://codemirror.net/), [VueWebTerminal](https://tzfun.github.io/vue-web-terminal/zh/)）
- 跨平台支持：支持 Windows/Mac/Linux
- 多语言支持：英文、中文，敬请期待其他语言
- 功能丰富：支持信息、键值、终端、内存分析、慢日志、命令监控、发布订阅等

## 特色功能

- 只读/可写模式动态切换
- 丰富强大的集群功能支持
- ACL 用户管理界面
- 信息、命令、配置的详细说明
- Redis/Valkey 文档随内容跳转
- 配置字段差异比对与默认参考
- 运行指标实时图表
- 内存分析的扫描粒度可调
- 收藏目录和收藏键
- 多连接之间直接传输键

## 应用安装

提供 Mac、Windows 和 Linux 安装包，可免费下载 [Github](https://github.com/hepengju/redis-me/releases)、[Gitee](https://gitee.com/hepengju/redis-me/releases)

## 构建项目

```shell
# 系统前置依赖: Tauri说明 https://tauri.app/zh-cn/start/prerequisites/#rust
# Windows: Microsoft C++
# Mac: Xcode
# Linux: libwebkit2gtk, build-essential 等

# 环境变量（配置rust和vp从国内镜像下载）
export RUSTUP_DIST_SERVER="https://rsproxy.cn"
export RUSTUP_UPDATE_ROOT="https://rsproxy.cn/rustup"
export VP_NODE_DIST_MIRROR="https://npmmirror.com/mirrors/node"
export NPM_CONFIG_REGISTRY="https://registry.npmmirror.com"

# 安装 Rust （国内镜像 https://rsproxy.cn/）
curl --proto '=https' --tlsv1.2 -sSf https://rsproxy.cn/rustup-init.sh | sh

vim ~/.cargo/config.toml
[source.crates-io]
replace-with = 'rsproxy-sparse'
[source.rsproxy]
registry = "https://rsproxy.cn/crates.io-index"
[source.rsproxy-sparse]
registry = "sparse+https://rsproxy.cn/index/"
[registries.rsproxy]
index = "https://rsproxy.cn/crates.io-index"
[net]
git-fetch-with-cli = true

# 安装vite+: 自动管理node/pnpm
curl -fsSL https://vite.plus | bash

# 克隆项目
# git clone https://gitee.com/hepengju/redis-me.git
git clone https://github.com/hepengju/redis-me.git

# 安装前端依赖，然后本地启动开发模式
vp install
vp run tauri dev
```

## 微信公众号

定期分享 RedisME 的特色功能与图文更新日志，及其他技术疑难问题和解决方案

![wechat](src/assets/images/wechat.webp) ```
