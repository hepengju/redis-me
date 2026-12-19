# 6.x Changelog

## [v6.1.0 - SSH/TLS](https://mp.weixin.qq.com/s/uvDsbzfHQH4aDMnDdJtT1Q) <span class="changelog-date">2026-12-19</span>

### ✨ Improvements

- SSH login supports **SSH Agent** (ssh-agent on macOS and Linux; OpenSSH Agent or Pageant on Windows). The connection does not store the private key
- SSH can reach a **jump host** through a proxy
- TLS supports **Allow insecure connection** and **Server name** (SNI)
- Stores: published to the Deepin and Snap stores on Linux
- Other details
  - Older connections without **Allow insecure connection** still skip verification by default
  - Imports from AnotherRDM and TinyRDM keep the server name; TinyRDM's allow-insecure setting is kept too
  - Sentinel **Query Names** sits in one group with the dropdown; spacing of the config blocks in the connection dialog is aligned
  - The generate-password and copy buttons in the add-user dialog no longer wrap

### 🐞 Bug Fixes

- Fixed opening the config directory and the log directory doing nothing on Linux

## v6.0.1 <span class="changelog-date">2026-11-30</span>

- Connection: the Unix socket path supports **file selection**
- Fixed the empty **reference config** version list in Runtime Config

## [v6.0.0 - Workbench](https://mp.weixin.qq.com/s/3PJszHk_5N-LWlCFDOYK7Q) <span class="changelog-date">2026-11-27</span>

### ✨ Improvements

- New **Workbench**
  - Edit a multi-line command; a selection runs only the selected text
  - Results stay as tags; FT.SEARCH, CLIENT LIST, and similar commands can switch to a table
  - Command hints and run history; on a cluster, pick a node
- Tabs: show on demand. Check items in the **More** menu on the right, and restore the default
- Config: **write the config file**, and compare **config differences across cluster nodes**
- Info: added **official site** and **raw** entries
- Title bar: **GitHub** and **check for updates**; update directly when a new version is found
- Other details
  - Terminal output format defaults to Raw, and Raw is listed first
  - Runtime config reference moved to the table footer; hover to pick a version
  - Opening Config or Clients on a cluster selects the first node by default
  - The auto-broadcast hint now states which nodes a command hits when it is on or off
  - English tab names changed to Terminal, Slowlog, and Pub/Sub
  - Icons updated in several places: tabs, slow log, disconnect, title-bar moon, official site, and others

### 🐞 Bug Fixes

- Fixed Linux refusing to restart after an update (permission denied)
