//! 统一的错误类型。指令返回 `AppResult<T>`，出错时前端拿到的是一句中文说明（`Serialize` 成字符串）。

use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("数据库错误：{0}")]
    Db(#[from] rusqlite::Error),
    #[error("读写文件失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Msg(String),
}

pub type AppResult<T> = Result<T, AppError>;

/// 直接给一句话当错误：`return Err(msg("找不到这个作品"))`
pub fn msg(text: impl Into<String>) -> AppError {
    AppError::Msg(text.into())
}

impl From<zip::result::ZipError> for AppError {
    fn from(e: zip::result::ZipError) -> Self {
        msg(format!("读取压缩包失败：{e}"))
    }
}

impl From<image::ImageError> for AppError {
    fn from(e: image::ImageError) -> Self {
        msg(format!("处理图片失败：{e}"))
    }
}

impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        msg(e.to_string())
    }
}

// Tauri 指令的错误要能序列化：只送出给人看的那句话
impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

/// 现在的 Unix 时间（秒）
pub fn now_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
