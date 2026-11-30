use crate::config::QueueMessageFormat;

#[derive(serde::Deserialize)]
struct FeedbackNotification {
    id: u64,
    desc: String,
    stu_id: Option<String>,
    img_url: Option<String>,
}

// 将队列消息转换为正文和反馈关联id
pub(super) fn prepare_message(
    data: &[u8],
    format: QueueMessageFormat,
) -> anyhow::Result<(String, Option<u32>)> {
    match format {
        QueueMessageFormat::Text => Ok((std::str::from_utf8(data)?.to_owned(), None)),
        QueueMessageFormat::Feedback => {
            let feedback: FeedbackNotification = serde_json::from_slice(data)?;
            let feedback_id = u32::try_from(feedback.id)?;
            let mut text = format!(
                "收到新的反馈 #{}\n学号：{}\n描述：{}",
                feedback_id,
                feedback.stu_id.as_deref().unwrap_or("未提供"),
                feedback.desc,
            );
            if feedback.img_url.is_some() {
                text.push_str("\n\n（含有图片）");
            }
            Ok((text, Some(feedback_id)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_does_not_create_feedback_mapping() -> anyhow::Result<()> {
        let text = r#"{"id":5313,"desc":"普通文本中的JSON"}"#;
        let (body, feedback_id) = prepare_message(text.as_bytes(), QueueMessageFormat::Text)?;
        assert_eq!(body, text);
        assert_eq!(feedback_id, None);
        Ok(())
    }

    #[test]
    fn feedback_notification_preserves_id_and_body() -> anyhow::Result<()> {
        let payload = serde_json::json!({
            "id": 5313,
            "stu_id": "20260001",
            "desc": "第一行\n第二行",
            "img_url": "https://example.com/test.png",
        });
        let (body, feedback_id) =
            prepare_message(&serde_json::to_vec(&payload)?, QueueMessageFormat::Feedback)?;
        assert_eq!(feedback_id, Some(5313));
        assert_eq!(
            body,
            "收到新的反馈 #5313\n学号：20260001\n描述：第一行\n第二行\n\n（含有图片）"
        );
        Ok(())
    }

    #[test]
    fn invalid_feedback_is_not_treated_as_plain_text() {
        for payload in [
            serde_json::json!({"desc": "缺少id"}),
            serde_json::json!({"id": u64::from(u32::MAX) + 1, "desc": "id超出范围"}),
        ] {
            assert!(
                prepare_message(
                    &serde_json::to_vec(&payload).unwrap(),
                    QueueMessageFormat::Feedback,
                )
                .is_err()
            );
        }
    }
}
