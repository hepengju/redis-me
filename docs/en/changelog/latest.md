# 6.x Changelog

## [v6.3.0 - Full Type Support](https://mp.weixin.qq.com/s/VSsn8k8x_fb0X-0AvLJdtw) <span class="changelog-date">2027-01-01 Happy New Year</span>

### ✨ Improvements

- Value area: **all official Redis / Valkey types are supported**, and each can be viewed, queried, and created
  - Added for Redis: Bloom, Cuckoo, CMS, TopK, TDigest, Trie
  - Added for Valkey: BloomFltr, and PathHash on 9.2+
  - Bloom / Cuckoo / CMS cannot list members; query an element to test membership or see an estimated count
  - TDigest shows common quantiles, and can query by quantile or the CDF of a value; TopK lists frequent items and estimated counts
  - Trie lists terms, scores, and Payload; PathHash browses by path, then by field
- Command docs: **redesigned as a left-right layout**, with categories on the left and command / usage / summary on the right
  - Search covers command, usage, and summary; the footer can filter by readonly and version
  - The home page can open it without a connection
- Tabs: **right-click the bar to show or hide tabs**; when space is tight, the mouse wheel scrolls left and right
- Keys panel
  - Type filter and Add Key are two columns; Add Key shows the type description
  - When expanding a tree folder, **a single-chain child folder expands automatically**
- Terminal: filled in **readonly flags** for module commands, so readonly mode can run those readonly commands
- Other details
  - Added Redis 8.12 JSON config items, and corrected Stream IDMP config descriptions
  - JdkSerial shows `List.of` / `Map.of` and similar immutable collections as arrays or objects
  - Field delete tooltip moved above, so it no longer covers some confirm boxes
  - All **More** menus now open on hover
  - Frontend and backend dependencies updated

## [v6.2.0 - Performance](https://mp.weixin.qq.com/s/iLEY5e56cldvM9iDr5oFmA) <span class="changelog-date">2026-12-25</span>

### ✨ Improvements

- Key scan: **smart staged scanning**
  - Below 10,000 keys, scan in the configured batch size and refresh the list live
  - Above 10,000, smaller scan batches are raised automatically so large databases scan faster
  - Above 50,000, the list is not refreshed during scanning; it is sorted and shown after pause or completion
  - Above 1,000,000 and not finished, scanning pauses automatically once, to keep huge databases usable
- Realtime streams: **batched push**
  - Monitor, notifications, and Pub/Sub flush about every **100ms** or every **1000** rows, so high-frequency messages stay smooth
  - Monitor / Notify footers can temporarily change the **row limit**
- Synced **Redis 8.12** and **Valkey 9.1 / 9.2** config defaults, command docs, and INFO docs
- Command list: mark the introducing version separately for **Redis / Valkey**, so new commands in each version are easier to find
  - When the two sides differ, hover to see the Valkey version; filters and terminal completion distinguish them too

### 🐞 Bug Fixes

- Fixed the file picker with extension filters not opening under Snap
- Fixed Hash field TTL being enabled by mistake on Valkey 8.x (now Redis 7.4+, Valkey 9.0+)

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
