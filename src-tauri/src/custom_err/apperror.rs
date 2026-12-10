use log::error;
use serde::Serialize;
use thiserror::Error;
/// 应用内部流转的核心错误类型
#[derive(Debug, Error)]
pub enum AppError {
    #[error("json 转换错误")]
    JsonError(#[from] serde_json::Error),
    // ================= 1. 业务与权限错误 =================
    #[error("权限不足，无法执行此操作")]
    Forbidden,

    #[error("资源未找到: {0}")]
    NotFound(String),

    #[error("参数校验失败: {0}")]
    ValidationError(String),

    #[error("转换错误")]
    ParseError(String),

    // ================= 2. 数据库错误 =================

    // 使用 #[from] 可以让 rusqlite::Error 自动转换为 AppError::DatabaseError
    // 这样在调用 rusqlite 函数时可以直接使用 `?` 操作符
    #[error("数据库操作失败")]
    DatabaseError(#[from] rusqlite::Error),

    // ================= 3. 网络与第三方 SDK 错误 =================
    #[error("网络连接超时，请检查网络")]
    NetworkTimeout,

    #[error("无法连接到服务器")]
    NetworkConnection,

    #[error("第三方 ai 服务异常: {0}")]
    ThirdPartyAiError(String),

    #[error("外部网络请求失败")]
    NetworkError(#[from] reqwest::Error),
    // ================= 4. 系统与 IO 错误 =================
    #[error("文件读写失败: {0}")]
    IoError(#[from] std::io::Error),
    
    
    #[error("请求已被用户中断")]
    RequestCancelled,

    // ================= 5. 兜底错误 =================
    #[error("发生未知错误: {0}")]
    Unknown(String),
}

/// 返回给前端的标准化错误结构
#[derive(Debug, Clone, Serialize)]
pub struct ErrorResponse {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
}

impl From<AppError> for ErrorResponse {
    fn from(err: AppError) -> Self {
        // 默认 trace_id 为 None
        let mut trace_id: Option<String> = None;

        let (code, message) = match &err {
            // ================= 1. 业务与权限错误 (1xxx) =================
            AppError::Forbidden => (1002, err.to_string()),
            AppError::NotFound(_) => (1004, err.to_string()),
            AppError::ValidationError(_) => (1000, err.to_string()),


            // ================= 2. 数据库与本地解析错误 (2xxx) =================
            // 注意：脱敏处理，不暴露 SQL 语句和表结构
            AppError::DatabaseError(_) => (2001, "系统内部数据错误".to_string()),
            // 不暴露具体的 JSON 解析失败字段
            AppError::JsonError(_) => (2002, "数据格式解析异常".to_string()),
            AppError::ParseError(_) => (2002, "数据格式解析异常".to_string()),
            // ================= 3. 网络与第三方通用服务 (3xxx) =================
            AppError::NetworkTimeout => (3001, err.to_string()),
            AppError::NetworkConnection => (3002, err.to_string()),
            AppError::ThirdPartyAiError(_) => (3003, "AI 服务暂不可用，请稍后再试".to_string()),
            AppError::NetworkError(_) => (3005, "http请求失败".to_string()),
            
            // ================= 5. 系统与 IO 错误 (5xxx) =================
            // 脱敏：不暴露本地文件路径和系统底层 IO 错误
            AppError::IoError(_) => (5001, "本地文件系统读写异常".to_string()),
            AppError::Unknown(_) => (5000, err.to_string()),

            AppError::RequestCancelled => (6001, err.to_string()),
        };

        // 【重要】在后端打印真实的错误日志（使用 ?err 触发 Debug 格式，保留所有底层细节）
        error!("AppError captured, returning code {}: {:?}", code, err);

        ErrorResponse {
            code,
            message,
            trace_id,
        }
    }
}

