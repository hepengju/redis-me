//! 模块类型写入：TopK / Trie / Bloom 家族 / CMS / TDigest。
//! 新建键先 RESERVE / INIT / CREATE，写入失败则清掉刚建的键。PathHash 写入在 `pathhash`。

use crate::model::*;
use crate::support::util::*;
use anyhow::{Context, bail};
use parking_lot::MutexGuard;
use redis::{Commands, Value};

/// 写入 Trie。`field_value` 是词条，`field_score` 是分数，`field_key` 是可选 payload。
/// 新建键至少一条；任一条失败则删掉刚建的键。
pub(crate) fn trie_write(
    conn: &mut MutexGuard<impl Commands>,
    key: &RedisKey,
    create: bool,
    incr: bool,
    fields: &[RedisFieldValue],
    val_fmt: &BytesFormat,
) -> AnyResult<()> {
    let cmds = trie_add_cmds(key, fields, val_fmt, incr)?;
    if create && cmds.is_empty() {
        bail!("trie term is required");
    }
    for cmd in &cmds {
        if let Err(e) = cmd.query::<i64>(conn) {
            if create {
                let _: redis::RedisResult<()> = conn.del(key);
            }
            return Err(e.into());
        }
    }
    Ok(())
}

/// 先整批校验再组装 `FT.SUGADD`。空词条、0 字节、非有限分数直接拒绝。
/// 空词条的 `FT.SUGADD` 会建出空键且返回 0，所以这里拦住。
fn trie_add_cmds(
    key: &RedisKey,
    fields: &[RedisFieldValue],
    val_fmt: &BytesFormat,
    incr: bool,
) -> AnyResult<Vec<redis::Cmd>> {
    if fields.is_empty() {
        bail!("trie term is required");
    }
    let mut cmds = Vec::with_capacity(fields.len());
    for f in fields {
        let term = parse_bytes(&f.field_value, val_fmt)?;
        if term.is_empty() {
            bail!("trie term is required");
        }
        if term.contains(&0) {
            bail!("trie term cannot contain NUL byte");
        }
        if !f.field_score.is_finite() {
            bail!("trie score must be a finite number");
        }
        let payload = if f.field_key.is_empty() {
            Vec::new()
        } else {
            parse_bytes(&f.field_key, val_fmt)?
        };
        let mut cmd = redis::cmd("FT.SUGADD");
        cmd.arg(key).arg(term).arg(f.field_score);
        if incr {
            cmd.arg("INCR");
        }
        if !payload.is_empty() {
            cmd.arg("PAYLOAD").arg(payload);
        }
        cmds.push(cmd);
    }
    Ok(cmds)
}

/// `TOPK.INCRBY` 单项增量上限
const TOPK_INCREMENT_MAX: u32 = 100_000;

/// 写入 Bloom / BloomFltr。元素走 `field_value`。
/// `create` 时先 `BF.RESERVE`，元素可空；写入已有键用 `BF.INSERT … NOCREATE ITEMS`，
/// 避免键过期后被悄悄重建成默认参数。
pub(crate) fn bloom_write(
    conn: &mut MutexGuard<impl Commands>,
    key: &RedisKey,
    create: bool,
    error_rate: Option<f64>,
    capacity: Option<u64>,
    nonscaling: bool,
    fields: &[RedisFieldValue],
    val_fmt: &BytesFormat,
) -> AnyResult<()> {
    let items = bloom_items(fields, val_fmt)?;
    if !create {
        if items.is_empty() {
            bail!("bloom element is required");
        }
        let _: Value = bloom_insert_cmd(key, &items)?.query(conn)?;
        return Ok(());
    }
    let error_rate = error_rate
        .filter(|r| r.is_finite() && *r > 0.0 && *r < 1.0)
        .context("bloom error rate must be between 0 and 1")?;
    let capacity = capacity
        .filter(|c| *c > 0)
        .context("bloom capacity must be positive")?;
    // 先组装写入命令，元素不合法时不会留下空键
    let insert = if items.is_empty() {
        None
    } else {
        Some(bloom_insert_cmd(key, &items)?)
    };
    let mut reserve = redis::cmd("BF.RESERVE");
    reserve.arg(key).arg(error_rate).arg(capacity);
    if nonscaling {
        reserve.arg("NONSCALING");
    }
    let _: () = reserve.query(conn)?;
    if let Some(insert) = insert
        && let Err(e) = insert.query::<Value>(conn)
    {
        // 清掉刚建的键，用户改完可以直接重试
        let _: redis::RedisResult<()> = conn.del(key);
        return Err(e.into());
    }
    Ok(())
}

/// 跳过空行，其余按 val_fmt 解码。Bloom 按原始字节保存，允许 0 字节。
fn bloom_items(fields: &[RedisFieldValue], val_fmt: &BytesFormat) -> AnyResult<Vec<Vec<u8>>> {
    let mut items = Vec::new();
    for f in fields {
        if f.field_value.is_empty() {
            continue;
        }
        let bytes = parse_bytes(&f.field_value, val_fmt)?;
        if bytes.is_empty() {
            continue;
        }
        items.push(bytes);
    }
    Ok(items)
}

/// `BF.INSERT key NOCREATE ITEMS item [item ...]`
fn bloom_insert_cmd(key: &RedisKey, items: &[Vec<u8>]) -> AnyResult<redis::Cmd> {
    if items.is_empty() {
        bail!("bloom element is required");
    }
    let mut cmd = redis::cmd("BF.INSERT");
    cmd.arg(key).arg("NOCREATE").arg("ITEMS");
    for item in items {
        cmd.arg(item);
    }
    Ok(cmd)
}

/// 写入 Cuckoo。元素走 `field_value`，允许重复加入。
/// `create` 时先 `CF.RESERVE`，元素可空；写入已有键用 `CF.INSERT` / `CF.INSERTNX … NOCREATE ITEMS`。
pub(crate) fn cuckoo_write(
    conn: &mut MutexGuard<impl Commands>,
    key: &RedisKey,
    create: bool,
    capacity: Option<u64>,
    nx: bool,
    fields: &[RedisFieldValue],
    val_fmt: &BytesFormat,
) -> AnyResult<()> {
    let items = bloom_items(fields, val_fmt)?;
    if !create {
        if items.is_empty() {
            bail!("cuckoo element is required");
        }
        let _: Value = cuckoo_insert_cmd(key, &items, nx, true)?.query(conn)?;
        return Ok(());
    }
    let capacity = capacity
        .filter(|c| *c > 0)
        .context("cuckoo capacity must be positive")?;
    let insert = if items.is_empty() {
        None
    } else {
        Some(cuckoo_insert_cmd(key, &items, nx, false)?)
    };
    let _: () = redis::cmd("CF.RESERVE")
        .arg(key)
        .arg(capacity)
        .query(conn)?;
    if let Some(insert) = insert
        && let Err(e) = insert.query::<Value>(conn)
    {
        let _: redis::RedisResult<()> = conn.del(key);
        return Err(e.into());
    }
    Ok(())
}

/// `CF.INSERT` / `CF.INSERTNX`。写入已有键带 `NOCREATE`，避免键过期后被悄悄重建。
fn cuckoo_insert_cmd(
    key: &RedisKey,
    items: &[Vec<u8>],
    nx: bool,
    nocreate: bool,
) -> AnyResult<redis::Cmd> {
    if items.is_empty() {
        bail!("cuckoo element is required");
    }
    let mut cmd = redis::cmd(if nx { "CF.INSERTNX" } else { "CF.INSERT" });
    cmd.arg(key);
    if nocreate {
        cmd.arg("NOCREATE");
    }
    cmd.arg("ITEMS");
    for item in items {
        cmd.arg(item);
    }
    Ok(cmd)
}

/// 写入 CMS。`field_score` 是本次增量，须为正整数。
/// `create` 时先 `CMS.INITBYDIM`，元素可空；`CMS.INCRBY` 不会自动建键。
pub(crate) fn cms_write(
    conn: &mut MutexGuard<impl Commands>,
    key: &RedisKey,
    create: bool,
    width: Option<u64>,
    depth: Option<u64>,
    fields: &[RedisFieldValue],
    val_fmt: &BytesFormat,
) -> AnyResult<()> {
    if !create {
        let _: Value = cms_incr_cmd(key, fields, val_fmt)?.query(conn)?;
        return Ok(());
    }
    let width = width
        .filter(|w| *w > 0)
        .context("cms width must be positive")?;
    let depth = depth
        .filter(|d| *d > 0)
        .context("cms depth must be positive")?;
    let incr = if fields.iter().any(|f| !f.field_value.is_empty()) {
        Some(cms_incr_cmd(key, fields, val_fmt)?)
    } else {
        None
    };
    let _: () = redis::cmd("CMS.INITBYDIM")
        .arg(key)
        .arg(width)
        .arg(depth)
        .query(conn)?;
    if let Some(incr) = incr
        && let Err(e) = incr.query::<Value>(conn)
    {
        let _: redis::RedisResult<()> = conn.del(key);
        return Err(e.into());
    }
    Ok(())
}

/// `CMS.INCRBY key item increment [item increment ...]`。跳过空行。
fn cms_incr_cmd(
    key: &RedisKey,
    fields: &[RedisFieldValue],
    val_fmt: &BytesFormat,
) -> AnyResult<redis::Cmd> {
    let mut cmd = redis::cmd("CMS.INCRBY");
    cmd.arg(key);
    let mut n = 0usize;
    for f in fields {
        if f.field_value.is_empty() {
            continue;
        }
        let bytes = parse_bytes(&f.field_value, val_fmt)?;
        if bytes.is_empty() {
            continue;
        }
        let incr = f.field_score;
        if incr.fract() != 0.0 || incr < 1.0 || incr > i64::MAX as f64 {
            bail!("cms increment must be a positive integer");
        }
        cmd.arg(bytes);
        cmd.arg(incr as i64);
        n += 1;
    }
    if n == 0 {
        bail!("cms element is required");
    }
    Ok(cmd)
}

/// 写入 TDigest。观测值是明文数字。
/// `create` 时先 `TDIGEST.CREATE`，compression 可空；元素可空。`TDIGEST.ADD` 不会自动建键。
pub(crate) fn tdigest_write(
    conn: &mut MutexGuard<impl Commands>,
    key: &RedisKey,
    create: bool,
    compression: Option<u64>,
    fields: &[RedisFieldValue],
) -> AnyResult<()> {
    let values = tdigest_values(fields)?;
    if !create {
        if values.is_empty() {
            bail!("tdigest value is required");
        }
        let _: Value = tdigest_add_cmd(key, &values)?.query(conn)?;
        return Ok(());
    }
    if let Some(compression) = compression
        && compression == 0
    {
        bail!("tdigest compression must be positive");
    }
    let add = if values.is_empty() {
        None
    } else {
        Some(tdigest_add_cmd(key, &values)?)
    };
    let mut create_cmd = redis::cmd("TDIGEST.CREATE");
    create_cmd.arg(key);
    if let Some(compression) = compression {
        create_cmd.arg("COMPRESSION").arg(compression);
    }
    let _: () = create_cmd.query(conn)?;
    if let Some(add) = add
        && let Err(e) = add.query::<Value>(conn)
    {
        let _: redis::RedisResult<()> = conn.del(key);
        return Err(e.into());
    }
    Ok(())
}

fn tdigest_values(fields: &[RedisFieldValue]) -> AnyResult<Vec<String>> {
    let mut values = Vec::new();
    for field in fields {
        let text = field.field_value.trim();
        if text.is_empty() {
            continue;
        }
        let _: f64 = text
            .parse()
            .map_err(|_| anyhow::anyhow!("tdigest value must be a number"))?;
        values.push(text.to_string());
    }
    Ok(values)
}

fn tdigest_add_cmd(key: &RedisKey, values: &[String]) -> AnyResult<redis::Cmd> {
    if values.is_empty() {
        bail!("tdigest value is required");
    }
    let mut cmd = redis::cmd("TDIGEST.ADD");
    cmd.arg(key);
    for value in values {
        cmd.arg(value);
    }
    Ok(cmd)
}

/// 写入 TopK，`field_score` 是本次增量。
/// `create` 时先执行 `TOPK.RESERVE key k`，空元素跳过，全空得到空 TopK；
/// 否则写入已有键，键不存在由服务端报错。
pub(crate) fn topk_write(
    conn: &mut MutexGuard<impl Commands>,
    key: &RedisKey,
    create: bool,
    k: Option<u64>,
    fields: &[RedisFieldValue],
    val_fmt: &BytesFormat,
) -> AnyResult<()> {
    // 回复每项是被挤出的元素或 nil；转成 Vec 时夹在数组里的单项错误会抛出
    type Reply = Vec<Option<Vec<u8>>>;

    if !create {
        let _: Reply = topk_add_cmd(key, fields, val_fmt)?.query(conn)?;
        return Ok(());
    }
    let k = k.filter(|k| *k > 0).context("topk k must be positive")?;
    let fields: Vec<RedisFieldValue> = fields
        .iter()
        .filter(|f| !f.field_value.is_empty())
        .cloned()
        .collect();
    // 先组装写入命令，元素不合法时不会留下空键
    let add = if fields.is_empty() {
        None
    } else {
        Some(topk_add_cmd(key, &fields, val_fmt)?)
    };
    let _: () = redis::cmd("TOPK.RESERVE").arg(key).arg(k).query(conn)?;
    if let Some(add) = add
        && let Err(e) = add.query::<Reply>(conn)
    {
        // 清掉刚建的键，用户改完可以直接重试
        let _: redis::RedisResult<()> = conn.del(key);
        return Err(e.into());
    }
    Ok(())
}

/// 增量全为 1 用 `TOPK.ADD`，否则用 `TOPK.INCRBY`。
/// 服务端遇到非法增量时前面的元素已经写入，所以整批先校验。
/// TopK 按 C 字符串保存元素，含 0 字节会被截断，这里直接拒绝。
fn topk_add_cmd(
    key: &RedisKey,
    fields: &[RedisFieldValue],
    val_fmt: &BytesFormat,
) -> AnyResult<redis::Cmd> {
    if fields.is_empty() {
        bail!("topk element is required");
    }
    let incrby = fields.iter().any(|f| f.field_score != 1.0);
    let mut cmd = redis::cmd(if incrby { "TOPK.INCRBY" } else { "TOPK.ADD" });
    cmd.arg(key);
    for f in fields {
        let bytes = parse_bytes(&f.field_value, val_fmt)?;
        if bytes.is_empty() {
            bail!("topk element is required");
        }
        if bytes.contains(&0) {
            bail!("topk element cannot contain NUL byte");
        }
        let n = f.field_score;
        if n.fract() != 0.0 || !(1.0..=f64::from(TOPK_INCREMENT_MAX)).contains(&n) {
            bail!("topk increment must be an integer between 1 and {TOPK_INCREMENT_MAX}");
        }
        cmd.arg(bytes);
        if incrby {
            cmd.arg(n as u32);
        }
    }
    Ok(cmd)
}

#[cfg(test)]
mod trie_tests {
    use super::*;

    fn build(list: &[(&str, &str, f64)], incr: bool) -> AnyResult<Vec<Vec<String>>> {
        let key: RedisKey = "k".to_string().into();
        let fields: Vec<RedisFieldValue> = list
            .iter()
            .map(|(term, payload, score)| RedisFieldValue {
                field_key: (*payload).into(),
                field_value: (*term).into(),
                field_score: *score,
                field_ttl: -1,
                field_attrs: String::new(),
            })
            .collect();
        let cmds = trie_add_cmds(&key, &fields, &BytesFormat::UTF8, incr)?;
        Ok(cmds
            .iter()
            .map(|cmd| {
                cmd.args_iter()
                    .map(|arg| match arg {
                        redis::Arg::Simple(bytes) => String::from_utf8(bytes.to_vec()).unwrap(),
                        _ => unreachable!("command args are plain bytes"),
                    })
                    .collect()
            })
            .collect())
    }

    #[test]
    fn builds_sugadd_with_optional_incr_and_payload() {
        assert_eq!(
            build(&[("alice", "", 1.0)], false).unwrap(),
            [vec!["FT.SUGADD", "k", "alice", "1.0"]]
        );
        assert_eq!(
            build(&[("bob", "user-bob", 0.8)], true).unwrap(),
            [vec![
                "FT.SUGADD",
                "k",
                "bob",
                "0.8",
                "INCR",
                "PAYLOAD",
                "user-bob"
            ]]
        );
    }

    #[test]
    fn rejects_invalid_batch() {
        assert!(build(&[], false).is_err());
        assert!(build(&[("", "", 1.0)], false).is_err());
        assert!(build(&[("a\0b", "", 1.0)], false).is_err());
        assert!(build(&[("a", "", f64::NAN)], false).is_err());
        assert!(build(&[("a", "", f64::INFINITY)], false).is_err());
    }
}

#[cfg(test)]
mod bloom_tests {
    use super::*;

    fn cmd_args(cmd: &redis::Cmd) -> Vec<String> {
        cmd.args_iter()
            .map(|arg| match arg {
                redis::Arg::Simple(bytes) => String::from_utf8(bytes.to_vec()).unwrap(),
                _ => unreachable!("command args are plain bytes"),
            })
            .collect()
    }

    #[test]
    fn insert_uses_nocreate_items() {
        let key: RedisKey = "k".to_string().into();
        let cmd = bloom_insert_cmd(&key, &[b"alice".to_vec(), b"bob".to_vec()]).unwrap();
        assert_eq!(
            cmd_args(&cmd),
            ["BF.INSERT", "k", "NOCREATE", "ITEMS", "alice", "bob"]
        );
        assert!(bloom_insert_cmd(&key, &[]).is_err());
    }

    #[test]
    fn items_skip_empty_and_allow_nul() {
        let fields = [
            RedisFieldValue {
                field_key: String::new(),
                field_value: String::new(),
                field_score: 0.0,
                field_ttl: -1,
                field_attrs: String::new(),
            },
            RedisFieldValue {
                field_key: String::new(),
                field_value: "a\0b".into(),
                field_score: 0.0,
                field_ttl: -1,
                field_attrs: String::new(),
            },
        ];
        let items = bloom_items(&fields, &BytesFormat::UTF8).unwrap();
        assert_eq!(items, [b"a\0b".to_vec()]);
    }
}

#[cfg(test)]
mod cuckoo_cms_tests {
    use super::*;

    fn cmd_args(cmd: &redis::Cmd) -> Vec<String> {
        cmd.args_iter()
            .map(|arg| match arg {
                redis::Arg::Simple(bytes) => String::from_utf8(bytes.to_vec()).unwrap(),
                _ => unreachable!("command args are plain bytes"),
            })
            .collect()
    }

    #[test]
    fn cuckoo_insert_nocreate_and_nx() {
        let key: RedisKey = "k".to_string().into();
        let items = [b"alice".to_vec()];
        assert_eq!(
            cmd_args(&cuckoo_insert_cmd(&key, &items, false, true).unwrap()),
            ["CF.INSERT", "k", "NOCREATE", "ITEMS", "alice"]
        );
        assert_eq!(
            cmd_args(&cuckoo_insert_cmd(&key, &items, true, true).unwrap()),
            ["CF.INSERTNX", "k", "NOCREATE", "ITEMS", "alice"]
        );
        assert_eq!(
            cmd_args(&cuckoo_insert_cmd(&key, &items, false, false).unwrap()),
            ["CF.INSERT", "k", "ITEMS", "alice"]
        );
        assert!(cuckoo_insert_cmd(&key, &[], false, true).is_err());
    }

    #[test]
    fn cms_incrby_requires_positive_integer() {
        let key: RedisKey = "k".to_string().into();
        let fields = [RedisFieldValue {
            field_key: String::new(),
            field_value: "alice".into(),
            field_score: 3.0,
            field_ttl: -1,
            field_attrs: String::new(),
        }];
        assert_eq!(
            cmd_args(&cms_incr_cmd(&key, &fields, &BytesFormat::UTF8).unwrap()),
            ["CMS.INCRBY", "k", "alice", "3"]
        );
        let bad = [RedisFieldValue {
            field_key: String::new(),
            field_value: "alice".into(),
            field_score: 0.0,
            field_ttl: -1,
            field_attrs: String::new(),
        }];
        assert!(cms_incr_cmd(&key, &bad, &BytesFormat::UTF8).is_err());
    }
}

#[cfg(test)]
mod topk_tests {
    use super::*;
    use redis::FromRedisValue;

    fn build(list: &[(&str, f64)]) -> AnyResult<Vec<String>> {
        let key: RedisKey = "k".to_string().into();
        let fields: Vec<RedisFieldValue> = list
            .iter()
            .map(|(v, n)| RedisFieldValue {
                field_key: String::new(),
                field_value: (*v).into(),
                field_score: *n,
                field_ttl: -1,
                field_attrs: String::new(),
            })
            .collect();
        let cmd = topk_add_cmd(&key, &fields, &BytesFormat::UTF8)?;
        Ok(cmd
            .args_iter()
            .map(|arg| match arg {
                redis::Arg::Simple(bytes) => String::from_utf8(bytes.to_vec()).unwrap(),
                _ => unreachable!("command args are plain bytes"),
            })
            .collect())
    }

    #[test]
    fn picks_add_or_incrby() {
        assert_eq!(
            build(&[("a", 1.0), ("b", 1.0)]).unwrap(),
            ["TOPK.ADD", "k", "a", "b"]
        );
        assert_eq!(
            build(&[("a", 1.0), ("b", 100_000.0)]).unwrap(),
            ["TOPK.INCRBY", "k", "a", "1", "b", "100000"]
        );
    }

    #[test]
    fn rejects_invalid_batch() {
        assert!(build(&[]).is_err());
        assert!(build(&[("a", 1.0), ("", 1.0)]).is_err());
        assert!(build(&[("a", 1.0), ("b\0c", 1.0)]).is_err());
        for n in [0.0, -1.0, 1.5, 100_001.0] {
            assert!(build(&[("a", 5.0), ("b", n)]).is_err());
        }
    }

    /// 回复里的 nil 和被挤出元素都能接受，夹带的单项错误要报出来。
    #[test]
    fn write_reply_surfaces_item_error() {
        let parse = |raw: &[u8]| {
            Vec::<Option<Vec<u8>>>::from_redis_value(redis::parse_redis_value(raw).unwrap())
        };
        assert!(parse(b"*2\r\n$-1\r\n$3\r\nold\r\n").is_ok());
        assert!(parse(b"*2\r\n_\r\n$3\r\nold\r\n").is_ok());
        assert!(parse(b"*2\r\n$-1\r\n-ERR bad increment\r\n").is_err());
    }
}
