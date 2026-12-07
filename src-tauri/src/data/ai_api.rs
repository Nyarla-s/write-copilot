use crate::custom_err::apperror::ErrorResponse;
use crate::data::ai_methods::{
    add_or_update_llm_cfg, add_prompt, cancel_request, chat_with_agent_competition, delete_llm_cfg,
    delete_prompt, get_all_prompt_from_db, get_provider_config, list_model_by_provider,
    list_providers,
};

use crate::data::data_methods::DataState;
use crate::data::structs::{ChatRequestDto, ChatState, LLMConfig, LLMConfigIn, Prompt};
use tauri::State;

#[tauri::command]
pub async fn list_ai_providers() -> Result<Vec<String>, ErrorResponse> {
    list_providers().await.map_err(ErrorResponse::from)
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
pub async fn list_llm_by_provider(provider: String) -> Result<Vec<String>, ErrorResponse> {
    list_model_by_provider(provider.as_str())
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
) -> Result<Vec<Prompt>, ErrorResponse> {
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
