use crate::custom_err::apperror::AppError;
use crate::data::structs::LLMConfig;
use log::warn;
use parking_lot::RwLock;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::sync::LazyLock;
use tokio::sync::OnceCell;

pub static API_KEYS: LazyLock<RwLock<HashMap<String, LLMConfig>>> = LazyLock::new(|| {
    RwLock::new(load_api_key_from_env().expect("Failed to load API keys from env"))
});

pub static MODEL_LISTS: OnceCell<RwLock<HashMap<String, Vec<String>>>> = OnceCell::const_new();

pub fn get_models_or_empty(key: &str) -> Vec<String> {
    if let Some(rw_lock) = MODEL_LISTS.get() {
        let guard = rw_lock.read();
        guard.get(key).cloned().unwrap_or_default()
    } else {
        Vec::new()
    }
}

pub async fn fetch_models(
) -> Result<HashMap<String, Vec<String>>, AppError> {
    let mut res = HashMap::new();

    let configs: Vec<LLMConfig> = {
        let guard = API_KEYS.read(); // 获取读锁
        guard.values().cloned().collect()
    };

    for cfg in configs {
        let fetch_result = async {
            let response = HTTP_CLIENT
                .get(format!("{}{}", &cfg.base_url, &cfg.models_list_fetch_url))
                .header("Accept", "application/json")
                .header("Authorization", format!("Bearer {}", cfg.api_key))
                .send()
                .await?
                .error_for_status()?;
            let resp: ModelsResponse = response.json().await?;
            Ok::<_, reqwest::Error>(resp)
        }
        .await;

        // 处理结果：成功则插入，失败则打印日志并跳过
        match fetch_result {
            Ok(resp) => {
                res.insert(
                    cfg.provider_name.to_lowercase(),
                    resp.data.into_iter().map(|model| model.id).collect(),
                );
            }
            Err(e) => {
                warn!("获取 {} 的模型列表失败，已跳过: {}", cfg.provider_name, e);
                continue;
            }
        }
    }

    Ok(res)
}

static HTTP_CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .pool_max_idle_per_host(10)
        .build()
        .expect("Failed to build HTTP client")
});

pub async fn initialize_llm_cfg() -> Result<bool, AppError> {
    let _ = API_KEYS.read().get("key");
    MODEL_LISTS
        .get_or_try_init(|| async {
            let models = fetch_models().await?;
            Ok::<_, AppError>(RwLock::new(models))
        })
        .await
        .map_err(|e| AppError::Unknown(format!("获取模型列表失败 {}", e)))?;

    Ok(true)
}

/// 外层包装结构体，用于映射 TOML 的根层级
#[derive(Debug, Deserialize)]
struct LLMCfgs {
    // 这里的字段名 `cfgs` 必须与 TOML 中的 `[[cfgs]]` 名称完全一致
    pub cfgs: Vec<LLMConfig>,
}

//  返回提供者和对应的配置
pub fn load_api_key_from_env() -> Result<HashMap<String, LLMConfig>, AppError> {
    let home = dirs_next::home_dir()
        .unwrap()
        .join(".writer-copilot")
        .join("llm_key");
    fs::create_dir_all(&home)?;

    let cfg_path = home.join("keys.toml");

    if !cfg_path.exists() {
        return Ok(HashMap::new());
    };

    let content = fs::read_to_string(&cfg_path)?;

    if content.trim().is_empty() {
        return Ok(HashMap::new());
    }

    let app_config: LLMCfgs = toml::from_str(&content.trim())
        .map_err(|e| AppError::Unknown(format!("读取toml 配置失败{} ", e)))?;
    let res: HashMap<String, LLMConfig> = app_config
        .cfgs
        .into_iter()
        .map(|c| (c.provider_name.to_lowercase(), c))
        .collect();
    Ok(res)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ModelsResponse {
    pub object: String,
    pub data: Vec<ModelObj>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelObj {
    pub id: String,
    pub object: String,
    pub owned_by: String,
}
