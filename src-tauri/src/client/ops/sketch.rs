//! 列不出成员的类型：按元素查询。Bloom / BloomFltr 先接 BF.MEXISTS。

use crate::client::ops::field_scan::handle_other_value_type;
use crate::model::*;
use crate::support::convert::{is_bloom_value_type, parse_bf_mexists};
use crate::support::util::*;
use anyhow::bail;
use parking_lot::MutexGuard;
use redis::{Commands, Value, ValueType};

/// 按元素查询。目前只接 Bloom / BloomFltr。
pub fn field_query0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisFieldQuery,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    let key_type: ValueType = conn.key_type(&param.key)?;
    if is_bloom_value_type(&key_type) {
        return bloom_mexists(&mut conn, &param);
    }
    handle_other_value_type(&key_type, &param.key)?;
    unreachable!()
}

/// `BF.MEXISTS key item [item ...]`。回复与 items 等长。
fn bloom_mexists(
    conn: &mut MutexGuard<impl Commands>,
    param: &RedisFieldQuery,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    if param.items.is_empty() {
        bail!("bloom element is required");
    }
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();
    let mut cmd = redis::cmd("BF.MEXISTS");
    cmd.arg(&param.key);
    let mut wires = Vec::with_capacity(param.items.len());
    for item in &param.items {
        let bytes = parse_bytes(item, &val_fmt)?;
        if bytes.is_empty() {
            bail!("bloom element is required");
        }
        cmd.arg(&bytes);
        wires.push(format_bytes(&bytes, &val_fmt));
    }
    let raw: Value = cmd.query(conn)?;
    let flags = parse_bf_mexists(raw)?;
    if flags.len() != wires.len() {
        bail!(
            "BF.MEXISTS returned {} flags for {} items",
            flags.len(),
            wires.len()
        );
    }
    Ok(wires
        .into_iter()
        .zip(flags)
        .map(|(value, exists)| RedisFieldQueryItem {
            value,
            exists,
            count: None,
        })
        .collect())
}
