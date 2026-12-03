use async_trait::async_trait;

use crate::{
    command::framework::{CommandContext, CommandHandler},
    feishu::message::MessageContent,
};

pub struct FeedbackDetailCommand;
pub struct FeedbackConfirmCommand;
pub struct FeedbackReplyCommand;
pub struct FeedbackResolveCommand;
pub struct FeedbackImageCommand;
pub struct FeedbackListCommand;

pub fn register_commands(registry: &mut super::framework::CommandRegistry) -> anyhow::Result<()> {
    registry.register(Box::new(FeedbackDetailCommand))?;
    registry.register(Box::new(FeedbackConfirmCommand))?;
    registry.register(Box::new(FeedbackReplyCommand))?;
    registry.register(Box::new(FeedbackResolveCommand))?;
    registry.register(Box::new(FeedbackImageCommand))?;
    registry.register(Box::new(FeedbackListCommand))?;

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
                    // 尝试解析快捷回复
                    let content = match ctx.resolve_fast_reply_content(content).await? {
                        Some(content) => content,
                        None => {
                            // 若未成功找到快捷回复，则直接return跳过后续的操作，直接发送提示消息
                            return Ok(vec![MessageContent::Text {
                                text: "未找到该快捷回复，请使用 [回复列表] 查看可用的快捷回复"
                                    .to_string(),
                            }]);
                        }
                    };

                    ctx.yqwork_client
                        .add_feedback_reply(feedback.id, content.as_str())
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
                    // 尝试解析快捷回复 (这里如果参数里不含快捷回复的"#"，则也会正常把回复内容传进content里，我知道这里看起来有点蠢，但是我懒得改了)
                    let content = match ctx.resolve_fast_reply_content(content).await? {
                        Some(content) => content,
                        None => {
                            // 若未成功找到快捷回复，则直接return跳过后续的操作，直接发送提示消息
                            return Ok(vec![MessageContent::Text {
                                text: "未找到该快捷回复，请使用 [回复列表] 查看可用的快捷回复"
                                    .to_string(),
                            }]);
                        }
                    };

                    if !content.is_empty() {
                        ctx.yqwork_client
                            .add_feedback_reply(feedback.id, content.as_str())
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

#[async_trait]
impl CommandHandler for FeedbackImageCommand {
    fn name(&self) -> &'static str {
        "图片"
    }

    fn usage(&self) -> &'static str {
        "图片 [问题id]: 查看反馈附图"
    }

    async fn handle(
        &self,
        ctx: &mut CommandContext<'_>,
        args: &str,
    ) -> anyhow::Result<Vec<MessageContent>> {
        match ctx.resolve_feedback_id(args).await? {
            Some(id) => {
                // 根据当前得到的反馈id查找反馈
                match ctx.yqwork_client.get_feedback_detail(id).await? {
                    Some(feedback) => {
                        // 检查反馈的图片url
                        match feedback.img_url.as_deref() {
                            Some(url) => {
                                // 这里在干什么可以参考 /feishu/image.rs/第十行的注释
                                let image_data = ctx.feishu_client.download_image(url).await?;
                                let image_key = ctx.feishu_client.upload_image(image_data).await?;

                                ctx.reply_feedback_id = Some(feedback.id);

                                Ok(vec![MessageContent::Image { image_key }])
                            }
                            None => Ok(vec![MessageContent::Text {
                                text: "该反馈没有附加图片".to_string(),
                            }]),
                        }
                    }
                    None => Ok(vec![MessageContent::Text {
                        text: "未找到该反馈".to_string(),
                    }]),
                }
            }
            None => Ok(vec![MessageContent::Text {
                text: self.usage().to_string(),
            }]),
        }
    }
}

#[async_trait]
impl CommandHandler for FeedbackListCommand {
    fn name(&self) -> &'static str {
        "反馈列表"
    }

    fn usage(&self) -> &'static str {
        "反馈列表：以列表形式查看反馈"
    }

    async fn handle(
        &self,
        ctx: &mut CommandContext<'_>,
        _args: &str,
    ) -> anyhow::Result<Vec<MessageContent>> {
        let status = 3;
        let page = 1;
        let page_size = 5;

        let feedbacks = ctx
            .yqwork_client
            .get_feedback_list(status, page, page_size)
            .await?;
        let card = crate::feishu::card::feedback_list_card(&feedbacks, status, page, page_size)?;

        Ok(vec![MessageContent::Card(card)])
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
