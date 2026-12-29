# RedisME 项目约定

## 工具链

- 前端检查与测试：`vp check`、`vp test`。`package.json` 脚本用 `vp run <name>`。
- 测试从 `vite-plus/test` 引入，配置写在 `vite.config.ts`。
- `.vue` 类型检查跑 `vp run typecheck:vue`。`typescript` 保持 6.x，供 `vue-tsc` 使用。
- `sass` 保持 1.x。当前 `vite-plus` 内置 Vite 8.4，peer 仍是 `sass ^1.70.0`。等 `vite-plus` 升到带 Vite 8.5（peer 含 `sass ^2`）后再升 Sass 2。
- `zzz` 是个人资料，一般忽略；未主动要求时不当需求来源，也不去改。

## 运行形态

- 这是 Tauri 桌面应用，不是网站。界面跑在 Tauri 窗口里，命令走 Tauri IPC。
- 不要打开浏览器，也不要访问 `localhost:22222` 做界面验证。那个地址只是开发时的前端资源，单独打开没有 Tauri 环境，命令会失败，也不能代表真实界面。
- 界面改动用 `vp check`、`vp run typecheck:vue` 和相关测试自检。需要看界面时留给用户在桌面窗口里手测。

## 做完必复核

完成一段可交付改动后，交给用户验证或提交前先自行复核。

- 对照需求：声称的能力都接上，含空值、不支持版本报错、类型 Tag/简称。
- 路径完整：读写/扫描/删改/复制等分支覆盖新类型或新逻辑；`match` / `supports*` / i18n 无漏改。
- 对照邻近类型（如 List/Hash）的分页、精确查询、wire 编码。
- 能跑的 `cargo check`、相关单测、lint 尽量跑；小问题当场修。
- 回复里简短说明：已复核、顺手修了什么、留给用户手测什么。
- 用户在验证时，以自检和静态检查为主。

## Git 提交约定

- 第一行写简短标题，概括这次改动。
- 空一行后写正文，用条目说明关键行为、边界和影响。
- 正文写这次实际做了什么。

## 功能关键注释

新增或较大改动时，在关键位置补简短中文注释：数据模型的字段含义与空值约定、非显而易见的流程、模块入口、`settings` 新字段用途。自解释命名和与模板重复的说明不用注。

## Element Plus

- `el-link` 的 `underline` 只用 `'always' | 'hover' | 'never'`。不要写布尔值（`:underline="false"` / `true`，或 `underline` 当布尔属性）。Element Plus 2.14+ 会在控制台告警，3.0 将移除。无下划线写 `underline="never"`。命令帮助等列表会按行渲染 `me-website`，一处漏改就会刷出很多条。

## me-table 列与导出同步

MeTable 的列只通过 `columns`（`MeColumn[]`）描述，同时驱动渲染、排序、导出和 `#cell-${key}` / `#header-${key}` 插槽。

- 增删列、调顺序、条件列都改 `columns`；导出由 `exportMatrixFromColumns` 跟随。
- `formatter` 是显示与导出文本的单一来源；与 `prop` 原值等价时不要写。
- 列描述写 `computed<MeColumn<行类型>[]>`，回调里直接用行类型。
- 链接、标签、图标按钮等才用单元格插槽；`formatter` 仍负责导出与悬停全文。
- 着色加在列的 `className`；行级着色用 `rowClass`。
- 默认排序用 `sortable: true`；空值恒排末尾等特殊顺序用 `sortable: 'custom'`。
- 改完核对界面列、条件列、导出列一致。

## Redis / Valkey 新版本配套

用户要求支持新版本时按本清单做。配置默认值以 Docker 官方镜像 `CONFIG GET *` 为准。

1. **官方 conf**：新增 `src/assets/conf/{Redis|Valkey}{主.次}.conf`。
2. **默认值字典**：在 `src/locales/config/index.ts` 增加 `RedisX.Y` / `ValkeyX.Y`，与 `CONFIG GET *` 对齐；该版本不再返回的键删掉。
3. **配置说明**：新键写入 `src/locales/config/en.ts` 与 `zh-cn.ts`。
4. **命令帮助**：新命令写入 `src/locales/cmd/en.ts`（字母序）和 `zh-cn.ts`。`since` 存 Redis / 分叉前版本；Valkey 不同或独有时再写 `valkeySince`。Valkey 独有命令 `since` 留空串。列表显示 Redis 版本；Valkey 不一致时用图标提示，独有则显示 Valkey 版本。
5. **只读判定**：新命令补 `commandFlags`。缺 flags 时只读终端会拒绝执行。
6. **INFO 说明**：新字段写入 `src/locales/info/en.ts` 与 `zh-cn.ts`。`dbN_*`、`io_thread_N`、`engine_N` 在 `lookupInfoTip` 回落到模板。
7. **能力探测**：`src-tauri/src/support/capabilities.rs` 按产品分别判断。
8. **测试**：更新 `redis-version.test.ts`、`cmd/index.test.ts`、`capabilities.rs`。跑 `vp check`、`vp test`、`cargo test --lib --manifest-path src-tauri/Cargo.toml`。

已知取舍：Redis 官方镜像的 JSON 模块键历史未收录，要加就连 tip 一起加。`BF.*` / `JSON.*` 等模块命令 flags 仍可能缺失。

```bash
docker run --rm redis:X.Y redis-cli CONFIG GET '*'
docker run --rm valkey/valkey:X.Y valkey-cli CONFIG GET '*'
```

## 发版

用户说 **发版** / **release** 并带版本号时，按下面做。

1. 版本号规范为 `vX.Y.Z`。
2. 与 `package.json`、`snap/snapcraft.yaml` 的 `version` 对比（这两处无 `v` 前缀）。不一致则指出实际值并停止。`snapcraft.yaml` 改完须先提交并推到 `origin/master`。
3. 工作区应干净；有未提交改动先告知。`git tag -l` 确认 tag 尚不存在。HEAD 应为待发版提交。
4. 在 remote `origin` 上打轻量 tag 并推送：`git tag vX.Y.Z`、`git push origin vX.Y.Z`。不要 force，除非用户明确要求。
5. 推送后触发 `.github/workflows/release.yml`。告知 tag、commit、https://github.com/hepengju/redis-me/actions 。
6. Snap：GitHub Release 从草稿改为公开后，`.github/workflows/snap.yml` 打包 amd64/arm64 并上传商店 `edge`。本机 `sudo snap install redis-me --edge` 验证后，在 https://snapcraft.io/redis-me/releases 把两个修订发到 `stable`。凭据在 GitHub secret `SNAPCRAFT_STORE_CREDENTIALS`。workflow 失败可在 Actions 里对 `Snap Store` 用同一 tag 重跑。

发版流程不含：改 changelog、提交代码、开 PR、推分支。
