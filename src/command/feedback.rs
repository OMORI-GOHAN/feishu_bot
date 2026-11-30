use async_trait::async_trait;

use crate::{
    command::framework::{CommandContext, CommandHandler},
    feishu::message::MessageContent,
};

pub struct FeedbackDetailCommand;
pub struct FeedbackConfirmCommand;

pub fn register_commands(registry: &mut super::framework::CommandRegistry) -> anyhow::Result<()> {
    registry.register(Box::new(FeedbackDetailCommand))?;
    registry.register(Box::new(FeedbackConfirmCommand))?;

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
