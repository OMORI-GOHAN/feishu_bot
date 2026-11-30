use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
pub struct Config {
    pub feishu: FeishuConfig,
    pub rabbitmq: RabbitMqConfig,
    pub bot: BotConfig,
    pub yqwork: YqworkConfig,
    pub database: DatabaseConfig,
}

#[derive(Deserialize, Clone)]
pub struct FeishuConfig {
    pub app_id: String,
    pub app_secret: String,
}

#[derive(Deserialize)]
pub struct RabbitMqConfig {
    pub url: String,
    pub queue: String,
    #[serde(default)]
    pub message_format: QueueMessageFormat,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum QueueMessageFormat {
    #[default]
    Text,
    Feedback,
}

#[derive(Deserialize)]
pub struct BotConfig {
    pub target_chat_id: String,
    pub admin_open_ids: Vec<String>,
}

#[derive(Deserialize, Clone)]
pub struct YqworkConfig {
    pub base_url: String,
    pub user_id: u32,
    pub jwt_secret: String,
}

#[derive(Deserialize)]
pub struct DatabaseConfig {
    pub path: String,
}

impl Config {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        // 加载配置
        let content = std::fs::read_to_string(path)?;
        let config: Self = toml::from_str(&content)?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        // 检查字段空值
        if self.feishu.app_id.trim().is_empty() {
            anyhow::bail!("feishu.app_id 不能为空");
        }

        if self.feishu.app_secret.trim().is_empty() {
            anyhow::bail!("feishu.app_secret 不能为空");
        }

        if self.rabbitmq.url.trim().is_empty() {
            anyhow::bail!("rabbitmq.url 不能为空");
        }

        if self.rabbitmq.queue.trim().is_empty() {
            anyhow::bail!("rabbitmq.queue 不能为空");
        }

        if self.bot.target_chat_id.trim().is_empty() {
            anyhow::bail!("bot.target_chat_id 不能为空");
        }

        if self.yqwork.base_url.trim().is_empty() {
            anyhow::bail!("yqwork.base_url 不能为空");
        }

        if self.yqwork.jwt_secret.trim().is_empty() {
            anyhow::bail!("yqwork.jwt_secret 不能为空")
        }

        if self.database.path.trim().is_empty() {
            anyhow::bail!("database.path 不能为空")
        }

        Ok(())
    }
}
