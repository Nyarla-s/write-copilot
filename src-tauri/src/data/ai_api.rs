use crate::custom_err::apperror::ErrorResponse;
use crate::data::ai_methods::{
    add_or_update_llm_cfg, add_prompt, cancel_request, chat_with_agent_competition, delete_llm_cfg,
    delete_prompt, get_all_prompt_from_db, get_last_used_llm_from_db, get_provider_config,
    list_model_by_provider, list_providers, save_or_update_last_used_llm_from_db,
};

use crate::data::data_methods::DataState;
use crate::data::structs::{
    ChatRequestDto, ChatState, LLMConfig, LLMConfigIn, LastUsed, Prompt, PromptDBOut,
};
use tauri::State;

#[tauri::command]
pub async fn list_ai_providers(force: bool) -> Result<Vec<String>, ErrorResponse> {
    list_providers(force).await.map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn get_ai_provider_config(provider_name: String) -> Result<LLMConfig, ErrorResponse> {
    get_provider_config(&provider_name).map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn delete_ai_provider(provider_name: String) -> Result<String, ErrorResponse> {
    delete_llm_cfg(&provider_name)
        .await
        .map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn list_llm_by_provider(
    provider: String,
    force_update: bool,
) -> Result<Vec<String>, ErrorResponse> {
    list_model_by_provider(&provider, force_update)
        .await
        .map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn chat_with_agent_comp(
    all_message: State<'_, ChatState>,
    chat_payload: ChatRequestDto,
    data_state: State<'_, DataState>,
) -> Result<String, ErrorResponse> {
    chat_with_agent_competition(all_message, chat_payload, data_state.db.clone())
        .await
        .map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn add_or_update_a_prompt(
    prompt_payload: Prompt,
    data_state: State<'_, DataState>,
) -> Result<i64, ErrorResponse> {
    add_prompt(&prompt_payload, data_state.db.clone())
        .await
        .map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn delete_a_prompt(
    prompt_payload: Prompt,
    data_state: State<'_, DataState>,
) -> Result<i64, ErrorResponse> {
    delete_prompt(&prompt_payload, data_state.db.clone())
        .await
        .map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn get_all_prompts(
    data_state: State<'_, DataState>,
) -> Result<Vec<PromptDBOut>, ErrorResponse> {
    get_all_prompt_from_db(data_state.db.clone())
        .await
        .map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn cancel_current_chat(
    con_id: String,
    all_message: State<'_, ChatState>,
) -> Result<String, ErrorResponse> {
    cancel_request(&*con_id, all_message)
        .await
        .map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn add_update_llm_provider(con_id: LLMConfigIn) -> Result<String, ErrorResponse> {
    add_or_update_llm_cfg(&con_id)
        .await
        .map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn get_last_used_llm_cfg(
    data_state: State<'_, DataState>,
) -> Result<Option<LastUsed>, ErrorResponse> {
    get_last_used_llm_from_db(data_state.db.clone())
        .await
        .map_err(ErrorResponse::from)
}

#[tauri::command]
pub async fn set_update_last_used_llm_cfg(
    used: LastUsed,
    data_state: State<'_, DataState>,
) -> Result<bool, ErrorResponse> {
    save_or_update_last_used_llm_from_db(used, data_state.db.clone())
        .await
        .map_err(ErrorResponse::from)
}
