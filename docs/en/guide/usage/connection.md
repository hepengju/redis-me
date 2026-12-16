# Connection

The home page manages connections. Fill in the address, test it, and save. Click a name in the list to open it.

## Groups

- **Groups**: Folders separate connections. Deleting a folder moves its connections back to the default group.
- **Color**: Give a production connection a distinct color so it stands apart from test environments.
- **Read-only**: Write actions are hidden. After opening the connection, the lock can be switched for a moment. See [Special Features](/guide/usage/special#dynamic-switching-between-read-only-writable-modes).
- **Drag**: Connections and groups can be reordered. A connection can be dragged into another group.
- **More**: Filter, copy, edit, and delete.
- **Import and export**: Export as `.mec`. Import reads RedisME `.mec`, AnotherRDM `.ano`, TinyRDM `.zip`, and Redis Insight `.json`.

![Connection list](../../../public/images/connnection/main.png)

## Standard Connection

- **Standalone**: Fill in host, port, user, password, and database. Test, then save. Leave the name empty to generate one from the address.
- **Cluster**: Check Cluster and enter any one node. The other nodes are discovered. A database number requires Valkey 9 or later, and can only be set when connecting. Cluster and Sentinel cannot both be checked.
- **Sentinel**: Host, port, and password are the sentinel's. Also fill in the master name, and the master's own user and password. Any one sentinel is enough.
- **Socket**: Switch the address to a socket path. The path must start with `/`. This is a local path, and only Linux and macOS can connect. For a remote path, see SSH below.

![Standard connection](../../../public/images/connnection/conn.png)

## TLS

Check TLS when the server has TLS enabled.

- **Certificate and private key**: Fill these in when the server requires a client certificate. The CA certificate is used to verify the server.
- **Server name**: The domain on the certificate. Fill this in when connecting by IP, or when the certificate domain and the host differ. Empty uses the host above.
- **Allow insecure connection**: Check this for a self-signed certificate, or to skip server certificate checks for now. Uncheck it to use the system trust store and the CA above.

![TLS](../../../public/images/connnection/tls.png)

## SSH

Check SSH when the address Redis announces is only reachable on a private network. This machine logs in to a host inside that network, and that host connects to Redis.

- **Cloud cluster or sentinel**: Nodes announce private IPs, for example a cluster in an Alibaba Cloud VPC, and this machine cannot reach them. For SSH, enter a machine inside the network that can reach the nodes. For Redis, enter the private address of any one node. Nodes discovered later are also reached from that machine.
- **Standalone bound to localhost**: Redis listens on `127.0.0.1`. For SSH, enter that server's login address. For Redis, set the host to `127.0.0.1`.
- **Login**: Password, private key file, or the local SSH agent. If the key has a passphrase, enter it under the key password. The agent uses keys already loaded on this machine. The connection does not store the private key.
- **Remote socket**: When Redis has no TCP port and listens on a Unix socket, enter the path on that machine. Windows can connect this way.
- **Reach the jump host through a proxy**: When that internal machine itself must be reached through a proxy, also check Proxy. The proxy only connects to that machine. Redis is still reached through it.

![SSH](../../../public/images/connnection/ssh.png)

## Proxy

Check Proxy when outbound traffic must go through a corporate proxy, or when this machine already has a proxy such as Clash.

- **System proxy**: Reads environment variables. Windows and macOS also read a static proxy configured in the system. Linux reads environment variables only. If none is found, the connection goes direct.
- **Manual**: HTTP, HTTPS, SOCKS5, or SOCKS5H. Choose SOCKS5H when the proxy should resolve the hostname.
- **Private cluster addresses**: If the proxy cannot reach the private addresses discovered for the cluster, use SSH instead.

![Proxy](../../../public/images/connnection/proxy.png)

## Advanced

- **Key separator**: The tree view splits key names on this. The default is `:`. Repeated separators count as one.
- **Protocol**: RESP2 by default. RESP3 requires Redis 6.0 or later.
- **Command mapping**: When the server renames `CONFIG` with `rename-command`, enter the name it actually uses.
- **Minimal mode**: Keeps only the key view, terminal, and workbench. Use it for an account that cannot run `INFO` or `CONFIG`.
