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

    #[error("长桥服务异常: {0}")]
    LBSDK(String),

    #[error("第三方 ai 服务异常: {0}")]
    ThirdPartyAiError(String),

    #[error("外部网络请求失败")]
    NetworkError(#[from] reqwest::Error),
    // ================= 4. 系统与 IO 错误 =================
    #[error("文件读写失败: {0}")]
    IoError(#[from] std::io::Error),

    // ================= 新增：长桥 SDK 错误分类 =================
    /// 1. 长桥 OpenAPI 业务逻辑错误 (如：余额不足、非交易时间、订单不合法)
    /// 包含长桥官方的错误码、错误信息和用于提工单的 trace_id

    #[error("lb 未授权，请先登录")]
    Unauthorized(),

    #[error("未设置市场")]
    UnSetMarket,

    #[error("券商 API 业务异常 (Code: {code}, Trace: {trace_id}): {message}")]
    BrokerApiError {
        code: i64,
        message: String,
        trace_id: String,
    },

    /// 2. 纯 HTTP 网络层错误 (如：502 网关错误、404 找不到路由)
    #[error("券商 API 网络异常 (HTTP Status: {status_code})")]
    BrokerHttpError { status_code: u16 },

    /// 3. 鉴权/OAuth 错误 (如：App Key 错误、Token 过期、无权限)
    #[error("券商 API 鉴权失败: {0}")]
    BrokerAuthError(String),

    /// 4. SDK 内部或其他未知错误 (如：Protobuf 解析失败、本地网络断开)
    #[error("券商 SDK 内部异常")]
    BrokerSdkError(String),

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
            AppError::Unauthorized() => (1001, err.to_string()),

            AppError::Forbidden => (1002, err.to_string()),
            AppError::NotFound(_) => (1004, err.to_string()),
            AppError::ValidationError(_) => (1000, err.to_string()),
            AppError::UnSetMarket => (1005, err.to_string()),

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
            AppError::LBSDK(_) => (3004, "长桥基础服务异常".to_string()),
            AppError::NetworkError(_) => (3005, "http请求失败".to_string()),
            // ================= 4. 券商/长桥 API 专属错误 (4xxx) =================
            AppError::BrokerApiError {
                code,
                message: msg,
                trace_id: tid,
            } => {
                // 记录 trace_id 以便前端展示或用户反馈
                trace_id = Some(tid.clone());
                // 将长桥的原始 code 和 message 透传给前端，因为这是业务强相关的提示
                (4001, format!("{} (券商错误码: {})", msg, code))
            }
            AppError::BrokerHttpError { status_code } => {
                (4002, format!("券商网关异常 (HTTP 状态码: {})", status_code))
            }
            AppError::BrokerAuthError(_) => {
                // 脱敏：不暴露具体的 OAuth 失败原因（可能包含 token 或 key 信息）
                (4003, "券商服务鉴权失败，请联系管理员检查配置".to_string())
            }
            AppError::BrokerSdkError(_) => {
                // 脱敏：不暴露 SDK 内部的 Protobuf 或网络堆栈错误
                (4004, "券商服务暂时不可用，请稍后再试".to_string())
            }

            // ================= 5. 系统与 IO 错误 (5xxx) =================
            // 脱敏：不暴露本地文件路径和系统底层 IO 错误
            AppError::IoError(_) => (5001, "本地文件系统读写异常".to_string()),
            AppError::Unknown(_) => (5000, err.to_string()),

            AppError::RequestCancelled => (6001, err.to_string()),
        };

        // 【重要】在后端打印真实的错误日志（使用 ?err 触发 Debug 格式，保留所有底层细节）
        tracing::error!(?err, "AppError captured, returning code {}", code);

        ErrorResponse {
            code,
            message,
            trace_id,
        }
    }
}

