use super::framework::CommandContext;
use crate::{command::framework::CommandHandler, feishu::message::MessageContent};
use async_trait::async_trait;

pub struct FastReplyUpdateCommand;
pub struct FastReplyDetailCommand;
pub struct FastReplyListCommand;
pub struct FastReplyDeleteCommand;

pub fn register_commands(registry: &mut super::framework::CommandRegistry) -> anyhow::Result<()> {
    registry.register(Box::new(FastReplyUpdateCommand))?;
    registry.register(Box::new(FastReplyDetailCommand))?;
    registry.register(Box::new(FastReplyListCommand))?;
    registry.register(Box::new(FastReplyDeleteCommand))?;

    Ok(())
}

#[async_trait]
impl CommandHandler for FastReplyDetailCommand {
    fn name(&self) -> &'static str {
        "回复详情"
    }

    fn usage(&self) -> &'static str {
        "回复详情 #<名称>：查看快捷回复全文"
    }

    async fn handle(
        &self,
        ctx: &mut CommandContext<'_>,
        args: &str,
    ) -> anyhow::Result<Vec<MessageContent>> {
        let text = match parse_fast_reply_id(args) {
            Some(id) => match ctx.storage.find_fast_reply(id).await? {
                Some(content) => format!("#{id}\n{content}"),
                None => format!("未找到快捷回复 #{id}"),
            },
            None => self.usage().to_string(),
        };
        Ok(vec![MessageContent::Text { text }])
    }
}

#[async_trait]
impl CommandHandler for FastReplyListCommand {
    fn name(&self) -> &'static str {
        "回复列表"
    }

    fn usage(&self) -> &'static str {
        "回复列表：查看快捷回复名称和摘要"
    }

    async fn handle(
        &self,
        ctx: &mut CommandContext<'_>,
        args: &str,
    ) -> anyhow::Result<Vec<MessageContent>> {
        if !args.trim().is_empty() {
            return Ok(vec![MessageContent::Text {
                text: self.usage().to_string(),
            }]);
        }

        let replies = ctx.storage.list_fast_replies().await?;
        let text = if replies.is_empty() {
            "当前没有任何快捷回复".to_string()
        } else {
            replies
                .iter()
                .map(|(id, content)| {
                    // 按字符截取，保留完整中文编码
                    let mut summary: String = content.chars().take(10).collect();
                    if content.chars().count() > 10 {
                        summary.push_str("...");
                    }
                    format!("#{id}\n{summary}")
                })
                .collect::<Vec<_>>()
                .join("\n\n")
        };
        Ok(vec![MessageContent::Text { text }])
    }
}

#[async_trait]
impl CommandHandler for FastReplyDeleteCommand {
    fn name(&self) -> &'static str {
        "回复删除"
    }

    fn usage(&self) -> &'static str {
        "回复删除 #<名称>：删除快捷回复"
    }

    async fn handle(
        &self,
        ctx: &mut CommandContext<'_>,
        args: &str,
    ) -> anyhow::Result<Vec<MessageContent>> {
        let text = match parse_fast_reply_id(args) {
            Some(id) => {
                if ctx.storage.delete_fast_reply(id).await? {
                    format!("快捷回复 #{id} 已删除")
                } else {
                    format!("未找到快捷回复 #{id}")
                }
            }
            None => self.usage().to_string(),
        };
        Ok(vec![MessageContent::Text { text }])
    }
}

// 详情和删除只接受一个带#的名称
fn parse_fast_reply_id(args: &str) -> Option<&str> {
    let id = args.trim().strip_prefix('#')?;
    if id.is_empty() || id.chars().any(char::is_whitespace) {
        return None;
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_fast_reply_commands_are_registered() -> anyhow::Result<()> {
        let registry = crate::command::build_registry()?;
        for name in ["回复更新", "回复详情", "回复列表", "回复删除"] {
            assert!(registry.find(name).is_some(), "缺少指令：{name}");
            assert!(registry.help_text().contains(name));
        }
        Ok(())
    }
}

#[async_trait]
impl CommandHandler for FastReplyUpdateCommand {
    fn name(&self) -> &'static str {
        "回复更新"
    }

    fn usage(&self) -> &'static str {
        "回复更新 #<名称> <正文>: 新增或更新快捷回复"
    }

    async fn handle(
        &self,
        ctx: &mut CommandContext<'_>,
        args: &str,
    ) -> anyhow::Result<Vec<MessageContent>> {
        match args.trim_start().split_once(char::is_whitespace) {
            Some((id_arg, content)) => match id_arg.strip_prefix('#') {
                Some(id) if !id.is_empty() => {
                    ctx.storage
                        .save_fast_reply(id, content.trim_start())
                        .await?;

                    Ok(vec![MessageContent::Text {
                        text: format!("快捷回复 #{id} 已保存"),
                    }])
                }
                _ => Ok(vec![MessageContent::Text {
                    text: self.usage().to_string(),
                }]),
            },
            None => Ok(vec![MessageContent::Text {
                text: self.usage().to_string(),
            }]),
        }
    }
}
