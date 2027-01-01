//! PathHash：PHPATHSCAN / PHSCAN 浏览，PHSET / PHDEL / PHPATHDEL 写入，以及全量读出。

use crate::model::*;
use crate::support::convert::ui_hash_value;
use crate::support::util::*;
use anyhow::bail;
use parking_lot::MutexGuard;
use redis::{Commands, Value};

/// 一页路径或字段。`in_path` 为 true 时走 PHSCAN，否则 PHPATHSCAN。
pub fn field_scan_pathhash_page(
    conn: &mut MutexGuard<impl Commands>,
    key: &RedisKey,
    param: &FieldScanParam,
    bytes_format: &BytesFormat,
    cc: &mut ScanCursor,
) -> AnyResult<serde_json::Value> {
    if param.exact {
        return field_scan_pathhash_exact(conn, key, param, bytes_format, cc);
    }
    let count = if param.count == 0 { 20 } else { param.count };
    if let Some(path) = pathhash_selected_path(param, bytes_format)? {
        let cursor = if cc.now_cursor == 0 && cc.stream_cursor.is_empty() {
            "0".to_string()
        } else if !cc.stream_cursor.is_empty() {
            cc.stream_cursor.clone()
        } else {
            cc.now_cursor.to_string()
        };
        let mut cmd = redis::cmd("PHSCAN");
        cmd.arg(key).arg(&path).arg(&cursor);
        let pattern = param.pattern.trim();
        if !pattern.is_empty() && pattern != "*" {
            cmd.arg("MATCH").arg(pattern);
        }
        cmd.arg("COUNT").arg(count);
        let raw: Value = cmd.query(conn)?;
        let (next, pairs) = parse_phscan_reply(raw)?;
        apply_scan_cursor(cc, &next, false);
        Ok(serde_json::to_value(ui_hash_value(&pairs, bytes_format))?)
    } else {
        // PHPATHSCAN 游标是 `1:6170702f617069` 这类不透明字符串，放进 stream_cursor
        let cursor = if cc.stream_cursor.is_empty() {
            "0"
        } else {
            cc.stream_cursor.as_str()
        };
        let mut cmd = redis::cmd("PHPATHSCAN");
        cmd.arg(key).arg(cursor);
        let prefix = param.pattern.trim();
        if !prefix.is_empty() && prefix != "*" {
            cmd.arg("PREFIX").arg(prefix);
        }
        cmd.arg("COUNT").arg(count);
        let raw: Value = cmd.query(conn)?;
        let (next, paths) = parse_phpathscan_reply(raw)?;
        apply_scan_cursor(cc, &next, true);
        let rows: Vec<RedisHashItem> = paths
            .into_iter()
            .map(|path| RedisHashItem {
                key: format_bytes(&path, bytes_format),
                value: String::new(),
                ttl: None,
            })
            .collect();
        Ok(serde_json::to_value(rows)?)
    }
}

fn field_scan_pathhash_exact(
    conn: &mut MutexGuard<impl Commands>,
    key: &RedisKey,
    param: &FieldScanParam,
    bytes_format: &BytesFormat,
    cc: &mut ScanCursor,
) -> AnyResult<serde_json::Value> {
    cc.finished = true;
    cc.now_cursor = 0;
    cc.stream_cursor.clear();
    // 精确查询的 match 是搜索框明文，与 Hash HGET 相同
    let member = param.pattern.as_bytes();
    if let Some(path) = pathhash_selected_path(param, bytes_format)? {
        let raw: Value = redis::cmd("PHGET")
            .arg(key)
            .arg(&path)
            .arg(member)
            .query(conn)?;
        let value = parse_phget_one(raw)?;
        let rows = match value {
            Some(bytes) => ui_hash_value(&[(member.to_vec(), bytes)], bytes_format),
            None => Vec::new(),
        };
        Ok(serde_json::to_value(rows)?)
    } else {
        let exists: i64 = redis::cmd("PHPATHEXISTS")
            .arg(key)
            .arg(member)
            .query(conn)?;
        let rows = if exists > 0 {
            vec![RedisHashItem {
                key: format_bytes(member, bytes_format),
                value: String::new(),
                ttl: None,
            }]
        } else {
            Vec::new()
        };
        Ok(serde_json::to_value(rows)?)
    }
}

/// 键长度：路径条数。PREFIX 过滤不改变这个总数。
pub fn pathhash_path_count_len(conn: &mut impl Commands, key: &RedisKey) -> AnyResult<usize> {
    let n: i64 = redis::cmd("PHPATHCOUNT").arg(key).query(conn)?;
    Ok(n.max(0) as usize)
}

pub fn pathhash_path_count0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisPathHashQuery,
) -> AnyResult<u64> {
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();
    let mut cmd = redis::cmd("PHPATHCOUNT");
    cmd.arg(&param.key);
    if !param.query.is_empty() {
        let prefix = parse_bytes(&param.query, &val_fmt)?;
        cmd.arg("PREFIX").arg(prefix);
    }
    let n: i64 = cmd.query(&mut conn)?;
    Ok(n.max(0) as u64)
}

pub fn pathhash_prefixes0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisPathHashQuery,
) -> AnyResult<Vec<String>> {
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();
    let query = parse_bytes(&param.query, &val_fmt)?;
    let raw: Value = redis::cmd("PHPREFIXES")
        .arg(&param.key)
        .arg(query)
        .query(&mut conn)?;
    let paths = parse_bulk_array(raw)?;
    Ok(paths
        .into_iter()
        .map(|p| format_bytes(&p, &val_fmt))
        .collect())
}

pub fn pathhash_write(
    conn: &mut impl Commands,
    key: &RedisKey,
    path: &[u8],
    pairs: &[(Vec<u8>, Vec<u8>)],
) -> AnyResult<()> {
    if pairs.is_empty() {
        bail!("pathhash field is required");
    }
    let mut cmd = redis::cmd("PHSET");
    cmd.arg(key).arg(path).arg("FIELDS").arg(pairs.len());
    for (field, value) in pairs {
        cmd.arg(field).arg(value);
    }
    let _: Value = cmd.query(conn)?;
    Ok(())
}

pub fn pathhash_field_get(
    conn: &mut impl Commands,
    key: &RedisKey,
    path: &[u8],
    field: &[u8],
) -> AnyResult<Option<Vec<u8>>> {
    let raw: Value = redis::cmd("PHGET")
        .arg(key)
        .arg(path)
        .arg(field)
        .query(conn)?;
    parse_phget_one(raw)
}

pub fn pathhash_field_del(
    conn: &mut impl Commands,
    key: &RedisKey,
    path: &[u8],
    field: &[u8],
) -> AnyResult<()> {
    let _: i64 = redis::cmd("PHDEL")
        .arg(key)
        .arg(path)
        .arg(field)
        .query(conn)?;
    Ok(())
}

pub fn pathhash_path_del(
    conn: &mut impl Commands,
    key: &RedisKey,
    path: &[u8],
    with_subpaths: bool,
) -> AnyResult<()> {
    let mut cmd = redis::cmd("PHPATHDEL");
    cmd.arg(key).arg(path);
    if with_subpaths {
        cmd.arg("WITHSUBPATHS");
    }
    let _: i64 = cmd.query(conn)?;
    Ok(())
}

/// 全量路径 + 各路径字段，供复制为命令和命令模式迁移。
pub fn pathhash_read_all(
    conn: &mut impl Commands,
    key: &RedisKey,
) -> AnyResult<Vec<(Vec<u8>, Vec<(Vec<u8>, Vec<u8>)>)>> {
    let mut out = Vec::new();
    let mut cursor = "0".to_string();
    loop {
        let raw: Value = redis::cmd("PHPATHSCAN")
            .arg(key)
            .arg(&cursor)
            .arg("COUNT")
            .arg(200)
            .query(conn)?;
        let (next, paths) = parse_phpathscan_reply(raw)?;
        for path in paths {
            let raw: Value = redis::cmd("PHGETALL").arg(key).arg(&path).query(conn)?;
            let pairs = parse_phgetall(raw)?;
            out.push((path, pairs));
        }
        if next == "0" {
            break;
        }
        cursor = next;
    }
    Ok(out)
}

pub fn pathhash_write_all(
    conn: &mut impl Commands,
    key: &RedisKey,
    paths: &[(Vec<u8>, Vec<(Vec<u8>, Vec<u8>)>)],
) -> AnyResult<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut cmd = redis::cmd("PHMSET");
    cmd.arg(key);
    let mut wrote = false;
    for (path, pairs) in paths {
        if pairs.is_empty() {
            continue;
        }
        wrote = true;
        cmd.arg(path).arg("FIELDS").arg(pairs.len());
        for (field, value) in pairs {
            cmd.arg(field).arg(value);
        }
    }
    if !wrote {
        return Ok(());
    }
    let _: Value = cmd.query(conn)?;
    Ok(())
}

pub fn pathhash_path_bytes(path: Option<&str>, val_fmt: &BytesFormat) -> AnyResult<Vec<u8>> {
    match path {
        Some(p) => parse_bytes(p, val_fmt),
        None => Ok(Vec::new()),
    }
}

fn pathhash_selected_path(
    param: &FieldScanParam,
    bytes_format: &BytesFormat,
) -> AnyResult<Option<Vec<u8>>> {
    match param.meta.as_ref().and_then(|m| m.pathhash_path.as_ref()) {
        Some(path) => Ok(Some(parse_bytes(path, bytes_format)?)),
        None => Ok(None),
    }
}

fn apply_scan_cursor(cc: &mut ScanCursor, next: &str, path_scan: bool) {
    if next == "0" {
        cc.finished = true;
        cc.now_cursor = 0;
        cc.stream_cursor.clear();
        return;
    }
    cc.finished = false;
    if path_scan {
        cc.stream_cursor = next.to_string();
        cc.now_cursor = 0;
    } else {
        cc.stream_cursor = next.to_string();
        cc.now_cursor = next.parse::<u64>().unwrap_or(0);
    }
}

fn parse_phpathscan_reply(raw: Value) -> AnyResult<(String, Vec<Vec<u8>>)> {
    let items = value_array(raw)?;
    if items.len() < 2 {
        bail!("PHPATHSCAN reply is not a pair");
    }
    let cursor = cursor_to_string(&items[0]);
    let paths = parse_bulk_array(items[1].clone())?;
    Ok((cursor, paths))
}

fn parse_phscan_reply(raw: Value) -> AnyResult<(String, Vec<(Vec<u8>, Vec<u8>)>)> {
    let items = value_array(raw)?;
    if items.len() < 2 {
        bail!("PHSCAN reply is not a pair");
    }
    let cursor = cursor_to_string(&items[0]);
    let pairs = parse_phgetall(items[1].clone())?;
    Ok((cursor, pairs))
}

fn parse_phget_one(raw: Value) -> AnyResult<Option<Vec<u8>>> {
    match raw {
        Value::Nil => Ok(None),
        Value::Array(items) => match items.into_iter().next() {
            None | Some(Value::Nil) => Ok(None),
            Some(v) => Ok(Some(redis_value_to_bulk_bytes(v))),
        },
        other => Ok(Some(redis_value_to_bulk_bytes(other))),
    }
}

pub fn parse_phgetall(raw: Value) -> AnyResult<Vec<(Vec<u8>, Vec<u8>)>> {
    match raw {
        Value::Nil => Ok(Vec::new()),
        Value::Map(pairs) => Ok(pairs
            .into_iter()
            .map(|(k, v)| (redis_value_to_bulk_bytes(k), redis_value_to_bulk_bytes(v)))
            .collect()),
        Value::Array(items) => {
            if items.len() % 2 != 0 {
                bail!("PHGETALL reply length is odd");
            }
            let mut out = Vec::with_capacity(items.len() / 2);
            let mut iter = items.into_iter();
            while let (Some(k), Some(v)) = (iter.next(), iter.next()) {
                out.push((redis_value_to_bulk_bytes(k), redis_value_to_bulk_bytes(v)));
            }
            Ok(out)
        }
        other => bail!("unexpected PHGETALL reply: {other:?}"),
    }
}

fn parse_bulk_array(raw: Value) -> AnyResult<Vec<Vec<u8>>> {
    match raw {
        Value::Nil => Ok(Vec::new()),
        Value::Array(items) => Ok(items.into_iter().map(redis_value_to_bulk_bytes).collect()),
        other => bail!("expected array reply: {other:?}"),
    }
}

fn value_array(raw: Value) -> AnyResult<Vec<Value>> {
    match raw {
        Value::Array(items) => Ok(items),
        other => bail!("expected array reply: {other:?}"),
    }
}

fn cursor_to_string(v: &Value) -> String {
    match v {
        Value::BulkString(b) => String::from_utf8_lossy(b).into_owned(),
        Value::SimpleString(s) => s.clone(),
        Value::Int(i) => i.to_string(),
        Value::Nil => "0".into(),
        other => redis_value_to_bulk_bytes(other.clone())
            .into_iter()
            .map(|b| b as char)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_resp2_getall_pairs() {
        let raw = Value::Array(vec![
            Value::BulkString(b"host".to_vec()),
            Value::BulkString(b"local".to_vec()),
        ]);
        let pairs = parse_phgetall(raw).unwrap();
        assert_eq!(pairs, vec![(b"host".to_vec(), b"local".to_vec())]);
    }

    #[test]
    fn parse_phget_array_or_nil() {
        let hit =
            parse_phget_one(Value::Array(vec![Value::BulkString(b"local".to_vec())])).unwrap();
        assert_eq!(hit, Some(b"local".to_vec()));
        assert_eq!(parse_phget_one(Value::Nil).unwrap(), None);
        assert_eq!(
            parse_phget_one(Value::Array(vec![Value::Nil])).unwrap(),
            None
        );
    }

    #[test]
    fn parse_phscan_pair() {
        let raw = Value::Array(vec![
            Value::BulkString(b"0".to_vec()),
            Value::Array(vec![
                Value::BulkString(b"host".to_vec()),
                Value::BulkString(b"local".to_vec()),
            ]),
        ]);
        let (cursor, pairs) = parse_phscan_reply(raw).unwrap();
        assert_eq!(cursor, "0");
        assert_eq!(pairs.len(), 1);
    }
}
