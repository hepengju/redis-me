//! 列不出成员的类型：按元素查询。Bloom / BloomFltr、Cuckoo、CMS、TDigest。

use crate::client::ops::field_scan::handle_other_value_type;
use crate::model::*;
use crate::support::convert::{
    is_bloom_value_type, is_cms_value_type, is_cuckoo_value_type, is_tdigest_value_type,
    parse_flag_list, parse_i64_list, parse_redis_i64, parse_tdigest_number,
    parse_tdigest_number_list,
};
use crate::support::util::*;
use anyhow::bail;
use parking_lot::MutexGuard;
use redis::{Commands, Value, ValueType};

/// 按元素查询。Bloom 只回是否命中；Cuckoo 另带回估算次数；CMS 回估算计数。
pub fn field_query0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisFieldQuery,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    let key_type: ValueType = conn.key_type(&param.key)?;
    if is_bloom_value_type(&key_type) {
        return bloom_mexists(&mut conn, &param);
    }
    if is_cuckoo_value_type(&key_type) {
        return cuckoo_query(&mut conn, &param);
    }
    if is_cms_value_type(&key_type) {
        return cms_query(&mut conn, &param);
    }
    if is_tdigest_value_type(&key_type) {
        return tdigest_query(&mut conn, &param);
    }
    handle_other_value_type(&key_type, &param.key)?;
    unreachable!()
}

/// `BF.MEXISTS key item [item ...]`。回复与 items 等长。
fn bloom_mexists(
    conn: &mut MutexGuard<impl Commands>,
    param: &RedisFieldQuery,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    let (wires, decoded) = query_items(param, "bloom")?;
    let mut cmd = redis::cmd("BF.MEXISTS");
    cmd.arg(&param.key);
    for bytes in &decoded {
        cmd.arg(bytes);
    }
    let raw: Value = cmd.query(conn)?;
    let flags = parse_flag_list(raw)?;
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
            result: None,
        })
        .collect())
}

/// `CF.MEXISTS` 判断是否可能存在，再对每项 `CF.COUNT` 取估算次数。
fn cuckoo_query(
    conn: &mut MutexGuard<impl Commands>,
    param: &RedisFieldQuery,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    let (wires, decoded) = query_items(param, "cuckoo")?;
    let mut exists_cmd = redis::cmd("CF.MEXISTS");
    exists_cmd.arg(&param.key);
    for bytes in &decoded {
        exists_cmd.arg(bytes);
    }
    let raw: Value = exists_cmd.query(conn)?;
    let flags = parse_flag_list(raw)?;
    if flags.len() != wires.len() {
        bail!(
            "CF.MEXISTS returned {} flags for {} items",
            flags.len(),
            wires.len()
        );
    }
    let mut items = Vec::with_capacity(wires.len());
    for ((value, exists), bytes) in wires.into_iter().zip(flags).zip(decoded) {
        let count_raw: Value = redis::cmd("CF.COUNT")
            .arg(&param.key)
            .arg(&bytes)
            .query(conn)?;
        let count = parse_redis_i64(count_raw)?;
        items.push(RedisFieldQueryItem {
            value,
            exists,
            count: Some(count),
            result: None,
        });
    }
    Ok(items)
}

/// `CMS.QUERY key item [item ...]`。计数只会偏大；`exists` 表示计数大于 0。
fn cms_query(
    conn: &mut MutexGuard<impl Commands>,
    param: &RedisFieldQuery,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    let (wires, decoded) = query_items(param, "cms")?;
    let mut cmd = redis::cmd("CMS.QUERY");
    cmd.arg(&param.key);
    for bytes in &decoded {
        cmd.arg(bytes);
    }
    let raw: Value = cmd.query(conn)?;
    let counts = parse_i64_list(raw)?;
    if counts.len() != wires.len() {
        bail!(
            "CMS.QUERY returned {} counts for {} items",
            counts.len(),
            wires.len()
        );
    }
    Ok(wires
        .into_iter()
        .zip(counts)
        .map(|(value, count)| RedisFieldQueryItem {
            value,
            exists: count > 0,
            count: Some(count),
            result: None,
        })
        .collect())
}

/// TDigest 查询。`summary` 回 MIN / MAX 和常用分位；`quantile` / `cdf` 按输入逐项查询。
/// 数值一律明文，空结构为 `nan`。
fn tdigest_query(
    conn: &mut MutexGuard<impl Commands>,
    param: &RedisFieldQuery,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    let kind = param.kind.as_deref().unwrap_or("quantile");
    match kind {
        "summary" => tdigest_summary(conn, &param.key),
        "quantile" => tdigest_quantile(conn, param),
        "cdf" => tdigest_cdf(conn, param),
        _ => bail!("tdigest query kind must be summary, quantile or cdf"),
    }
}

fn tdigest_item(value: impl Into<String>, result: String) -> RedisFieldQueryItem {
    RedisFieldQueryItem {
        value: value.into(),
        exists: result != "nan",
        count: None,
        result: Some(result),
    }
}

fn tdigest_summary(
    conn: &mut MutexGuard<impl Commands>,
    key: &RedisKey,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    let min = parse_tdigest_number(redis::cmd("TDIGEST.MIN").arg(key).query(conn)?)?;
    let max = parse_tdigest_number(redis::cmd("TDIGEST.MAX").arg(key).query(conn)?)?;
    let raw: Value = redis::cmd("TDIGEST.QUANTILE")
        .arg(key)
        .arg(0.5)
        .arg(0.9)
        .arg(0.95)
        .arg(0.99)
        .query(conn)?;
    let quantiles = parse_tdigest_number_list(raw)?;
    if quantiles.len() != 4 {
        bail!(
            "TDIGEST.QUANTILE returned {} values for 4 quantiles",
            quantiles.len()
        );
    }
    let mut items = vec![tdigest_item("min", min), tdigest_item("max", max)];
    for (label, result) in ["p50", "p90", "p95", "p99"].into_iter().zip(quantiles) {
        items.push(tdigest_item(label, result));
    }
    Ok(items)
}

fn tdigest_quantile(
    conn: &mut MutexGuard<impl Commands>,
    param: &RedisFieldQuery,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    let inputs = tdigest_plain_items(param)?;
    let mut cmd = redis::cmd("TDIGEST.QUANTILE");
    cmd.arg(&param.key);
    for text in &inputs {
        let q: f64 = text
            .parse()
            .map_err(|_| anyhow::anyhow!("tdigest quantile must be a number"))?;
        if !(0.0..=1.0).contains(&q) {
            bail!("tdigest quantile must be in [0, 1]");
        }
        cmd.arg(text);
    }
    let raw: Value = cmd.query(conn)?;
    let values = parse_tdigest_number_list(raw)?;
    tdigest_pair(inputs, values, "TDIGEST.QUANTILE")
}

fn tdigest_cdf(
    conn: &mut MutexGuard<impl Commands>,
    param: &RedisFieldQuery,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    let inputs = tdigest_plain_items(param)?;
    let mut cmd = redis::cmd("TDIGEST.CDF");
    cmd.arg(&param.key);
    for text in &inputs {
        let _: f64 = text
            .parse()
            .map_err(|_| anyhow::anyhow!("tdigest value must be a number"))?;
        cmd.arg(text);
    }
    let raw: Value = cmd.query(conn)?;
    let values = parse_tdigest_number_list(raw)?;
    tdigest_pair(inputs, values, "TDIGEST.CDF")
}

fn tdigest_plain_items(param: &RedisFieldQuery) -> AnyResult<Vec<String>> {
    if param.items.is_empty() {
        bail!("tdigest query value is required");
    }
    let mut items = Vec::with_capacity(param.items.len());
    for item in &param.items {
        let text = item.trim();
        if text.is_empty() {
            bail!("tdigest query value is required");
        }
        items.push(text.to_string());
    }
    Ok(items)
}

fn tdigest_pair(
    inputs: Vec<String>,
    values: Vec<String>,
    cmd: &str,
) -> AnyResult<Vec<RedisFieldQueryItem>> {
    if values.len() != inputs.len() {
        bail!(
            "{cmd} returned {} values for {} items",
            values.len(),
            inputs.len()
        );
    }
    Ok(inputs
        .into_iter()
        .zip(values)
        .map(|(value, result)| tdigest_item(value, result))
        .collect())
}

/// 校验并解码查询元素；空列表或空元素直接报错。返回 wire 与原始字节。
fn query_items(param: &RedisFieldQuery, kind: &str) -> AnyResult<(Vec<String>, Vec<Vec<u8>>)> {
    if param.items.is_empty() {
        bail!("{kind} element is required");
    }
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();
    let mut wires = Vec::with_capacity(param.items.len());
    let mut decoded = Vec::with_capacity(param.items.len());
    for item in &param.items {
        let bytes = parse_bytes(item, &val_fmt)?;
        if bytes.is_empty() {
            bail!("{kind} element is required");
        }
        wires.push(format_bytes(&bytes, &val_fmt));
        decoded.push(bytes);
    }
    Ok((wires, decoded))
}
