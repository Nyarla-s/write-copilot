use log::{debug, warn};
use parking_lot::RwLock;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::sync::LazyLock;
use tokio::sync::OnceCell;
use toml_edit::{DocumentMut, Item, Table, Value};

pub struct CfgManager {
    api_keys: LazyLock<RwLock<HashMap<String, LLMConfig>>>,
    model_lists: OnceCell<RwLock<HashMap<String, Vec<String>>>>,
}

// impl CfgManager {
//     pub fn new(&self) -> Result<Self, Box<dyn Error>> {
//         Ok(self{
//
//         })
//     }
// }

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

async fn fetch_models() -> Result<HashMap<String, Vec<String>>, Box<dyn Error>> {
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

pub async fn initialize_llm_cfg() -> Result<bool, Box<dyn Error>> {
    let _ = API_KEYS.read().get("key");
    MODEL_LISTS
        .get_or_try_init(|| async {
            let models = fetch_models().await?;
            Ok::<_, Box<dyn Error>>(RwLock::new(models))
        })
        .await?;

    Ok(true)
}

#[derive(Debug, Deserialize)]
pub struct LLMCfgs {
    // 这里的字段名 `cfgs` 必须与 TOML 中的 `[[cfgs]]` 名称完全一致
    pub cfgs: Vec<LLMConfig>,
}

//  返回提供者和对应的配置
fn load_api_key_from_env() -> Result<HashMap<String, LLMConfig>, Box<dyn Error>> {
    let home = dirs_next::home_dir()
        .unwrap()
        .join(".write-copilot")
        .join("llm_key");
    fs::create_dir_all(&home)?;

    let cfg_path = home.join("keys.toml");

    if !cfg_path.exists() {
        return Ok(HashMap::new());
    };

    let content = fs::read_to_string(&cfg_path)?;
    let app_config: LLMCfgs = toml::from_str(&content)?;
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

#[derive(Debug, Clone, Serialize, Deserialize, Hash, PartialEq, Eq)]
pub struct LLMConfig {
    pub api_key: String,
    pub base_url: String,
    pub provider_name: String,

    #[serde(default = "openai_like_default_set")]
    pub openai_like: bool,

    #[serde(default = "models_list_url_default_set")]
    pub models_list_fetch_url: String,

    #[serde(default = "completions_url_default_set")]
    pub completions_url: String,

    #[serde(default = "responses_url_default_set")]
    pub responses_url: String,

    #[serde(default = "default_thinkable_set")]
    pub default_thinkable: bool,

    #[serde(default = "use_as_default_set")]
    pub use_as_default: bool,
}

fn default_thinkable_set() -> bool {
    false
}

fn use_as_default_set() -> bool {
    true
}

fn models_list_url_default_set() -> String {
    "/models".to_string()
}

fn openai_like_default_set() -> bool {
    true
}

fn completions_url_default_set() -> String {
    "/chat/completions".to_string()
}

fn responses_url_default_set() -> String {
    "/responses".to_string()
}
