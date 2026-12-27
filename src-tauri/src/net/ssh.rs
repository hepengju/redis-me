//! SSH 传输：一条 russh 会话，每条 Redis 连接一个 channel。
//! TCP 目标用 `direct-tcpip`；Unix 套接字目标用 `direct-streamlocal`（远端路径）。
//!
//! # 为什么看起来绕
//!
//! | 约束 | 做法 |
//! |---|---|
//! | russh 是 tokio 异步，redis-rs Dialer 是同步 `Read`/`Write` | 专用 Runtime 上 `block_on` |
//! | 会话任务（含 30s keepalive）在两次命令之间也要跑 | Runtime 必须是 multi-thread（这里 1 worker），不能 current-thread |
//! | Tauri 同步命令在 **WebView2 回调**里：栈很浅、没有 tokio context | 所有 `block_on` / russh 析构走 `off_ui` |
//! | russh `ChannelStream` Drop 内部 `tokio::spawn` | 析构前必须 `Handle::enter()` |
//! | `Handle` 非 `Sync` | 开 channel 时持 session 锁；不能 `Arc<Handle>` 并行 |
//!
//! Redis 的 TLS（`rediss://`）仍由 redis-rs 在 Dialer 返回的明文流上包裹，本文件不要再包一层。
//!
//! 数据流：`SshDialer::connect` 认证一次 → `dial(host, port)` 开 channel →
//! `SshRedisStream` 交给 redis-rs。集群/哨兵子连接复用同一 `Arc<SshDialer>`。
//! `socket_path` 有值时忽略 dial 传来的 host/port，在跳板上打开该套接字。
//! `via_proxy` 有值时，只有「本机 → 跳板」走 HTTP / SOCKS；进跳板后的 Redis 不再经代理。

use crate::model::SshOption;
use crate::net::proxy::{open_https_proxy_stream, open_tcp_via_proxy};
use crate::net::system_proxy::DetectedProxy;
use crate::support::error::AppError;
use crate::support::util::{AnyResult, parse_path};
use log::info;
use parking_lot::Mutex;
use redis::{ConnectionDialer, RedisError, RedisResult, RedisStream};
use russh::client;
use russh::client::AuthResult;
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::key::PrivateKeyWithHashAlg;
use russh::keys::{Algorithm, HashAlg};
use std::any::Any;
use std::cell::Cell;
use std::future::Future;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::runtime::Runtime;
use tokio::time::timeout;

type ChannelStream = russh::ChannelStream<client::Msg>;

struct ClientHandler;

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    /// 不校验 known_hosts，和以前的隧道一样接受服务器密钥。
    /// 之后的 rekey 走 russh 默认：主机密钥必须和首次一致。
    async fn check_server_key(
        &mut self,
        _server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // 与旧隧道一致：不校验 known_hosts
        Ok(true)
    }
}

/// 一条跳板会话 + 一台专用 Runtime。放进 `Client` / `ClusterClient` 的 Dialer 槽，不要在 MeSingle 上另存。
///
/// `runtime` 必须是最后一个字段：Drop 时先取出 session，再取出 Runtime，
/// 在 `off_ui` 里先 `enter` 再丢 Handle，最后才关 Runtime。
pub struct SshDialer {
    ssh_option: SshOption,
    /// `dial(..., timeout: None)` 时用（redis-rs `get_connection` 会传 None）
    connect_timeout: Duration,
    /// 有值时开 `direct-streamlocal`，目标是远端套接字而不是 TCP 端口
    socket_path: Option<String>,
    /// 有值时，连跳板的 TCP 先经这个代理。断线重连用同一份，不再重新检测。
    via_proxy: Option<DetectedProxy>,
    /// 只串行化「重连」，不挡正常开 channel
    reconnect_lock: Mutex<()>,
    session: Mutex<Option<client::Handle<ClientHandler>>>,
    runtime: Option<Runtime>,
}

impl SshDialer {
    /// Drop 之后不应再被调用。
    fn runtime(&self) -> &Runtime {
        self.runtime.as_ref().expect("SSH runtime dropped")
    }

    /// 给 `off_ui` 和析构用的 Runtime 句柄。
    fn rt_handle(&self) -> tokio::runtime::Handle {
        self.runtime().handle().clone()
    }

    /// 连跳板并认证。失败不留下半开 Runtime（局部 `runtime` 随 `?` 析构）。
    pub fn connect(
        ssh_option: &SshOption,
        connect_timeout: Duration,
        socket_path: Option<String>,
        via_proxy: Option<DetectedProxy>,
    ) -> AnyResult<Arc<Self>> {
        info!(
            "SSH 会话 {}:{}，超时 {}s{}{}",
            ssh_option.host,
            ssh_option.port,
            connect_timeout.as_secs(),
            socket_path
                .as_deref()
                .map(|p| format!("，远端套接字 {p}"))
                .unwrap_or_default(),
            via_proxy
                .as_ref()
                .map(|p| format!("，经 {} 代理 {}:{}", p.proxy_type, p.host, p.port))
                .unwrap_or_default()
        );
        let runtime = new_ssh_runtime()?;
        let handle = off_ui_any(|| {
            runtime.block_on(connect_and_auth(
                ssh_option,
                connect_timeout,
                via_proxy.as_ref(),
            ))
        })?;
        Ok(Arc::new(Self {
            ssh_option: ssh_option.clone(),
            connect_timeout,
            socket_path,
            via_proxy,
            reconnect_lock: Mutex::new(()),
            session: Mutex::new(Some(handle)),
            runtime: Some(runtime),
        }))
    }

    /// 会话已断则再认证一次。集群多节点会并发 `dial`，用 `reconnect_lock` 避免打出两条 SSH。
    fn reconnect(&self) -> RedisResult<()> {
        let _gate = self.reconnect_lock.lock();
        if !self.session_closed() {
            return Ok(());
        }
        // 认证不持 session 锁，避免把别的 channel_open 卡住整段 TCP
        let handle = off_ui_redis(|| {
            self.runtime()
                .block_on(connect_and_auth(
                    &self.ssh_option,
                    self.connect_timeout,
                    self.via_proxy.as_ref(),
                ))
                .map_err(any_to_redis)
        })?;
        let mut guard = self.session.lock();
        if guard.as_ref().is_some_and(|h| !h.is_closed()) {
            drop(guard);
            drop_with_enter(self.rt_handle(), handle);
            return Ok(());
        }
        let old = guard.replace(handle);
        drop(guard);
        if let Some(old) = old {
            drop_with_enter(self.rt_handle(), old);
        }
        info!("SSH 会话已重连");
        Ok(())
    }

    /// 没有会话或 russh 报告已关闭。
    fn session_closed(&self) -> bool {
        self.session
            .lock()
            .as_ref()
            .map(|h| h.is_closed())
            .unwrap_or(true)
    }

    /// `host` 是 redis-rs `ConnectionAddr` 原样字符串，不要在这边做 DNS。
    /// 持 session 锁直到 channel 打开：`Handle` 非 Sync，不能把引用送出锁外。
    fn open_channel(
        &self,
        host: &str,
        port: u16,
        open_timeout: Duration,
    ) -> RedisResult<russh::Channel<client::Msg>> {
        off_ui_redis(|| {
            let guard = self.session.lock();
            let handle = guard.as_ref().ok_or_else(|| {
                RedisError::from(io::Error::new(
                    io::ErrorKind::NotConnected,
                    "SSH session missing",
                ))
            })?;
            if handle.is_closed() {
                return Err(RedisError::from(io::Error::new(
                    io::ErrorKind::NotConnected,
                    "SSH session closed",
                )));
            }
            // timeout / channel_open 的 future 必须在 runtime 上下文里创建
            match self.runtime().block_on(async {
                timeout(
                    open_timeout,
                    handle.channel_open_direct_tcpip(host, port as u32, "127.0.0.1", 0),
                )
                .await
            }) {
                Ok(Ok(ch)) => Ok(ch),
                Ok(Err(e)) => Err(RedisError::from(io::Error::other(e.to_string()))),
                Err(_) => Err(RedisError::from(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("SSH channel open timed out ({}s)", open_timeout.as_secs()),
                ))),
            }
        })
    }

    /// 在跳板上打开 Unix 套接字。失败信息带上路径，便于区分「文件不存在」和「sshd 禁止转发」。
    fn open_streamlocal(
        &self,
        path: &str,
        open_timeout: Duration,
    ) -> RedisResult<russh::Channel<client::Msg>> {
        off_ui_redis(|| {
            let guard = self.session.lock();
            let handle = guard.as_ref().ok_or_else(|| {
                RedisError::from(io::Error::new(
                    io::ErrorKind::NotConnected,
                    "SSH session missing",
                ))
            })?;
            if handle.is_closed() {
                return Err(RedisError::from(io::Error::new(
                    io::ErrorKind::NotConnected,
                    "SSH session closed",
                )));
            }
            match self.runtime().block_on(async {
                timeout(open_timeout, handle.channel_open_direct_streamlocal(path)).await
            }) {
                Ok(Ok(ch)) => Ok(ch),
                Ok(Err(e)) => Err(streamlocal_err(path, e.to_string())),
                Err(_) => Err(RedisError::from(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "SSH streamlocal {path} timed out ({}s). If sshd disables Unix forwarding, set AllowStreamLocalForwarding yes",
                        open_timeout.as_secs()
                    ),
                ))),
            }
        })
    }
}

/// streamlocal 被 sshd 拒绝时补一句配置提示；路径不存在则只保留原始错误。
fn streamlocal_err(path: &str, detail: String) -> RedisError {
    let lower = detail.to_lowercase();
    let hint = if lower.contains("prohibit")
        || lower.contains("not allowed")
        || lower.contains("administratively")
    {
        ". If sshd disables Unix forwarding, set AllowStreamLocalForwarding yes"
    } else {
        ""
    };
    RedisError::from(io::Error::other(format!(
        "SSH streamlocal {path}: {detail}{hint}"
    )))
}

impl ConnectionDialer for SshDialer {
    /// TCP 走 `direct-tcpip`；配置了套接字路径则走 `direct-streamlocal`。会话断了会重连一次。
    fn dial(
        &self,
        host: &str,
        port: u16,
        timeout: Option<Duration>,
    ) -> RedisResult<Box<dyn RedisStream>> {
        let open_timeout = timeout.unwrap_or(self.connect_timeout);
        if self.session_closed() {
            self.reconnect()?;
        }
        // 开 channel 失败且会话已断：重连一次再试（计划：最多一次）
        let channel = if let Some(path) = self.socket_path.clone() {
            match self.open_streamlocal(&path, open_timeout) {
                Ok(ch) => ch,
                Err(_) if self.session_closed() => {
                    self.reconnect()?;
                    self.open_streamlocal(&path, open_timeout)?
                }
                Err(e) => return Err(e),
            }
        } else {
            match self.open_channel(host, port, open_timeout) {
                Ok(ch) => ch,
                Err(_) if self.session_closed() => {
                    self.reconnect()?;
                    self.open_channel(host, port, open_timeout)?
                }
                Err(e) => return Err(e),
            }
        };
        Ok(Box::new(SshRedisStream {
            rt: self.rt_handle(),
            stream: Some(channel.into_stream()),
            read_timeout: Mutex::new(None),
            write_timeout: Mutex::new(None),
        }))
    }
}

impl Drop for SshDialer {
    /// 不在 WebView 线程上直接丢 russh。先拿到会话和 Runtime，再到 `off_ui` 里关。
    fn drop(&mut self) {
        // 只 take、不在 WebView2 上真正 drop russh / Runtime
        let session = self.session.lock().take();
        let runtime = self.runtime.take();
        let _ = off_ui(move || {
            {
                let _enter = runtime.as_ref().map(|rt| rt.enter());
                drop(session);
            }
            drop(runtime);
        });
    }
}

/// 一条 Redis TCP 对应的 SSH channel。超时存在 Dialer 流上（订阅会设 `None`），不存在共享 Dialer 上。
struct SshRedisStream {
    rt: tokio::runtime::Handle,
    stream: Option<ChannelStream>,
    read_timeout: Mutex<Option<Duration>>,
    write_timeout: Mutex<Option<Duration>>,
}

impl SshRedisStream {
    /// channel 已经关掉时返回未连接。
    fn stream(&mut self) -> io::Result<&mut ChannelStream> {
        self.stream
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "SSH channel closed"))
    }

    /// 把同步闭包丢到 `off_ui` 跑。闭包里自己 `block_on`；不要先 `enter()` 再 `block_on`（1-worker 会死锁）。
    fn block_on_io<T: Send>(
        &mut self,
        run: impl FnOnce(&mut ChannelStream) -> io::Result<T> + Send,
    ) -> io::Result<T> {
        let stream = self.stream()?;
        off_ui_io(|| run(stream))
    }
}

impl Drop for SshRedisStream {
    /// channel 的 Drop 会 `tokio::spawn`，必须在 Runtime 的 `enter` 下做。
    fn drop(&mut self) {
        let Some(stream) = self.stream.take() else {
            return;
        };
        drop_with_enter(self.rt.clone(), stream);
    }
}

impl Read for SshRedisStream {
    /// 同步读，实际在 SSH Runtime 上 `block_on`，并套读超时。
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let limit = *self.read_timeout.lock();
        let rt = self.rt.clone();
        self.block_on_io(|stream| {
            rt.block_on(async {
                io_timeout(limit, "SSH channel read timed out", stream.read(buf)).await
            })
        })
    }
}

impl Write for SshRedisStream {
    /// 同步写，套写超时。
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let limit = *self.write_timeout.lock();
        let rt = self.rt.clone();
        self.block_on_io(|stream| {
            rt.block_on(async {
                io_timeout(limit, "SSH channel write timed out", stream.write(buf)).await
            })
        })
    }

    /// 把 channel 里还没发出去的数据刷掉。
    fn flush(&mut self) -> io::Result<()> {
        let limit = *self.write_timeout.lock();
        let rt = self.rt.clone();
        self.block_on_io(|stream| {
            rt.block_on(async {
                io_timeout(limit, "SSH channel flush timed out", stream.flush()).await
            })
        })
    }
}

impl RedisStream for SshRedisStream {
    /// redis-rs 在握手后会重设读超时，记下来给下一次 `read`。
    fn set_read_timeout(&self, dur: Option<Duration>) -> io::Result<()> {
        *self.read_timeout.lock() = dur;
        Ok(())
    }

    /// 同上，给下一次 `write` / `flush`。
    fn set_write_timeout(&self, dur: Option<Duration>) -> io::Result<()> {
        *self.write_timeout.lock() = dur;
        Ok(())
    }
}

// ------------------------------ 仅本文件使用 ------------------------------

/// 给一次 SSH channel 读写套上超时。没设超时就直接等完成。
async fn io_timeout<T>(
    limit: Option<Duration>,
    timed_out: &'static str,
    fut: impl Future<Output = io::Result<T>>,
) -> io::Result<T> {
    match limit {
        Some(d) => timeout(d, fut)
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, timed_out))?,
        None => fut.await,
    }
}

/// 1 个 worker：keepalive / russh 会话任务在后台跑；调用方 `block_on` 在 `off_ui` 线程，不会跟 worker 抢同一条栈。
fn new_ssh_runtime() -> io::Result<Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .thread_name("redis-me-ssh")
        .build()
}

/// russh 对象析构常会 `tokio::spawn`，必须在目标 Runtime 的 `enter()` 下做。
fn drop_with_enter<T: Send>(rt: tokio::runtime::Handle, value: T) {
    let _ = off_ui(move || {
        let _enter = rt.enter();
        drop(value);
    });
}

/// 在超时内完成 TCP、握手和认证。超时映射成 `SshTimeout`。
async fn connect_and_auth(
    ssh_option: &SshOption,
    connect_timeout: Duration,
    via_proxy: Option<&DetectedProxy>,
) -> AnyResult<client::Handle<ClientHandler>> {
    let via_proxy = via_proxy.cloned();
    let fut = async {
        // russh 0.67 起 Config 标了 non_exhaustive，只能先 default 再改字段。
        let mut client_config = client::Config::default();
        client_config.keepalive_interval = Some(Duration::from_secs(30));
        let config = Arc::new(client_config);
        let mut session = if let Some(proxy) = via_proxy {
            let host = ssh_option.host.clone();
            let port = ssh_option.port;
            // HTTPS：先和代理做 TLS 再 CONNECT。HTTP / SOCKS 仍是握完手的 TCP。
            if proxy.proxy_type == "https" {
                let stream = open_https_proxy_stream(&proxy, &host, port).await?;
                client::connect_stream(Arc::clone(&config), stream, ClientHandler).await?
            } else {
                let tcp = tokio::task::spawn_blocking(move || {
                    open_tcp_via_proxy(&proxy, &host, port, connect_timeout)
                })
                .await
                .map_err(|err| anyhow::anyhow!("SSH proxy task failed: {err}"))??;
                // russh 要非阻塞的 tokio 流；超时已在握手后清掉
                tcp.set_nonblocking(true).map_err(|err| {
                    anyhow::Error::from(AppError::ProxyHandshakeFailed {
                        detail: err.to_string(),
                    })
                })?;
                let stream = tokio::net::TcpStream::from_std(tcp).map_err(|err| {
                    anyhow::Error::from(AppError::ProxyHandshakeFailed {
                        detail: err.to_string(),
                    })
                })?;
                client::connect_stream(config, stream, ClientHandler).await?
            }
        } else {
            client::connect(
                config,
                ssh_socket_addr(&ssh_option.host, ssh_option.port),
                ClientHandler,
            )
            .await?
        };
        authenticate(&mut session, ssh_option).await?;
        Ok(session)
    };
    match timeout(connect_timeout, fut).await {
        Ok(result) => result,
        Err(_) => {
            info!("SSH 连接超时（{}s）", connect_timeout.as_secs());
            anyhow::bail!(AppError::SshTimeout);
        }
    }
}

/// 密码、私钥文件，或本机 SSH Agent。用户名为空时用 `root`。
/// Agent 不读连接里的私钥：向本机 agent 要公钥，由它签名。
async fn authenticate(
    session: &mut client::Handle<ClientHandler>,
    ssh_option: &SshOption,
) -> AnyResult<()> {
    let username = if ssh_option.username.is_empty() {
        "root"
    } else {
        &ssh_option.username
    };

    match ssh_option.login_type.as_str() {
        "pwd" | "" => {
            info!("开始 SSH 密码认证，用户: {}", username);
            let result = session
                .authenticate_password(username, &ssh_option.password)
                .await;
            check_auth_result(result, username)?;
        }
        "pkfile" => {
            if ssh_option.pkfile.is_empty() {
                anyhow::bail!(AppError::SshKeyFileEmpty);
            }
            let passphrase = if ssh_option.passphrase.is_empty() {
                None
            } else {
                Some(ssh_option.passphrase.as_str())
            };
            let key_pair =
                russh::keys::load_secret_key(parse_path(&ssh_option.pkfile), passphrase)?;
            let key_pair = PrivateKeyWithHashAlg::new(Arc::new(key_pair), None);
            info!("开始 SSH 公钥认证，用户: {}", username);
            let result = session.authenticate_publickey(username, key_pair).await;
            check_auth_result(result, username)?;
        }
        "agent" => {
            info!("开始 SSH Agent 认证，用户: {}", username);
            authenticate_agent(session, username).await?;
        }
        other => {
            anyhow::bail!(AppError::SshLoginMethodNotSupported {
                method: other.into()
            });
        }
    }
    info!("SSH 认证成功，用户: {}", username);
    Ok(())
}

/// 找本机 Agent 再逐把钥匙试登录。连上哪一个就只用哪一个，认证失败不换下一个 Agent。
async fn authenticate_agent(
    session: &mut client::Handle<ClientHandler>,
    username: &str,
) -> AnyResult<()> {
    #[cfg(unix)]
    {
        let path = resolve_unix_agent_sock()?;
        let mut agent = AgentClient::connect_uds(&path).await.map_err(|err| {
            info!("连接 SSH Agent 失败 {path}: {err}");
            anyhow::Error::from(AppError::SshAgentUnavailable)
        })?;
        try_agent_keys(session, username, &mut agent).await
    }
    #[cfg(windows)]
    {
        authenticate_agent_windows(session, username).await
    }
}

/// Unix：先用进程环境里的 `SSH_AUTH_SOCK`。macOS 从桌面启动时常没有这个变量，再问一次 launchctl。
#[cfg(unix)]
fn resolve_unix_agent_sock() -> AnyResult<String> {
    let from_env = std::env::var("SSH_AUTH_SOCK").ok();
    if let Some(path) = pick_agent_sock(from_env.as_deref(), agent_sock_exists) {
        return Ok(path);
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = launchctl_auth_sock() {
        info!("SSH_AUTH_SOCK 来自 launchctl: {path}");
        return Ok(path);
    }
    info!("未找到可用的 SSH_AUTH_SOCK");
    anyhow::bail!(AppError::SshAgentUnavailable);
}

#[cfg(target_os = "macos")]
fn launchctl_auth_sock() -> Option<String> {
    let output = std::process::Command::new("launchctl")
        .args(["getenv", "SSH_AUTH_SOCK"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    pick_agent_sock(Some(text.trim()), agent_sock_exists)
}

#[cfg(unix)]
fn agent_sock_exists(path: &str) -> bool {
    std::path::Path::new(path).exists()
}

/// 环境变量给出的套接字路径。空白、或调用方认为文件不存在时丢掉。
/// 只在 Unix 上用：Windows Agent 走命名管道，不查本地套接字文件。
#[cfg(unix)]
fn pick_agent_sock(env_value: Option<&str>, exists: impl Fn(&str) -> bool) -> Option<String> {
    let path = env_value?.trim();
    if path.is_empty() || !exists(path) {
        None
    } else {
        Some(path.to_string())
    }
}

/// Windows：环境里的命名管道（若有）→ OpenSSH 默认管道 → Pageant。
/// OpenSSH Authentication Agent 服务默认常是停的，Pageant 是 PuTTY 那条路。
#[cfg(windows)]
async fn authenticate_agent_windows(
    session: &mut client::Handle<ClientHandler>,
    username: &str,
) -> AnyResult<()> {
    const OPENSSH_PIPE: &str = r"\\.\pipe\openssh-ssh-agent";
    let custom = std::env::var("SSH_AUTH_SOCK")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| value.starts_with(r"\\") && value != OPENSSH_PIPE);
    if let Some(pipe) = custom {
        match AgentClient::connect_named_pipe(&pipe).await {
            Ok(mut agent) => return try_agent_keys(session, username, &mut agent).await,
            Err(err) => info!("SSH_AUTH_SOCK 管道不可用 {pipe}: {err}"),
        }
    }
    match AgentClient::connect_named_pipe(OPENSSH_PIPE).await {
        Ok(mut agent) => return try_agent_keys(session, username, &mut agent).await,
        Err(err) => info!("OpenSSH Agent 不可用: {err}"),
    }
    match AgentClient::connect_pageant().await {
        Ok(mut agent) => try_agent_keys(session, username, &mut agent).await,
        Err(err) => {
            info!("Pageant 不可用: {err}");
            anyhow::bail!(AppError::SshAgentUnavailable);
        }
    }
}

/// 列出 Agent 里的公钥和证书，逐个让它签名。服务器拒绝或这一把签失败就试下一把。
async fn try_agent_keys<S>(
    session: &mut client::Handle<ClientHandler>,
    username: &str,
    agent: &mut AgentClient<S>,
) -> AnyResult<()>
where
    S: AgentStream + Unpin + Send,
{
    let identities = agent.request_identities().await.map_err(|err| {
        info!("读取 SSH Agent 钥匙失败: {err}");
        anyhow::Error::from(AppError::SshAgentUnavailable)
    })?;
    if identities.is_empty() {
        anyhow::bail!(AppError::SshAgentEmpty);
    }
    let rsa_hash = rsa_sign_hash(session).await;
    for identity in identities {
        let comment = identity.comment().to_string();
        let outcome = match identity {
            AgentIdentity::PublicKey { key, .. } => {
                let hash = sign_hash_for(key.algorithm(), rsa_hash);
                info!("尝试 Agent 公钥 {comment}");
                session
                    .authenticate_publickey_with(username, key, hash, agent)
                    .await
            }
            AgentIdentity::Certificate { certificate, .. } => {
                let hash = sign_hash_for(certificate.algorithm(), rsa_hash);
                info!("尝试 Agent 证书 {comment}");
                session
                    .authenticate_certificate_with(username, certificate, hash, agent)
                    .await
            }
        };
        match outcome {
            Ok(AuthResult::Success) => {
                info!("SSH Agent 认证成功，用户: {username}，钥匙: {comment}");
                return Ok(());
            }
            Ok(AuthResult::Failure {
                remaining_methods,
                partial_success,
            }) => {
                info!(
                    "Agent 钥匙被拒绝 {comment}，剩余方法: {remaining_methods:?}，部分成功: {partial_success}"
                );
            }
            Err(err) => info!("Agent 签名失败 {comment}: {err}"),
        }
    }
    anyhow::bail!(AppError::SshAuthFailed);
}

/// 服务器声明的 RSA 签名哈希。没有 server-sig-algs 时用 sha256，避开老的 ssh-rsa。
async fn rsa_sign_hash(session: &client::Handle<ClientHandler>) -> Option<HashAlg> {
    match session.best_supported_rsa_hash().await {
        Ok(Some(alg)) => alg,
        Ok(None) => Some(HashAlg::Sha256),
        Err(err) => {
            info!("读取 SSH server-sig-algs 失败，RSA 使用 sha256: {err}");
            Some(HashAlg::Sha256)
        }
    }
}

fn sign_hash_for(algorithm: Algorithm, rsa_hash: Option<HashAlg>) -> Option<HashAlg> {
    match algorithm {
        Algorithm::Rsa { .. } => rsa_hash,
        _ => None,
    }
}

/// 只有 `AuthResult::Success` 算通过，其余都是认证失败。
fn check_auth_result(result: Result<AuthResult, russh::Error>, username: &str) -> AnyResult<()> {
    match result {
        Ok(AuthResult::Success) => Ok(()),
        Ok(AuthResult::Failure {
            remaining_methods,
            partial_success,
        }) => {
            info!(
                "SSH 认证失败，用户: {}, 剩余方法: {:?}, 部分成功: {}",
                username, remaining_methods, partial_success
            );
            anyhow::bail!(AppError::SshAuthFailed);
        }
        Err(e) => {
            info!("SSH 认证异常，用户: {}, 错误: {}", username, e);
            anyhow::bail!(AppError::SshAuthFailed);
        }
    }
}

thread_local! {
    static IN_OFF_UI: Cell<bool> = const { Cell::new(false) };
}

/// 换一条普通 OS 线程再跑 `f`（深栈 + 可 `enter` tokio）。
/// 已在这类线程上则直接跑，避免 `reconnect` 套 `open_channel` 再套一层。
fn off_ui<T: Send>(f: impl FnOnce() -> T + Send) -> Result<T, String> {
    if IN_OFF_UI.get() {
        return Ok(f());
    }
    std::thread::scope(|s| {
        s.spawn(|| {
            IN_OFF_UI.set(true);
            f()
        })
        .join()
    })
    .map_err(panic_message)
}

/// 把工作线程 panic 的 payload 收成一句错误文本。
fn panic_message(payload: Box<dyn Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "SSH worker thread panicked".into()
    }
}

/// `off_ui` 的 `io::Result` 版本。线程 panic 变成 IO 错误。
fn off_ui_io<T: Send>(f: impl FnOnce() -> io::Result<T> + Send) -> io::Result<T> {
    off_ui(f).unwrap_or_else(|msg| Err(io::Error::other(msg)))
}

/// `off_ui` 的 `RedisResult` 版本。线程 panic 变成 Redis IO 错误。
fn off_ui_redis<T: Send>(f: impl FnOnce() -> RedisResult<T> + Send) -> RedisResult<T> {
    off_ui(f).unwrap_or_else(|msg| Err(RedisError::from(io::Error::other(msg))))
}

/// `off_ui` 的 `anyhow` 版本。线程 panic 变成 `bail`。
fn off_ui_any<T: Send>(f: impl FnOnce() -> AnyResult<T> + Send) -> AnyResult<T> {
    off_ui(f).unwrap_or_else(|msg| anyhow::bail!(msg))
}

/// russh 要的 `host:port`。裸 IPv6 加方括号。
fn ssh_socket_addr(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// Dialer 只能返回 `RedisError`，把 anyhow 收成 IO 错误。
fn any_to_redis(err: anyhow::Error) -> RedisError {
    RedisError::from(io::Error::other(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::MethodSet;

    /// 只有 Success 算通过，失败结果记成认证失败。
    #[test]
    fn auth_only_success_passes() {
        assert!(check_auth_result(Ok(AuthResult::Success), "u").is_ok());
        let err = check_auth_result(
            Ok(AuthResult::Failure {
                remaining_methods: MethodSet::empty(),
                partial_success: false,
            }),
            "u",
        );
        assert!(err.is_err());
    }

    /// 空白和调用方判定不存在的套接字路径都不采用。
    #[cfg(unix)]
    #[test]
    fn pick_agent_sock_skips_blank_and_missing() {
        assert_eq!(pick_agent_sock(None, |_| true), None);
        assert_eq!(pick_agent_sock(Some("  "), |_| true), None);
        assert_eq!(pick_agent_sock(Some("/tmp/agent.sock"), |_| false), None);
        assert_eq!(
            pick_agent_sock(Some(" /tmp/agent.sock "), |_| true).as_deref(),
            Some("/tmp/agent.sock")
        );
    }

    /// 裸 IPv6 加方括号，已有括号和普通主机不再改。
    #[test]
    fn socket_addr_brackets_bare_ipv6() {
        assert_eq!(ssh_socket_addr("::1", 22), "[::1]:22");
        assert_eq!(ssh_socket_addr("[::1]", 22), "[::1]:22");
        assert_eq!(ssh_socket_addr("bastion", 22), "bastion:22");
    }
}
