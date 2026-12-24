//! MONITOR / 发布订阅 / 键通知共用：读线程逐条解析后送入通道，刷新线程按时间窗口或条数上限
//! 合成一批再 `emit`。避免每条 Redis 消息一次 IPC。
//!
//! 读连接保持阻塞（不设短超时）：redis-rs 在 `recv_response` 超时后会把下一条回复记入
//! `messages_to_skip`，空闲探测会吞掉后续真实消息。空闲时由刷新线程 `recv_timeout` 把未满一批的数据推出去。

use serde::Serialize;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// 合批窗口：约 100ms，低频时单条也能很快上屏
pub const STREAM_FLUSH_INTERVAL: Duration = Duration::from_millis(100);
/// 单批上限：高压时提前推出，避免一批过大
pub const STREAM_BATCH_MAX: usize = 1000;

/// 启动刷新线程，返回给读线程投递事件的发送端。
///
/// 通道有界：刷新跟不上时读线程阻塞，把压力留在 Redis 输出缓冲，而不是在进程里堆无限事件。
/// 读线程退出并丢掉 Sender 后，刷新线程会推出剩余批次再结束。
pub fn spawn_batch_emitter<T>(app_handle: AppHandle, event_name: &'static str) -> SyncSender<T>
where
    T: Serialize + Send + 'static,
{
    let (tx, rx) = mpsc::sync_channel::<T>(STREAM_BATCH_MAX);
    thread::spawn(move || emit_loop(app_handle, event_name, rx));
    tx
}

fn emit_loop<T: Serialize>(app_handle: AppHandle, event_name: &'static str, rx: Receiver<T>) {
    let mut buf: Vec<T> = Vec::new();
    let mut last_flush = Instant::now();
    loop {
        let wait = STREAM_FLUSH_INTERVAL
            .checked_sub(last_flush.elapsed())
            .unwrap_or(Duration::ZERO);
        match rx.recv_timeout(wait) {
            Ok(item) => {
                buf.push(item);
                if should_flush(buf.len(), last_flush.elapsed()) {
                    emit_batch(&app_handle, event_name, &mut buf);
                    last_flush = Instant::now();
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                emit_batch(&app_handle, event_name, &mut buf);
                last_flush = Instant::now();
            }
            Err(RecvTimeoutError::Disconnected) => {
                emit_batch(&app_handle, event_name, &mut buf);
                break;
            }
        }
    }
}

/// 有数据且达到条数上限或超过合批窗口时推出。
pub fn should_flush(len: usize, elapsed: Duration) -> bool {
    len > 0 && (len >= STREAM_BATCH_MAX || elapsed >= STREAM_FLUSH_INTERVAL)
}

fn emit_batch<T: Serialize>(app_handle: &AppHandle, event_name: &str, buf: &mut Vec<T>) {
    if buf.is_empty() {
        return;
    }
    let _ = app_handle.emit(event_name, buf.as_slice());
    buf.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 空缓冲不刷；满 1000 条或满 100ms 才刷。
    #[test]
    fn flush_when_full_or_interval_elapsed() {
        assert!(!should_flush(0, STREAM_FLUSH_INTERVAL));
        assert!(!should_flush(1, Duration::from_millis(99)));
        assert!(should_flush(1, STREAM_FLUSH_INTERVAL));
        assert!(should_flush(STREAM_BATCH_MAX, Duration::from_millis(0)));
        assert!(!should_flush(
            STREAM_BATCH_MAX - 1,
            Duration::from_millis(0)
        ));
    }
}
