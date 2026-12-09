use parking_lot::Mutex as ParkingLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkMetadata {
    pub chunk_id: u64,
    pub source_file_path: String,
    pub file_name: String,
    pub file_hash: String,
    pub chunk_index: usize,
    pub start_char_offset: usize,
    pub end_char_offset: usize,
    pub content: String,
    pub prev_chunk_id: Option<u64>,
    pub next_chunk_id: Option<u64>,
    pub embed: bool,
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

#[derive(Debug, Clone, Serialize, Deserialize, Hash, PartialEq, Eq)]
pub struct LLMConfigIn {
    pub api_key: String,
    pub base_url: String,
    pub provider_name: String,

    pub openai_like: Option<bool>,

    pub models_list_fetch_url: Option<String>,

    pub completions_url: Option<String>,

    pub responses_url: Option<String>,

    pub default_thinkable: Option<bool>,

    pub use_as_default: Option<bool>,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptDBIn {
    pub name: String,
    pub summary: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptDBOut {
    pub id: i64,
    pub name: String,
    pub summary: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub id: Option<i64>,
    pub name: String,
    pub summary: String,
    pub content: String,
}

pub struct ChatState {
    pub cancel_token: ParkingLock<HashMap<String, CancellationToken>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatRequestDto {
    pub conversion_id: String,
    pub user_message: String,
    pub provider: String,
    pub model_name: String,
    pub prompt_id: Option<i64>,
    pub write_hint: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastUsed {
    pub gen_provider: String,
    pub gen_model_name: String,
    pub gen_prompt_id: i64,
    pub polish_provider: String,
    pub polish_model_name: String,
    pub polish_prompt_id: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clientcfg {
    key: String,
    value: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookChapter {
    pub id: i64,
    pub book_id: i64,
    pub chapter: String,
    pub chapter_id: i64,
    pub base64ed_content: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub last_modified: OffsetDateTime,
    pub deleted: bool,
}
// TODO add workplace
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookChapterIn {
    pub book_id: i64,
    pub chapter: String,
    pub chapter_id: i64,
    pub base64ed_content: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub last_modified: OffsetDateTime,
    pub deleted: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub book_id: i64,
    pub book_name: String,
    pub author: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub last_modified: OffsetDateTime,
    pub deleted: bool,
}


#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookIn {
    pub book_hash: String,
    pub path: String,
}