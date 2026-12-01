<div align="center">

# RedisME

### A modern, lightweight, cross-platform Redis desktop manager

English | <a href="/README_zh.md">简体中文</a> | <a href="/docs/en/guide/intro/screenshots.md">Screenshots</a>

[![License](https://img.shields.io/github/license/hepengju/redis-me)](https://github.com/hepengju/redis-me/blob/main/LICENSE)
[![GitHub release](https://img.shields.io/github/release/hepengju/redis-me)](https://github.com/hepengju/redis-me/releases)
[![GitHub All Releases](https://img.shields.io/github/downloads/hepengju/redis-me/total)](https://github.com/hepengju/redis-me/releases)

</div>

![Connection list empty state](docs/public/images/empty.png)
![Light theme](docs/public/images/light.png)
![Dark theme](docs/public/images/dark.png)

## Features

- Super Lightweight: Based on Webview, no embedded browser (Thanks to [Tauri](https://tauri.app))
- Pretty UI: Provides light/dark themes (Thanks to [ElementPlus](https://element-plus.org), [CodeMirror](https://codemirror.net/), [VueWebTerminal](https://tzfun.github.io/vue-web-terminal/))
- Cross-platform: Supports Windows/Mac/Linux
- Multi-language: English, Chinese, more languages coming soon
- Rich functionality: info, value, terminal, memory analysis, slow logs, command monitoring, pub/sub etc

## Special Features

- Dynamic switching between read-only/writable modes
- Rich and powerful cluster features
- ACL user management UI
- Detailed explanations of info, commands, and config
- Redis/Valkey docs that follow the current content
- Config field comparison and default value reference
- Real-time charts of runtime metrics
- Adjustable scan granularity for memory analysis
- Favorite folders and keys
- Direct key transfer between connections

## Installation

Available to download for free from [here](https://github.com/hepengju/redis-me/releases)

## Build Guidelines

```shell
# System Prerequisites: Refer Tauri  https://tauri.app/start/prerequisites/
# Windows: Microsoft C++
# Mac: Xcode
# Linux: libwebkit2gtk, build-essential etc

# rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# vite+: node/pnpm etc
curl -fsSL https://vite.plus | bash

# clone
git clone https://github.com/hepengju/redis-me.git

# install package.json and start dev
vp install
vp run tauri dev
```

## WeChat Official Account

Regularly shares RedisME special features and update logs, as well as other technical issues and solutions.

<img src="src/assets/images/wechat.webp" alt="wechat" width="400" />
