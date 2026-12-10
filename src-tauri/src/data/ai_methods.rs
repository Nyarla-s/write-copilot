use crate::custom_err::apperror::AppError;
use crate::data::initializer::{
    API_KEYS, MODEL_LISTS, fetch_models, get_models_or_empty, load_api_key_from_env,
};
use log::{debug, error, info};
use parking_lot::RwLock;
use rig::AgentBuilder;
use rig_core::providers::openai::OpenAIConfig;
use serde_json::to_string as to_json;
use std::collections::HashMap;
use std::fs;
use std::sync::Arc;

use crate::data::db_sqlite::Database;
use crate::data::structs::{
    ChatRequestDto, ChatState, LLMConfig, LLMConfigIn, LastUsed, Prompt, PromptDBOut,
};
use tauri::State;
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

pub async fn list_providers(force: bool) -> Result<Vec<String>, AppError> {
    debug!(" list_providers  force: {}", force);
    if force {
        reload_all_config().await?;
    }
    let providers: Vec<String> = API_KEYS.read().keys().cloned().collect();
    Ok(providers)
}

pub fn get_provider_config(provider_name: &str) -> Result<LLMConfig, AppError> {
    let guard = API_KEYS.read();
    guard
        .get(&provider_name.to_lowercase())
        .cloned()
        .ok_or_else(|| AppError::NotFound(format!("provider '{}' not found", provider_name)))
}

pub async fn list_model_by_provider(provider: &str, force: bool) -> Result<Vec<String>, AppError> {
    debug!("Listing models for {}  {} ", provider, force);
    if force {
        reload_all_config().await?;
    }
    Ok(get_models_or_empty(provider.to_lowercase().as_str()).await?)
}

pub async fn cancel_request(
    con_id: &str,
    chat_state: State<'_, ChatState>,
) -> Result<String, AppError> {
    let token = chat_state.cancel_token.lock().remove(con_id);
    if let Some(token) = token {
        token.cancel();
        Ok("canceled".to_string())
    } else {
        Ok("chat completed, not canceled".to_string())
    }
}

const DEFAULT_PROMPT: &str = r#"你是一个写作大师"#;

pub async fn chat_with_agent_competition(
    state: State<'_, ChatState>,
    chat_payload: ChatRequestDto,
    db: Arc<Database>,
) -> Result<String, AppError> {
    info!("chat_payload {:?}", chat_payload);
    let cancel_token = CancellationToken::new();
    {
        let mut cancel_token_map = state.cancel_token.lock();
        cancel_token_map.insert(chat_payload.conversion_id.clone(), cancel_token.clone());
    }

    let provider = chat_payload.provider.clone();
    let cfg = API_KEYS.read().get(&provider).cloned();
    if cfg.is_none() {
        return Err(AppError::ValidationError(format!(
            "not configured provider {}",
            provider
        )));
    }
    let config = cfg.clone().unwrap();
    let key = config.api_key.clone();
    let base = config.base_url.clone();
    let config = OpenAIConfig::new(key).with_base_url(base).client();
    let model = config.completion(chat_payload.model_name);

    let prompt_fromdb = db.get_prompt_by_id(chat_payload.prompt_id.unwrap_or(-1i64))?;

    let user_input = format!(
        "用户输入 {} ,参考片段 {} 若参考片段为空则不考虑参考",
        chat_payload.user_message,
        to_json(&chat_payload.write_hint).unwrap_or(" ".to_string())
    );

    let prompt = if let Some(prompt_db) = prompt_fromdb {
        prompt_db.content
    } else {
        DEFAULT_PROMPT.to_string()
    };

    let agent = AgentBuilder::new(model).preamble(&*prompt).build();
    debug!("start ask ai ");
    let result = tokio::select! {
        res = agent.prompt(user_input) => {
            res.map_err(|e| AppError::ThirdPartyAiError(format!("prompt err: {}", e)))
        }
        _ = cancel_token.cancelled() => {
            Err(AppError::RequestCancelled)
        }
    };

    state
        .cancel_token
        .lock()
        .remove(&chat_payload.conversion_id);

    let answer = result?;
    // answer.usage
    debug!(
        " ------------------------------------------------------answer {:?} ",
        answer
    );

    info!("message {:?}", answer.output());
    Ok(answer.output())
}

pub async fn add_prompt(prompt_pay_load: &Prompt, db: Arc<Database>) -> Result<i64, AppError> {
    if let Some(id_up) = prompt_pay_load.id {
        let res = db.update_prompt_by_id(
            id_up,
            &prompt_pay_load.name,
            &prompt_pay_load.summary,
            &prompt_pay_load.content,
            None,
        )?;
        Ok(res.id)
    } else {
        let former_prompt = db.get_prompt_by_name(&prompt_pay_load.name)?;

        if let Some(f_prompt) = former_prompt {
            let _ = db.del_prompt_by_name_physic(&f_prompt.name)?;
        };

        let res = db.insert_prompt(
            &prompt_pay_load.name,
            &prompt_pay_load.summary,
            &prompt_pay_load.content,
        )?;
        Ok(res)
    }
}

pub async fn delete_prompt(prompt_pay_load: &Prompt, db: Arc<Database>) -> Result<i64, AppError> {
    info!("delete_prompt {:?}", prompt_pay_load);
    if let Some(id_up) = prompt_pay_load.id {
        let res = db.update_prompt_by_id(
            id_up,
            &*prompt_pay_load.name,
            &*prompt_pay_load.summary,
            &*prompt_pay_load.content,
            Some(OffsetDateTime::now_utc()),
        )?;
        Ok(res.id)
    } else {
        Ok(0)
    }
}

pub async fn get_all_prompt_from_db(db: Arc<Database>) -> Result<Vec<PromptDBOut>, AppError> {
    let raw_list = db.get_all_prompts()?;
    Ok(raw_list)
}

pub async fn add_or_update_llm_cfg(cfg: &LLMConfigIn) -> Result<String, AppError> {
    debug!("add_or_update_llm_cfg {}", cfg.provider_name);
    let config_dir = dirs_next::home_dir()
        .ok_or_else(|| AppError::ParseError("无法获取用户主目录".to_string()))?
        .join(".writer-copilot")
        .join("llm_key");

    fs::create_dir_all(&config_dir)?;

    let config_path = config_dir.join("keys.toml");
    let temp_path = config_path.with_extension("tmp");
    let bak_path = config_path.with_extension("bak");

    let content = fs::read_to_string(&config_path).unwrap_or_default();
    let mut doc = content
        .parse::<DocumentMut>()
        .map_err(|e| AppError::ParseError(format!("load toml cfg failed: {}", e)))?;

    let p_name = cfg.provider_name.trim().to_lowercase();
    let mut found = false;

    let create_new_table = |c: &LLMConfigIn| {
        let mut table = Table::new();
        table["api_key"] = Item::Value(Value::from(c.api_key.trim()));
        table["base_url"] = Item::Value(Value::from(c.base_url.trim()));
        table["provider_name"] = Item::Value(Value::from(c.provider_name.trim()));

        if let Some(model_list_url) = &c.models_list_fetch_url {
            table["models_list_fetch_url"] = Item::Value(Value::from(model_list_url.trim()));
        }

        if let Some(completions_url) = &c.completions_url {
            table["completions_url"] = Item::Value(Value::from(completions_url.trim()));
        }

        table
    };

    if let Some(cfgs_array) = doc
        .get_mut("cfgs")
        .and_then(|item| item.as_array_of_tables_mut())
    {
        for table in cfgs_array.iter_mut() {
            let is_match = table
                .get("provider_name")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_lowercase() == p_name)
                .unwrap_or(false);

            if is_match {
                set_value_preserve_decor(table, "api_key", Value::from(cfg.api_key.trim()));
                set_value_preserve_decor(table, "base_url", Value::from(cfg.base_url.trim()));

                if let Some(model_list_url) = &cfg.models_list_fetch_url {
                    set_value_preserve_decor(
                        table,
                        "models_list_fetch_url",
                        Value::from(model_list_url.trim()),
                    );
                }

                if let Some(completions_url) = &cfg.completions_url {
                    set_value_preserve_decor(
                        table,
                        "completions_url",
                        Value::from(completions_url.trim()),
                    );
                }

                found = true;
                break;
            }
        }

        if !found {
            cfgs_array.push(create_new_table(cfg));
        }
    } else {
        // 如果文档中根本没有 [[cfgs]]，则初始化一个
        let mut array = ArrayOfTables::new();
        array.push(create_new_table(cfg));
        doc["cfgs"] = Item::ArrayOfTables(array);
    }

    let new_content = doc.to_string();

    debug!("add_or_update_llm_cfg {}  保存临时文件", new_content.len());
    // 保存临时文件
    fs::write(&temp_path, new_content)?;

    debug!("add_or_update_llm_cfg 保存临时文件完成 ");
    // 备份源文件
    if config_path.exists() {
        let _ = fs::copy(&config_path, &bak_path);
    }

    if let Err(_) = fs::rename(&temp_path, &config_path) {
        if config_path.exists() {
            let _ = fs::remove_file(&config_path);
        }
        debug!("add_or_update_llm_cfg 保存正式文件完成 ");
        fs::rename(&temp_path, &config_path)?;
    }

    reload_all_config().await?;
    debug!("reload_all_config  ");
    Ok("success".to_string())
}

/// 写入值时，如果 key 已存在，保留其原有的注释(decor)和前缀空白
fn set_value_preserve_decor(table: &mut Table, key: &str, new_value: Value) {
    if let Some(existing) = table.get_mut(key) {
        // key 已存在：保留原有 decor（注释、前缀空白等）
        if let Some(val) = existing.as_value_mut() {
            let decor = val.decor().clone();
            *val = new_value;
            *val.decor_mut() = decor;
        } else {
            // 如果原来不是 value（不太可能），直接覆盖
            table[key] = Item::Value(new_value);
        }
    } else {
        // key 不存在：直接插入
        table[key] = Item::Value(new_value);
    }
}

pub async fn delete_llm_cfg(provider_name: &str) -> Result<String, AppError> {
    debug!("delete_llm_cfg {}", provider_name);
    let config_dir = dirs_next::home_dir()
        .ok_or_else(|| AppError::ParseError("无法获取用户主目录".to_string()))?
        .join(".writer-copilot")
        .join("llm_key");

    let config_path = config_dir.join("keys.toml");
    let temp_path = config_path.with_extension("tmp");
    let bak_path = config_path.with_extension("bak");

    if !config_path.exists() {
        return Err(AppError::NotFound(format!(
            "config file not found: {:?}",
            config_path
        )));
    }

    let content = fs::read_to_string(&config_path)
        .map_err(|e| AppError::ParseError(format!("read config file failed: {}", e)))?;
    let mut doc = content
        .parse::<DocumentMut>()
        .map_err(|e| AppError::ParseError(format!("load toml cfg failed: {}", e)))?;

    let p_name = provider_name.trim().to_lowercase();
    let mut found = false;

    if let Some(cfgs_array) = doc
        .get_mut("cfgs")
        .and_then(|item| item.as_array_of_tables_mut())
    {
        // 找到要删除的索引
        let mut delete_index = None;
        for (index, table) in cfgs_array.iter().enumerate() {
            let is_match = table
                .get("provider_name")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_lowercase() == p_name)
                .unwrap_or(false);

            if is_match {
                delete_index = Some(index);
                found = true;
                break;
            }
        }

        // 删除找到的项
        if let Some(index) = delete_index {
            cfgs_array.remove(index);
        }
    }

    if !found {
        return Err(AppError::NotFound(format!(
            "provider '{}' not found in config",
            provider_name
        )));
    }

    let new_content = doc.to_string();

    debug!("delete_llm_cfg {} 保存临时文件", new_content.len());
    // 保存临时文件
    fs::write(&temp_path, new_content)?;

    debug!("delete_llm_cfg 保存临时文件完成");
    // 备份源文件
    if config_path.exists() {
        let _ = fs::copy(&config_path, &bak_path);
    }

    if let Err(_) = fs::rename(&temp_path, &config_path) {
        if config_path.exists() {
            let _ = fs::remove_file(&config_path);
        }
        debug!("delete_llm_cfg 保存正式文件完成");
        fs::rename(&temp_path, &config_path)?;
    }

    reload_all_config().await?;
    debug!("reload_all_config");
    Ok("success".to_string())
}

pub async fn reload_all_config() -> Result<(), AppError> {
    debug!("reload_all_config-called");
    let new_keys = load_api_key_from_env()?;
    {
        let mut guard = API_KEYS.write();
        *guard = new_keys;
    }

    let new_models = fetch_models().await?;

    if let Some(models_lock) = MODEL_LISTS.get() {
        let mut guard = models_lock.write();
        *guard = new_models;
    } else {
        let _ = MODEL_LISTS
            .get_or_init(|| async { RwLock::new(new_models) })
            .await;
    }

    Ok(())
}

pub async fn get_last_used_llm_from_db(db: Arc<Database>) -> Result<Option<LastUsed>, AppError> {
    debug!("get_last_used_llm_from_db");
    let used_str = db.get_client_cfg("last_used_llm")?;
    match used_str {
        Some(s) => {
            let last_used = serde_json::from_str::<LastUsed>(&s).map_err(|e| AppError::from(e))?;
            debug!("get_last_used_llm_from_db res {:?}", last_used);
            Ok(Some(last_used))
        }
        None => Ok(None),
    }
}

pub async fn save_or_update_last_used_llm_from_db(
    last: LastUsed,
    db: Arc<Database>,
) -> Result<bool, AppError> {
    debug!("save_or_update_last_used_llm_from_db {:?}", last);
    let used_str = db.get_client_cfg("last_used_llm")?;
    match used_str {
        Some(_) => {
            let _ = db.update_client_cfg("last_used_llm", &to_json(&last)?)?;
            Ok(true)
        }
        None => {
            db.insert_client_cfg("last_used_llm", &to_json(&last)?)?;
            Ok(true)
        }
    }
}
