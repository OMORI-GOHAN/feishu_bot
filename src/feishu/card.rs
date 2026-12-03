// 卡片按钮携带的动作
#[derive(serde::Deserialize, Debug)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum CardAction {
    FeedbackList {
        status: u32,
        page: u32,
        page_size: u32,
    },
}

impl CardAction {
    pub fn name(&self) -> &'static str {
        match self {
            Self::FeedbackList { .. } => "查询反馈列表",
        }
    }
}

// 收到的卡片交互
pub struct IncomingCardAction {
    pub message_id: String,     // 被点击的卡片id
    pub chat_id: String,        // 所在群
    pub sender_open_id: String, // 点击人
    pub action: CardAction,     // 解析好的动作
}

pub fn text_card(title: &str, content: &str) -> anyhow::Result<serde_json::Value> {
    // 获取json
    let mut card: serde_json::Value = serde_json::from_str(include_str!("cards/text.json"))?;

    // 修改标题和正文
    card["header"]["title"]["content"] = serde_json::json!(title);
    card["body"]["elements"][0]["content"] = serde_json::json!(content);

    Ok(card)
}

// 生成反馈列表卡片
pub fn feedback_list_card(
    feedbacks: &crate::yqwork::models::FeedbackPage,
    status: u32,
    page: u32,
    page_size: u32,
) -> anyhow::Result<serde_json::Value> {
    let status_text = match status {
        0 => "待确认",
        1 => "已确认等待处理",
        2 => "正在处理",
        3 => "已关闭",
        _ => anyhow::bail!("查询了错误的反馈状态"),
    };

    if page_size == 0 {
        anyhow::bail!("每页反馈数不能为0");
    }
    let total_page = feedbacks.count.div_ceil(page_size).max(1);

    let mut card: serde_json::Value =
        serde_json::from_str(include_str!("cards/feedback_list.json"))?;

    let mut content = String::new();
    if feedbacks.rows.is_empty() {
        content = "当前页没有反馈".to_string();
    } else {
        for feedback in &feedbacks.rows {
            content.push_str(&format!("#{}\n{}", feedback.id, feedback.desc));
            if feedback.img_url.is_some() {
                content.push_str("\n (含有图片)");
            }
            content.push_str("\n\n");
        }
    }

    // 标题
    card["header"]["title"]["content"] = serde_json::json!(format!("反馈列表 · {status_text}"));
    // 总条数说明
    card["body"]["elements"][1]["content"] =
        serde_json::json!(format!("共{}条反馈", feedbacks.count));
    // 页码
    card["body"]["elements"][4]["columns"][1]["elements"][0]["content"] =
        serde_json::json!(format!("第 {page}/{total_page} 页"));
    // 正文
    card["body"]["elements"][2]["content"] = serde_json::json!(content);

    // 切换状态时回到第一页
    for (index, target_status) in [0u32, 1, 3].into_iter().enumerate() {
        let button = &mut card["body"]["elements"][0]["columns"][index]["elements"][0];
        button["behaviors"] = serde_json::json!([
            {
                "type": "callback",
                "value": {
                    "action": "feedback_list",
                    "status": target_status,
                    "page": 1,
                    "page_size": page_size
                }
            }
        ]);
        // 高亮并禁用当前状态
        button["type"] = serde_json::json!(if target_status == status {
            "primary"
        } else {
            "default"
        });
        button["disabled"] = serde_json::json!(target_status == status);
    }

    // 动态设置按钮参数
    let next_button = &mut card["body"]["elements"][4]["columns"][2]["elements"][0];
    next_button["behaviors"] = serde_json::json!([
        {
            "type": "callback",
            "value": {
                "action": "feedback_list",
                "status": status,
                "page": page.saturating_add(1),
                "page_size": page_size
            }
        }
    ]);
    next_button["disabled"] = serde_json::json!(page >= total_page);

    let previous_button = &mut card["body"]["elements"][4]["columns"][0]["elements"][0];
    previous_button["behaviors"] = serde_json::json!([
        {
            "type": "callback",
            "value": {
                "action": "feedback_list",
                "status": status,
                "page": page.saturating_sub(1).max(1),
                "page_size": page_size
            }
        }
    ]);
    previous_button["disabled"] = serde_json::json!(page <= 1);

    Ok(card)
}

pub async fn handle_card_action(
    incoming_action: &IncomingCardAction,
    feishu_client: &mut super::client::FeishuClient,
    yqwork_client: &crate::yqwork::client::YqworkClient,
) -> anyhow::Result<()> {
    match &incoming_action.action {
        CardAction::FeedbackList {
            status,
            page,
            page_size,
        } => {
            // 记录反馈查询耗时
            let started = std::time::Instant::now();
            let feedbacks = yqwork_client
                .get_feedback_list(*status, *page, *page_size)
                .await?;
            println!("查询反馈耗时：{:?}", started.elapsed());

            let card = feedback_list_card(&feedbacks, *status, *page, *page_size)?;

            // 记录卡片更新耗时
            let update_started = std::time::Instant::now();
            feishu_client
                .update_card(&incoming_action.message_id, &card)
                .await?;
            println!("更新卡片耗时：{:?}", update_started.elapsed());
        }
    }
    Ok(())
}
