//! 字段增删改和单条读取，以及 Array 最近插入的元素。整键操作在 `key`。

use crate::client::ops::field_scan::{
    handle_other_value_type, hash_field_ttl_to_preserve, resolve_include_field_ttl, vadd_values,
    vemb_json_or_dash, vgetattr_opt, vsetattr_json_or_clear,
};
use crate::model::*;
use crate::support::convert::{
    is_array_type, is_bloom_value_type, is_cms_value_type, is_cuckoo_value_type, is_pathhash_type,
    is_tdigest_value_type, parse_array_index, parse_redis_flag, to_key_type,
};
use crate::support::error::AppError;
use crate::support::util::*;
use anyhow::{Context, bail};
use parking_lot::MutexGuard;
use redis::{
    Commands, ExpireOption, FromRedisValue, IntegerReplyOrNoOp, JsonCommands, Value, ValueType,
};

/// 往已有键追加字段。不存在的键会按类型创建；TopK 写入已有键时不会自动创建。Trie 的 FT.SUGADD 会自动建键。
pub fn field_add0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisFieldAdd,
    httl_supported: bool,
) -> AnyResult<RedisKey> {
    let key_fmt = param.key_fmt.as_ref().cloned().unwrap_or_default();
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();

    // `bytes` 为空：沿用界面上的键名 + key_fmt 解析；非空：扫描/详情得到的二进制键，避免经 String 丢失
    let key: RedisKey = if param.key.bytes.is_empty() {
        parse_bytes(&param.key.key, &key_fmt)?.into()
    } else {
        param.key
    };
    let mode = param.mode;
    let mut key_type = to_key_type(&param.key_type);

    match mode.as_str() {
        "key" => {
            let exists: bool = conn.exists(&key)?;
            if exists {
                bail!(AppError::KeyAlreadyExists {
                    key: vec8_to_display_string(key.to_bytes())
                })
            }
        }
        // 直接沿用前端键类型：键不存在时 Redis 命令会自动创建；省一次 TYPE 调用
        "field" => key_type = to_key_type(&param.key_type),
        _ => bail!(AppError::FieldOperationNotSupported { mode }),
    }

    let fv_list = param.field_value_list;

    match key_type {
        ValueType::String => {
            // 解析输入格式为字节，然后写入
            let bytes = parse_bytes(&param.value, &val_fmt)?;
            conn.set(&key, &bytes)?
        }
        ValueType::Hash => {
            // 先解析再写入，避免中途解析失败导致已写入部分字段
            type HashFieldBytes = (Vec<u8>, Vec<u8>);
            let (field_pairs, ttls): (Vec<HashFieldBytes>, Vec<i64>) = fv_list
                .iter()
                .map(|f| -> AnyResult<_> {
                    Ok((
                        (
                            parse_bytes(&f.field_key, &val_fmt)?,
                            parse_bytes(&f.field_value, &val_fmt)?,
                        ),
                        f.field_ttl,
                    ))
                })
                .collect::<AnyResult<Vec<_>>>()?
                .into_iter()
                .unzip();
            let _: () = conn.hset_multiple(&key, &field_pairs)?;
            if httl_supported {
                for ((fk, _), ttl) in field_pairs.iter().zip(&ttls) {
                    if *ttl > 0 {
                        let _: () = conn.hexpire(&key, *ttl, ExpireOption::NONE, fk)?;
                    }
                }
            }
        }
        ValueType::List => {
            let mut elems: Vec<Vec<u8>> = fv_list
                .iter()
                .map(|f| parse_bytes(&f.field_value, &val_fmt))
                .collect::<AnyResult<Vec<_>>>()?;
            let lpush = param.list_push_method == "lpush";
            if lpush {
                // 与一次 LPUSH key v_n … v_1 相同：表头插入后顺序与 fv_list 一致
                elems.reverse();
            }
            let _: usize = if lpush {
                conn.lpush(&key, &elems)?
            } else {
                conn.rpush(&key, &elems)?
            };
        }
        ValueType::Set => {
            let members: Vec<Vec<u8>> = fv_list
                .iter()
                .map(|f| parse_bytes(&f.field_value, &val_fmt))
                .collect::<AnyResult<Vec<_>>>()?;
            let _: usize = conn.sadd(&key, &members)?;
        }
        ValueType::ZSet => {
            let items: Vec<(Vec<u8>, f64)> = fv_list
                .iter()
                .map(|f| -> AnyResult<_> {
                    Ok((parse_bytes(&f.field_value, &val_fmt)?, f.field_score))
                })
                .collect::<AnyResult<Vec<_>>>()?;
            let pairs: Vec<(f64, Vec<u8>)> = items.into_iter().map(|(m, s)| (s, m)).collect();
            let _: usize = conn.zadd_multiple(&key, &pairs)?;
        }
        ValueType::Stream => {
            let items: Vec<(Vec<u8>, Vec<u8>)> = fv_list
                .iter()
                .map(|f| -> AnyResult<(Vec<u8>, Vec<u8>)> {
                    Ok((
                        parse_bytes(&f.field_key, &val_fmt)?,
                        parse_bytes(&f.field_value, &val_fmt)?,
                    ))
                })
                .collect::<AnyResult<Vec<_>>>()?;
            conn.xadd(&key, &param.stream_id, &items)?
        }
        ValueType::JSON => {
            let value: serde_json::Value =
                serde_json::from_str(&param.value).with_context(|| "json parse error")?;
            conn.json_set(&key, "$", &value)?
        }
        // PathHash：PHSET key path FIELDS n field value …
        _ if is_pathhash_type(&key_type) => {
            let path = crate::client::ops::pathhash::pathhash_path_bytes(
                param.pathhash_path.as_deref(),
                &val_fmt,
            )?;
            let pairs: Vec<(Vec<u8>, Vec<u8>)> = fv_list
                .iter()
                .map(|f| {
                    Ok((
                        parse_bytes(&f.field_key, &val_fmt)?,
                        parse_bytes(&f.field_value, &val_fmt)?,
                    ))
                })
                .collect::<AnyResult<Vec<_>>>()?;
            crate::client::ops::pathhash::pathhash_write(&mut conn, &key, &path, &pairs)?;
        }
        // Array：arinsert→ARINSERT；否则 ARSET（field_key=索引）；见 is_array_type 升级注释
        _ if is_array_type(&key_type) => {
            let arinsert = param.array_write_method.eq_ignore_ascii_case("arinsert");
            if arinsert {
                let mut cmd = redis::cmd("ARINSERT");
                cmd.arg(&key);
                for f in &fv_list {
                    let val = parse_bytes(&f.field_value, &val_fmt)?;
                    cmd.arg(&val);
                }
                let _: i64 = cmd.query(&mut conn)?;
            } else {
                for f in &fv_list {
                    let idx = parse_array_index(&f.field_key)?;
                    let val = parse_bytes(&f.field_value, &val_fmt)?;
                    let _: i64 = redis::cmd("ARSET")
                        .arg(&key)
                        .arg(idx)
                        .arg(&val)
                        .query(&mut conn)?;
                }
            }
        }
        // Vector Set：VADD VALUES（redis-rs）；空/零向量交给 Redis 原错；可选 VSETATTR
        ValueType::VectorSet => {
            let elem = if let Some(f) = fv_list.first() {
                parse_bytes(&f.field_key, &val_fmt)?
            } else {
                bail!("vectorset element name is required");
            };
            vadd_values(&mut conn, &key, &param.vector, &elem)?;
            if !param.attrs.trim().is_empty() {
                vsetattr_json_or_clear(&mut conn, &key, &elem, &param.attrs)?;
            }
        }
        // TimeSeries：timestamp/value 为明文（不走 wire）；空列表或空样本 → TS.ADD key * 0
        ValueType::TimeSeries => {
            let samples: Vec<(&str, &str)> = fv_list
                .iter()
                .map(|f| (f.field_key.trim(), f.field_value.trim()))
                .filter(|(ts, val)| !ts.is_empty() || !val.is_empty())
                .collect();
            if samples.is_empty() {
                let _: Value = redis::cmd("TS.ADD")
                    .arg(&key)
                    .arg("*")
                    .arg(0)
                    .query(&mut conn)?;
            } else {
                for (ts, val) in samples {
                    let timestamp = if ts.is_empty() { "*" } else { ts };
                    if val.is_empty() {
                        bail!("timeseries value is required");
                    }
                    let _: Value = redis::cmd("TS.ADD")
                        .arg(&key)
                        .arg(timestamp)
                        .arg(val)
                        .query(&mut conn)?;
                }
            }
        }
        // TopK：新建键先 TOPK.RESERVE；写入已有键不会自动创建
        ValueType::TopK => {
            topk_write(
                &mut conn,
                &key,
                mode == "key",
                param.topk_k,
                &fv_list,
                &val_fmt,
            )?;
        }
        // Trie：FT.SUGADD；新建键至少一条，失败则清掉刚建的键
        ValueType::Trie => {
            trie_write(
                &mut conn,
                &key,
                mode == "key",
                param.trie_incr.unwrap_or(false),
                &fv_list,
                &val_fmt,
            )?;
        }
        // Bloom / BloomFltr：新建 BF.RESERVE；写入已有键用 BF.INSERT NOCREATE
        t if is_bloom_value_type(&t) => {
            bloom_write(
                &mut conn,
                &key,
                mode == "key",
                param.bloom_error_rate,
                param.bloom_capacity,
                param.bloom_nonscaling.unwrap_or(false),
                &fv_list,
                &val_fmt,
            )?;
        }
        // Cuckoo：新建 CF.RESERVE；写入已有键用 CF.INSERT / CF.INSERTNX NOCREATE
        t if is_cuckoo_value_type(&t) => {
            cuckoo_write(
                &mut conn,
                &key,
                mode == "key",
                param.cuckoo_capacity,
                param.cuckoo_nx.unwrap_or(false),
                &fv_list,
                &val_fmt,
            )?;
        }
        // CMS：必须先 CMS.INITBYDIM；CMS.INCRBY 不会自动建键
        t if is_cms_value_type(&t) => {
            cms_write(
                &mut conn,
                &key,
                mode == "key",
                param.cms_width,
                param.cms_depth,
                &fv_list,
                &val_fmt,
            )?;
        }
        // TDigest：必须先 TDIGEST.CREATE；ADD 不会自动建键。数值明文
        t if is_tdigest_value_type(&t) => {
            tdigest_write(
                &mut conn,
                &key,
                mode == "key",
                param.tdigest_compression,
                &fv_list,
            )?;
        }
        _ => {
            handle_other_value_type(&key_type, &key)?;
        }
    };

    if "key" == mode && param.ttl > 0 {
        let _: () = conn.expire(&key, param.ttl)?;
    }
    Ok(key)
}

/// 修改已有字段。Hash 在改值前会尽量保留字段自己的过期时间。
pub fn field_set0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisFieldSet,
    httl_supported: bool,
) -> AnyResult<()> {
    let key: RedisKey = param.key;
    let key_type: ValueType = conn.key_type(&key)?;
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();

    match key_type {
        ValueType::Hash => {
            // HSET 会清除字段级 TTL；UI 开启时用用户输入，未开启则写前 HTTL、写后 HEXPIRE 补回
            let key_bytes = parse_bytes(&param.field_key, &val_fmt)?;
            let value_bytes = parse_bytes(&param.field_value, &val_fmt)?;
            let include_field_ttl =
                resolve_include_field_ttl(param.include_field_ttl, httl_supported);
            let preserve_ttl = if httl_supported && !include_field_ttl {
                hash_field_ttl_to_preserve(&mut conn, &key, &key_bytes, httl_supported)?
            } else {
                None
            };
            let _: () = conn.hset(&key, &key_bytes, &value_bytes)?;
            if httl_supported {
                if include_field_ttl && param.field_ttl > 0 {
                    let _: () =
                        conn.hexpire(&key, param.field_ttl, ExpireOption::NONE, &key_bytes)?;
                } else if let Some(ttl) = preserve_ttl {
                    let _: () = conn.hexpire(&key, ttl, ExpireOption::NONE, &key_bytes)?;
                }
            }
        }
        ValueType::List => {
            let bytes = parse_bytes(&param.field_value, &val_fmt)?;
            let _: () = conn.lset(&key, param.field_index, &bytes)?;
        }
        ValueType::Set => {
            let src_bytes = parse_bytes(&param.src_field_value, &val_fmt)?;
            let bytes = parse_bytes(&param.field_value, &val_fmt)?;
            let _: () = conn.srem(&key, &src_bytes)?;
            let _: () = conn.sadd(&key, &bytes)?;
        }
        ValueType::ZSet => {
            let src_bytes = parse_bytes(&param.src_field_value, &val_fmt)?;
            let bytes = parse_bytes(&param.field_value, &val_fmt)?;
            let _: () = conn.zrem(&key, &src_bytes)?;
            let _: () = conn.zadd(&key, &bytes, param.field_score)?;
        }
        // PathHash：覆盖已有字段，仍走 PHSET
        _ if is_pathhash_type(&key_type) => {
            let path = crate::client::ops::pathhash::pathhash_path_bytes(
                param.pathhash_path.as_deref(),
                &val_fmt,
            )?;
            let field = parse_bytes(&param.field_key, &val_fmt)?;
            let value = parse_bytes(&param.field_value, &val_fmt)?;
            crate::client::ops::pathhash::pathhash_write(
                &mut conn,
                &key,
                &path,
                &[(field, value)],
            )?;
        }
        // Array：按索引 ARSET；见 is_array_type 升级注释
        _ if is_array_type(&key_type) => {
            let bytes = parse_bytes(&param.field_value, &val_fmt)?;
            let idx = if !param.field_key.is_empty() {
                parse_array_index(&param.field_key)?
            } else {
                let i = param.field_index as i64;
                if i < 0 {
                    bail!("invalid array index: {}", i);
                }
                i
            };
            let _: i64 = redis::cmd("ARSET")
                .arg(&key)
                .arg(idx)
                .arg(&bytes)
                .query(&mut conn)?;
        }
        // Vector Set：VADD upsert + VSETATTR；前端恒提交当前全量，空串=清除属性（官方约定）
        ValueType::VectorSet => {
            let elem = parse_bytes(&param.field_key, &val_fmt)?;
            vadd_values(&mut conn, &key, &param.vector, &elem)?;
            vsetattr_json_or_clear(&mut conn, &key, &elem, &param.attrs)?;
        }
        // TimeSeries：同 timestamp upsert；ON_DUPLICATE LAST（policy=BLOCK 时透传原错）
        ValueType::TimeSeries => {
            let ts = param.field_key.trim();
            let val = param.field_value.trim();
            if ts.is_empty() {
                bail!("timeseries timestamp is required");
            }
            if val.is_empty() {
                bail!("timeseries value is required");
            }
            let _: Value = redis::cmd("TS.ADD")
                .arg(&key)
                .arg(ts)
                .arg(val)
                .arg("ON_DUPLICATE")
                .arg("LAST")
                .query(&mut conn)?;
        }
        _ => {
            handle_other_value_type(&key_type, &key)?;
        }
    };
    Ok(())
}

/// Hash 字段过期：不改字段值。>0 → HEXPIRE；否则 HPERSIST。
pub fn field_ttl0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisFieldTtl,
    httl_supported: bool,
) -> AnyResult<()> {
    if !httl_supported {
        bail!(AppError::HttlNotSupported);
    }
    let key: RedisKey = param.key;
    let key_type: ValueType = conn.key_type(&key)?;
    if key_type != ValueType::Hash {
        handle_other_value_type(&key_type, &key)?;
        return Ok(());
    }
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();
    let field_bytes = parse_bytes(&param.field_key, &val_fmt)?;
    let replies: Vec<IntegerReplyOrNoOp> = if param.field_ttl > 0 {
        conn.hexpire(&key, param.field_ttl, ExpireOption::NONE, &field_bytes)?
    } else {
        conn.hpersist(&key, &field_bytes)?
    };
    if matches!(replies.first(), Some(IntegerReplyOrNoOp::NotExists)) {
        bail!(AppError::FieldNotFound {
            hash_key: param.field_key,
        });
    }
    Ok(())
}

/// 单条字段读取：Hash→HGET+HTTL，List→LINDEX，ZSet→ZSCORE；Set/Stream 等不支持
pub fn field_get0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisFieldGet,
    httl_supported: bool,
) -> AnyResult<RedisFieldValue> {
    let key: RedisKey = param.key;
    let key_type: ValueType = conn.key_type(&key)?;
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();

    match key_type {
        ValueType::Hash => {
            let field_bytes = parse_bytes(&param.field_key, &val_fmt)?;
            let value: Option<Vec<u8>> = conn.hget(&key, &field_bytes)?;
            let value_bytes = value.ok_or_else(|| AppError::FieldNotFound {
                hash_key: param.field_key.clone(),
            })?;
            let mut field_ttl = -1i64;
            let include_field_ttl =
                resolve_include_field_ttl(param.include_field_ttl, httl_supported);
            if include_field_ttl
                && let Ok(ttl_values) =
                    conn.httl::<_, _, Vec<IntegerReplyOrNoOp>>(&key, &[&field_bytes])
            {
                field_ttl = match ttl_values.first() {
                    Some(IntegerReplyOrNoOp::IntegerReply(ttl)) => *ttl as i64,
                    Some(IntegerReplyOrNoOp::NotExists) => -2,
                    Some(IntegerReplyOrNoOp::ExistsButNotRelevant) | None => -1,
                    _ => -1,
                };
            }
            Ok(RedisFieldValue {
                field_key: format_bytes(&field_bytes, &val_fmt),
                field_value: format_bytes(&value_bytes, &val_fmt),
                field_score: 0.0,
                field_ttl,
                field_attrs: String::new(),
            })
        }
        ValueType::List => {
            let value: Option<Vec<u8>> = conn.lindex(&key, param.field_index)?;
            let value_bytes = value.ok_or_else(|| AppError::FieldNotFound {
                hash_key: param.field_index.to_string(),
            })?;
            Ok(RedisFieldValue {
                field_key: String::new(),
                field_value: format_bytes(&value_bytes, &val_fmt),
                field_score: 0.0,
                field_ttl: -1,
                field_attrs: String::new(),
            })
        }
        ValueType::ZSet => {
            let member_bytes = parse_bytes(&param.field_value, &val_fmt)?;
            let score: Option<f64> = conn.zscore(&key, &member_bytes)?;
            let score = score.ok_or_else(|| AppError::FieldNotFound {
                hash_key: param.field_value.clone(),
            })?;
            Ok(RedisFieldValue {
                field_key: String::new(),
                field_value: format_bytes(&member_bytes, &val_fmt),
                field_score: score,
                field_ttl: -1,
                field_attrs: String::new(),
            })
        }
        // PathHash：PHGET
        _ if is_pathhash_type(&key_type) => {
            let path = crate::client::ops::pathhash::pathhash_path_bytes(
                param.pathhash_path.as_deref(),
                &val_fmt,
            )?;
            let field = parse_bytes(&param.field_key, &val_fmt)?;
            let value_bytes =
                crate::client::ops::pathhash::pathhash_field_get(&mut conn, &key, &path, &field)?
                    .ok_or_else(|| AppError::FieldNotFound {
                    hash_key: param.field_key.clone(),
                })?;
            Ok(RedisFieldValue {
                field_key: format_bytes(&field, &val_fmt),
                field_value: format_bytes(&value_bytes, &val_fmt),
                field_score: 0.0,
                field_ttl: -1,
                field_attrs: String::new(),
            })
        }
        // Array：ARGET；见 is_array_type 升级注释
        _ if is_array_type(&key_type) => {
            let idx = param.field_index as i64;
            if idx < 0 {
                bail!("invalid array index: {}", idx);
            }
            let value: Option<Vec<u8>> = redis::cmd("ARGET").arg(&key).arg(idx).query(&mut conn)?;
            let value_bytes = value.ok_or_else(|| AppError::FieldNotFound {
                hash_key: idx.to_string(),
            })?;
            Ok(RedisFieldValue {
                field_key: String::new(),
                field_value: format_bytes(&value_bytes, &val_fmt),
                field_score: 0.0,
                field_ttl: -1,
                field_attrs: String::new(),
            })
        }
        // VectorSet：VISMEMBER + VEMB + VGETATTR
        ValueType::VectorSet => {
            let elem = parse_bytes(&param.field_key, &val_fmt)?;
            let exists: bool = redis::cmd("VISMEMBER")
                .arg(&key)
                .arg(&elem)
                .query(&mut conn)?;
            if !exists {
                bail!(AppError::FieldNotFound {
                    hash_key: param.field_key.clone(),
                });
            }
            let vector = vemb_json_or_dash(&mut conn, &key, &elem);
            let attrs = vgetattr_opt(&mut conn, &key, &elem).unwrap_or_default();
            Ok(RedisFieldValue {
                field_key: format_bytes(&elem, &val_fmt),
                field_value: vector,
                field_score: 0.0,
                field_ttl: -1,
                field_attrs: attrs,
            })
        }
        _ => {
            handle_other_value_type(&key_type, &key)?;
            unreachable!()
        }
    }
}

/// Hash 全量字段名：HKEYS，按 val_fmt 格式化后返回
pub fn hash_keys0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisHashKeys,
) -> AnyResult<Vec<String>> {
    let key = param.key;
    let key_type: ValueType = conn.key_type(&key)?;
    if key_type != ValueType::Hash {
        handle_other_value_type(&key_type, &key)?;
        unreachable!()
    }
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();
    let fields: Vec<Vec<u8>> = redis::cmd("HKEYS").arg(&key).query(&mut conn)?;
    Ok(fields
        .into_iter()
        .map(|f| format_bytes(&f, &val_fmt))
        .collect())
}

/// Hash 全量字段值：HVALS，按 val_fmt 格式化后返回
pub fn hash_values0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisHashKeys,
) -> AnyResult<Vec<String>> {
    let key = param.key;
    let key_type: ValueType = conn.key_type(&key)?;
    if key_type != ValueType::Hash {
        handle_other_value_type(&key_type, &key)?;
        unreachable!()
    }
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();
    let values: Vec<Vec<u8>> = redis::cmd("HVALS").arg(&key).query(&mut conn)?;
    Ok(values
        .into_iter()
        .map(|v| format_bytes(&v, &val_fmt))
        .collect())
}

/// List/Set/ZSet 通用弹出：LPOP/RPOP/SPOP/ZPOPMIN/ZPOPMAX
pub fn field_pop0(mut conn: MutexGuard<impl Commands>, param: RedisPop) -> AnyResult<String> {
    let key = param.key;
    let key_type: ValueType = conn.key_type(&key)?;
    let cmd = param.mode.to_uppercase();
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();

    // 校验键类型
    let expected = match cmd.as_str() {
        "LPOP" | "RPOP" => ValueType::List,
        "SPOP" => ValueType::Set,
        "ZPOPMIN" | "ZPOPMAX" => ValueType::ZSet,
        other => bail!(AppError::FieldOperationNotSupported { mode: other.into() }),
    };
    if key_type != expected {
        handle_other_value_type(&key_type, &key)?;
        unreachable!()
    }

    // 执行命令
    match cmd.as_str() {
        "LPOP" | "RPOP" | "SPOP" => {
            let value: Option<Vec<u8>> = redis::cmd(&cmd).arg(&key).query(&mut conn)?;
            Ok(value
                .map(|v| format_bytes(&v, &val_fmt))
                .unwrap_or_default())
        }
        "ZPOPMIN" | "ZPOPMAX" => {
            let value: Option<Vec<(Vec<u8>, f64)>> = redis::cmd(&cmd).arg(&key).query(&mut conn)?;
            let result = value.and_then(|mut v| v.pop()).map(|(member, score)| {
                let member_str = format_bytes(&member, &val_fmt);
                format!("{} (score: {})", member_str, score)
            });
            Ok(result.unwrap_or_default())
        }
        _ => unreachable!(),
    }
}

/// 按类型删除字段或成员。
pub fn field_del0(mut conn: MutexGuard<impl Commands>, param: RedisFieldDel) -> AnyResult<()> {
    let key: RedisKey = param.key;
    let key_type: ValueType = conn.key_type(&key)?;
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();

    match key_type {
        ValueType::Hash => {
            let field_key = parse_bytes(&param.field_key, &val_fmt)?;
            let _: () = conn.hdel(&key, field_key)?;
        }
        ValueType::List => {
            let _: () = conn.lset(&key, param.field_index, REDIS_ME_FIELD_TO_DELETE_TMP_VALUE)?;
            let _: () = conn.lrem(&key, 1, REDIS_ME_FIELD_TO_DELETE_TMP_VALUE)?;
        }
        ValueType::Set => {
            let bytes = parse_bytes(&param.field_value, &val_fmt)?;
            let _: () = conn.srem(&key, bytes)?;
        }
        ValueType::ZSet => {
            let bytes = parse_bytes(&param.field_value, &val_fmt)?;
            let _: () = conn.zrem(&key, bytes)?;
        }
        ValueType::Stream => {
            let _: () = conn.xdel(&key, &[param.stream_id])?;
        }
        // PathHash：有 pathhash_path 删字段，否则删路径
        _ if is_pathhash_type(&key_type) => {
            if let Some(path_wire) = param.pathhash_path.as_deref() {
                let path = parse_bytes(path_wire, &val_fmt)?;
                let field = parse_bytes(&param.field_key, &val_fmt)?;
                crate::client::ops::pathhash::pathhash_field_del(&mut conn, &key, &path, &field)?;
            } else {
                let path = parse_bytes(&param.field_key, &val_fmt)?;
                crate::client::ops::pathhash::pathhash_path_del(
                    &mut conn,
                    &key,
                    &path,
                    param.pathhash_with_subpaths.unwrap_or(false),
                )?;
            }
        }
        // Array：ARDEL 删槽（留空洞）；见 is_array_type 升级注释
        _ if is_array_type(&key_type) => {
            let idx = param.field_index as i64;
            if idx < 0 {
                bail!("invalid array index: {}", idx);
            }
            let _: i64 = redis::cmd("ARDEL").arg(&key).arg(idx).query(&mut conn)?;
        }
        // Vector Set：VREM（redis-rs）；元素名 field_key
        ValueType::VectorSet => {
            let elem = parse_bytes(&param.field_key, &val_fmt)?;
            let _: bool = conn.vrem(&key, &elem)?;
        }
        // TimeSeries：TS.DEL from to（单点 from=to）；timestamp 在 field_key 明文
        ValueType::TimeSeries => {
            let ts = param.field_key.trim();
            if ts.is_empty() {
                bail!("timeseries timestamp is required");
            }
            let _: i64 = redis::cmd("TS.DEL")
                .arg(&key)
                .arg(ts)
                .arg(ts)
                .query(&mut conn)?;
        }
        // Trie：FT.SUGDEL；删掉最后一条后键也会消失
        ValueType::Trie => {
            let term = parse_bytes(&param.field_value, &val_fmt)?;
            if term.is_empty() {
                bail!("trie term is required");
            }
            let _: i64 = redis::cmd("FT.SUGDEL")
                .arg(&key)
                .arg(term)
                .query(&mut conn)?;
        }
        // Cuckoo：CF.DEL 每次删一份。删除从未加入的元素可能损坏过滤器，界面需确认
        t if is_cuckoo_value_type(&t) => {
            let item = parse_bytes(&param.field_value, &val_fmt)?;
            if item.is_empty() {
                bail!("cuckoo element is required");
            }
            let raw: Value = redis::cmd("CF.DEL").arg(&key).arg(item).query(&mut conn)?;
            let _: bool = parse_redis_flag(raw)?;
        }
        // TDigest 没有按元素删除，field_del 走整体 RESET
        t if is_tdigest_value_type(&t) => {
            let _: () = redis::cmd("TDIGEST.RESET").arg(&key).query(&mut conn)?;
        }
        _ => {
            handle_other_value_type(&key_type, &key)?;
        }
    };
    Ok(())
}

/// Array `ARLASTITEMS`：最近插入的元素。`REV` 时最近的排在前面。
/// 官方回复允许 string 或 null；稀疏 ARMSET 键可能含空槽 null。
pub fn ar_last_items0(
    mut conn: MutexGuard<impl Commands>,
    param: RedisArLastItems,
) -> AnyResult<Vec<RedisArLastItemsItem>> {
    let key: RedisKey = param.key;
    let key_type: ValueType = conn.key_type(&key)?;
    if !is_array_type(&key_type) {
        handle_other_value_type(&key_type, &key)?;
        unreachable!()
    }
    let val_fmt = param.val_fmt.as_ref().cloned().unwrap_or_default();
    let count = if param.count == 0 { 10 } else { param.count };
    let mut cmd = redis::cmd("ARLASTITEMS");
    cmd.arg(&key).arg(count);
    if param.reverse {
        cmd.arg("REV");
    }
    let raw: Value = cmd.query(&mut conn)?;
    let arr = match raw {
        Value::Nil => Vec::new(),
        Value::Array(a) => a,
        other => bail!(AppError::Internal {
            message: format!("unexpected ARLASTITEMS reply: {:?}", other)
        }),
    };
    let mut items = Vec::with_capacity(arr.len());
    for (i, entry) in arr.into_iter().enumerate() {
        let value = match entry {
            Value::Nil => None,
            v => {
                let bytes: Vec<u8> = FromRedisValue::from_redis_value(v)
                    .map_err(|e| anyhow::anyhow!("ARLASTITEMS value parse: {}", e))?;
                Some(format_bytes(&bytes, &val_fmt))
            }
        };
        items.push(RedisArLastItemsItem {
            index: i as i64,
            value,
        });
    }
    Ok(items)
}

/// 写入 Trie。`field_value` 是词条，`field_score` 是分数，`field_key` 是可选 payload。
/// 新建键至少一条；任一条失败则删掉刚建的键。
fn trie_write(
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
fn bloom_write(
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
fn cuckoo_write(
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
fn cms_write(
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
fn tdigest_write(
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
fn topk_write(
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
