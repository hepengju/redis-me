# Special Features

RedisME is a distinctive modern RDM, built around the real scenarios and pain points of development and operations.

## Dynamic switching between read-only/writable modes

**Scenario:** Viewing or changing data in production, where a mistake can have serious consequences

**Solution:**

1. Read-only account: connecting with an ACL user that can only read is the safest option (the server rejects writes).
2. Mark with color: give the production connection a distinct color so it stands apart from test environments.
3. Check read-only: delete, edit, expire, and flush actions are hidden. Only viewing remains.
4. Switch when needed: after checking the key and its TTL, click the lock to edit, then lock it again.
5. Terminal: read-only commands still run. Other commands are stopped with a notice that the session is read-only.

![readonly](../../../public/images/special/readonly.png)

## Rich and powerful cluster features

**Scenarios:**

1. When changing `maxmemory` and similar settings, apply them once and keep every node the same.
2. See whether node configs match, and which settings differ from the defaults.
3. Add, change, or delete ACL users, or change a password, and save it on every node.
4. See cluster-wide key count, memory, connections, and network, and which commands cost the most time.
5. Clear data across every master.
6. A shard is slow. Inspect that node's slow log and the commands it is running.
7. A master or replica has unusual memory or connection counts. Inspect that node's info and clients.
8. One node's config differs from the other masters. Check and change only that node.
9. See a key's slot and node when one node's memory or network is much higher than the others.
10. Compare memory, network, or command rate across masters and see which one is rising.

**Solution:**

1. On the config or terminal tab, turn on broadcast to update every node at once.
2. The config page marks whether nodes match, shows per-node differences, and can show only settings that differ from the defaults.
3. Adding, changing, and deleting ACL users, changing passwords, and saving all go to every node.
4. The node overview footer totals keys, memory, connections, and network. Only the key count is limited to masters. Command stats can be totaled across masters, for time and call count, excluding replicas.
5. With auto-broadcast on and no node selected, `FLUSHDB` goes to every master.
6. Select that node in Slow Log and Monitor to see its slow log and the commands in progress.
7. The node overview compares memory and connections. Click a row to open that node's info. With a node selected, `CLIENT LIST` shows only that node's clients.
8. With that node selected, `CONFIG GET` checks only that node. Leave broadcast off to update only the selected node.
9. The key view shows the hash slot and node, so you can see which node the open key is on.
10. Runtime charts draw the masters together by default. Click a legend entry to show or hide it.

![cluster](../../../public/images/special/cluster.png)

## ACL user management UI

**Scenarios:**

1. View: see which commands, keys, and channels each user can access.
2. Create an account: start from a template, then limit commands and keys, and check the command and password before saving.
3. Day-to-day: reset a password, enable or disable a user, or copy an existing user.
4. Check: try a command before rollout. When access is denied, see which user and why.
5. Keep after restart: rules changed in memory should still be there after a restart.

**Solution:**

1. The list shows each user's command rules, key patterns, and channel patterns, and can filter by username or rule.
2. Start from a read-only, normal, or admin template, then limit commands and keys. Preview `ACL SETUSER` before saving. Generate a password with `ACL GENPASS`. Leaving the password empty while editing keeps the current one.
3. Reset a password, or enable or disable a user, without changing other rules. Copying a user keeps its rules and requires a new password.
4. On Redis/Valkey 7.0 or later, `ACL DRYRUN` tries a command. ACL Log shows the denied user and the reason.
5. `ACL SAVE` writes the current rules to the config file so they remain after a restart. `ACL LOAD` reloads them from the file.

![acl](../../../public/images/special/acl.png)

## Detailed explanations of info, commands, and config

**Scenarios:**

1. Info: fields for memory, replication, and stats need a plain explanation.
2. Command: an uncommon command needs its syntax and purpose confirmed first.
3. Config: settings such as `timeout` and `appendonly` need an explanation of what they control.

**Solution:**

1. The info page lists fields by section. Each field has an explanation, and you can filter by field name or explanation.
2. The command list shows the group, syntax, summary, version, and whether the command is read-only. Typing a command also shows its usage.
3. The config page explains each setting, and you can filter by setting name or explanation.

![tip](../../../public/images/special/tip.png)

## Redis/Valkey docs that follow the current content

**Scenarios:**

1. Current page: while reading info, config, a command, or ACL, open that page's official docs directly.
2. Site: the same topic may be needed on Redis or Valkey, and in Chinese when the UI is in Chinese.

**Solution:**

1. Info, config, commands, clients, slow log, monitor, pub/sub, keyspace notifications, ACL, search, and similar pages have a docs entry that opens the page for the current topic. In the command list, click a command name to open that command's page.
2. Choose Redis or Valkey. In the Chinese UI, Redis Chinese and Valkey Chinese are also available. A site is hidden when it has no page for that topic.

![website](../../../public/images/special/website.png)

## Config field comparison and default value reference

**Scenarios:**

1. Differences: see which settings were changed, and how they differ from this version's defaults.
2. Reference: while writing a config file, compare it with the official default file.

**Solution:**

1. The config page can show only settings that differ from the defaults, with those rows marked.
2. Default config files for the main Redis and Valkey versions are built in and can be opened directly.

![config](../../../public/images/special/config.png)

## Real-time charts of runtime metrics

**Scenarios:**

1. Watch: during a load test or an investigation, see how command rate, memory, and network change.
2. Scope: also watch key count, connections, and hit rate, and control how long samples are kept.

**Solution:**

1. By default the charts draw commands per second, used memory, and network in and out, and refresh automatically.
2. Key count, client connections, cache hit rate, total connections, and total commands can be added. Refresh interval, retention time, and maximum points are adjustable.

![chart](../../../public/images/special/chart.png)

## Adjustable scan granularity for memory analysis

**Scenarios:**

1. Large database: scanning the whole keyspace too aggressively puts pressure on Redis.
2. Scope: only keys above a certain size, or matching a name pattern, are needed.

**Solution:**

1. Set how many keys each scan round takes and how long to sleep between rounds. A scan can be paused, resumed, or stopped.
2. Set a size threshold and a key-name match. Keys that meet the threshold appear in the table as the scan runs.

![memory](../../../public/images/special/memory.png)

## Favorite folders and keys

**Scenarios:**

1. Keys: a few keys are opened often, and searching for them every time is tedious.
2. Folder: a whole key-name prefix is checked regularly.

**Solution:**

1. Keys can be favorited and listed together in favorite mode. Terminal completion can use these keys.
2. Right-click a folder to favorite it. Favorite mode can search folders and keys.

![favorite](../../../public/images/special/favorite.png)

## Direct key transfer between connections

**Scenarios:**

1. Move: copy a batch of keys from one environment to another.
2. Version: a large version gap may make a raw copy fail.

**Solution:**

1. Choose the source connection, target connection, and databases, then transfer by pattern or by the selected keys. On conflict, skip or overwrite. On error, continue or stop.
2. A raw copy uses `DUMP` and `RESTORE` and keeps the internal encoding. Writing by type rebuilds keys with `SET`, `HSET`, and similar commands, which is more reliable across versions.

![transfer](../../../public/images/special/transfer.png)
