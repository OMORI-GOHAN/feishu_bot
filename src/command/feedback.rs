use async_trait::async_trait;

use crate::{
    command::framework::{CommandContext, CommandHandler},
    feishu::message::MessageContent,
};

pub struct FeedbackDetailCommand;
pub struct FeedbackConfirmCommand;
pub struct FeedbackReplyCommand;
pub struct FeedbackResolveCommand;

pub fn register_commands(registry: &mut super::framework::CommandRegistry) -> anyhow::Result<()> {
    registry.register(Box::new(FeedbackDetailCommand))?;
    registry.register(Box::new(FeedbackConfirmCommand))?;
    registry.register(Box::new(FeedbackReplyCommand))?;
    registry.register(Box::new(FeedbackResolveCommand))?;

    Ok(())
}

#[async_trait]
impl CommandHandler for FeedbackDetailCommand {
    fn name(&self) -> &'static str {
        "查看"
    }

    fn usage(&self) -> &'static str {
        "查看 <问题id>：查看反馈详情和回复记录"
    }

    async fn handle(
        &self,
        ctx: &mut CommandContext<'_>,
        args: &str,
    ) -> anyhow::Result<Vec<MessageContent>> {
        match ctx.resolve_feedback_id(args).await? {
            Some(id) => match ctx.yqwork_client.get_feedback_detail(id).await? {
                Some(feedback) => {
                    ctx.reply_feedback_id = Some(feedback.id);
                    let replies = ctx.yqwork_client.get_feedback_replies(feedback.id).await?;
                    let text = format_feedback_detail(&feedback, &replies);

                    Ok(vec![MessageContent::Text { text }])
                }
                None => Ok(vec![MessageContent::Text {
                    text: "未找到该反馈".to_string(),
                }]),
            },
            None => Ok(vec![MessageContent::Text {
                text: self.usage().to_string(),
            }]),
        }
    }
}

#[async_trait]
impl CommandHandler for FeedbackConfirmCommand {
    fn name(&self) -> &'static str {
        "确认"
    }

    fn usage(&self) -> &'static str {
        "确认 <问题id>：将反馈标记为已确认"
    }

    async fn handle(
        &self,
        ctx: &mut CommandContext<'_>,
        args: &str,
    ) -> anyhow::Result<Vec<MessageContent>> {
        match ctx.resolve_feedback_id(args).await? {
            Some(id) => match ctx.yqwork_client.get_feedback_detail(id).await? {
                Some(feedback) => {
                    ctx.reply_feedback_id = Some(feedback.id);
                    // 更新为已确认状态
                    let updated_feedback = ctx
                        .yqwork_client
                        .update_feedback_status(feedback.id, 1)
                        .await?;

                    Ok(vec![MessageContent::Text {
                        text: format!("反馈 #{} 已确认", updated_feedback.id),
                    }])
                }
                None => Ok(vec![MessageContent::Text {
                    text: "未找到该反馈".to_string(),
                }]),
            },
            None => Ok(vec![MessageContent::Text {
                text: self.usage().to_string(),
            }]),
        }
    }
}

#[async_trait]
impl CommandHandler for FeedbackReplyCommand {
    fn name(&self) -> &'static str {
        "回复"
    }

    fn usage(&self) -> &'static str {
        "回复 [问题id] <正文>: 添加回复"
    }

    async fn handle(
        &self,
        ctx: &mut CommandContext<'_>,
        args: &str,
    ) -> anyhow::Result<Vec<MessageContent>> {
        let args = args.trim_start();

        let quoted_id = ctx.resolve_feedback_id("").await?; // 优先尝试是否有引用

        let (feedback_id, content) = match quoted_id {
            Some(id) => (Some(id), args),
            None => {
                let (first, remaining) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
                (first.parse::<u32>().ok(), remaining.trim_start())
            }
        };

        // 解析ID参数
        match feedback_id {
            Some(id) => match ctx.yqwork_client.get_feedback_detail(id).await? {
                Some(feedback) => {
                    ctx.yqwork_client
                        .add_feedback_reply(feedback.id, content)
                        .await?;

                    let replies = ctx.yqwork_client.get_feedback_replies(feedback.id).await?;
                    let text = format_feedback_detail(&feedback, &replies);

                    ctx.reply_feedback_id = Some(feedback.id);
                    Ok(vec![MessageContent::Text { text }])
                }
                None => Ok(vec![MessageContent::Text {
                    text: "未找到该反馈".to_string(),
                }]),
            },
            None => Ok(vec![MessageContent::Text {
                text: self.usage().to_string(),
            }]),
        }
    }
}

#[async_trait]
impl CommandHandler for FeedbackResolveCommand {
    fn name(&self) -> &'static str {
        "解决"
    }

    fn usage(&self) -> &'static str {
        "解决 [问题id] [回复正文]：标记为已解决，可选择添加回复"
    }

    async fn handle(
        &self,
        ctx: &mut CommandContext<'_>,
        args: &str,
    ) -> anyhow::Result<Vec<MessageContent>> {
        let args = args.trim_start();

        let quoted_id = ctx.resolve_feedback_id("").await?; // 优先尝试是否有引用

        let (feedback_id, content) = match quoted_id {
            Some(id) => (Some(id), args),
            None => {
                let (first, remaining) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
                (first.parse::<u32>().ok(), remaining.trim_start())
            }
        };

        // 解析ID参数
        match feedback_id {
            Some(id) => match ctx.yqwork_client.get_feedback_detail(id).await? {
                Some(feedback) => {
                    if !content.is_empty() {
                        ctx.yqwork_client
                            .add_feedback_reply(feedback.id, content)
                            .await?;
                    }

                    let updated_feedback = ctx
                        .yqwork_client
                        .update_feedback_status(feedback.id, 3)
                        .await?;

                    let replies = ctx
                        .yqwork_client
                        .get_feedback_replies(updated_feedback.id)
                        .await?;
                    let text = format_feedback_detail(&updated_feedback, &replies);

                    ctx.reply_feedback_id = Some(updated_feedback.id);
                    Ok(vec![MessageContent::Text { text }])
                }
                None => Ok(vec![MessageContent::Text {
                    text: "未找到该反馈".to_string(),
                }]),
            },
            None => Ok(vec![MessageContent::Text {
                text: self.usage().to_string(),
            }]),
        }
    }
}

fn format_feedback_detail(
    feedback: &crate::yqwork::models::FeedbackDetail,
    replies: &[crate::yqwork::models::FeedbackReply],
) -> String {
    let mut text = format!(
        "#{}\n学号：{}\n时间：{}\n描述：{}\n\n--- 回复列表 ---",
        feedback.id,
        feedback.stu_id.as_deref().unwrap_or("未提供"),
        feedback.created_at.format("%Y-%m-%d %H:%M:%S"),
        feedback.desc,
    );

    if replies.is_empty() {
        text.push_str("\n暂无回复");
    }

    let mut ordered_replies: Vec<_> = replies.iter().collect();
    ordered_replies.sort_by_key(|reply| (reply.created_at, reply.id));

    for reply in ordered_replies {
        text.push_str(&format!(
            "\n[回复] {}: {}",
            reply.created_at.format("%Y-%m-%d %H:%M"),
            reply.msg.as_deref().unwrap_or(""),
        ));
    }

    if feedback.img_url.is_some() {
        text.push_str("\n\n（含有图片）");
    }

    text
}
