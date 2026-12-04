use feishu_ws::{Event, Handler};

use crate::{config, feishu::message::MessageContent};

// 事件处理器
struct EventPrinter {
    // 目标群id
    target_chat_id: String,
    // 指令消息发送端
    message_tx: tokio::sync::mpsc::Sender<IncomingEvent>,
}

// 转交给业务处理的事件
pub(crate) enum IncomingEvent {
    Message(super::message::IncomingMessage),
    CardAction(super::card::IncomingCardAction),
}

// 处理事件与连接状态
impl Handler for EventPrinter {
    // 处理每一次监听到的事件
    fn on_event(&self, event: Event) {
        // 检查卡片按钮回调
        match parse_card_action(&event) {
            Ok(Some(incoming_action)) => {
                if incoming_action.chat_id != self.target_chat_id {
                    return;
                }
                println!(
                    "message_id: {0}, chat_id: {1}, sender_open_id: {2}, action: {3:?}",
                    incoming_action.message_id,
                    incoming_action.chat_id,
                    incoming_action.sender_open_id,
                    incoming_action.action
                );
                if let Err(error) = self
                    .message_tx
                    .try_send(IncomingEvent::CardAction(incoming_action))
                {
                    eprintln!("动作转交指令处理失败: {error}");
                }
                return;
            }
            Ok(None) => {}
            Err(error) => {
                eprintln!("出现错误: {:?}", error);
                return;
            }
        }

        match parse_message(&event) {
            Ok(Some(incoming_message)) => {
                // 忽略其他群的消息
                if incoming_message.chat_id != self.target_chat_id {
                    return;
                }
                println!(
                    "message_id: {0}, chat_id: {1}, sender_open_id: {2}, text: {3}, parent_message_id: {4:?}",
                    incoming_message.message_id,
                    incoming_message.chat_id,
                    incoming_message.sender_open_id,
                    incoming_message.text,
                    incoming_message.parent_message_id,
                );
                // 转交消息，通道满或关闭时丢弃并记录错误
                if let Err(error) = self
                    .message_tx
                    .try_send(IncomingEvent::Message(incoming_message))
                {
                    eprintln!("消息转交指令处理失败： {error}");
                }
            }
            Ok(None) => {}
            Err(error) => {
                eprintln!("出现错误: {:?}", error);
            }
        }
    }

    fn on_state(&self, state: feishu_ws::State) {
        println!("{:?}", state);
    }
}

// 同时运行长连接与指令处理
pub async fn listen(
    feishu_config: &crate::config::FeishuConfig,
    yqwork_config: &crate::config::YqworkConfig,
    shutdown: &tokio_util::sync::CancellationToken,
    bot_config: &crate::config::BotConfig,
    database_config: &crate::config::DatabaseConfig,
) -> anyhow::Result<()> {
    // 创建长连接客户端
    let ws_config = feishu_ws::Config::new(
        feishu_config.app_id.clone(),
        feishu_config.app_secret.clone(),
    );
    let ws_client = feishu_ws::Client::new(ws_config)?;

    // 用内部通道转交消息，最多暂存32条
    let (message_tx, message_rx) = tokio::sync::mpsc::channel::<IncomingEvent>(32);

    // 创建处理器
    let handler = EventPrinter {
        target_chat_id: bot_config.target_chat_id.clone(),
        message_tx,
    };

    // 复用回复客户端的HTTP连接和凭据缓存
    let mut feishu_client =
        crate::feishu::client::FeishuClient::new(crate::config::FeishuConfig {
            app_id: feishu_config.app_id.clone(),
            app_secret: feishu_config.app_secret.clone(),
        })?;

    // 创建工作台客户端
    let yqwork_client = crate::yqwork::client::YqworkClient::new(yqwork_config.clone())?;

    let storage = crate::storage::Storage::open(&database_config.path).await?;

    let listener_shutdown = shutdown.child_token();

    // 创建两个Future，由下方select同时推动执行
    let running = ws_client.run(&handler, listener_shutdown.cancelled());
    let commands = process_events(
        message_rx,
        &mut feishu_client,
        &yqwork_client,
        &listener_shutdown,
        &storage,
    );

    tokio::pin!(running);
    tokio::pin!(commands);

    tokio::select! {
        running_result = &mut running => {
            // 长连接结束，通知指令处理停止并等待当前指令完成
            listener_shutdown.cancel();
            let command_result = commands.await;

            // 优先返回长连接的错误
            running_result?;
            command_result?;

            return Ok(());
        }
        command_result = &mut commands => {
            // 指令处理结束，通知长连接停止并等待收尾
            listener_shutdown.cancel();
            let running_result = running.await;

            // 优先返回指令处理的错误
            command_result?;
            running_result?;

            return Ok(());
        }
    }
}

// 提取收到的文字消息
fn parse_message(event: &Event) -> anyhow::Result<Option<super::message::IncomingMessage>> {
    match event.event_type() {
        Some("im.message.receive_v1") => {
            match event
                .payload
                .pointer("/event/message/message_type")
                .and_then(|value| value.as_str())
            {
                Some("text") => {
                    // 提取消息标识、发送者与正文
                    let message_id = event
                        .payload
                        .pointer("/event/message/message_id")
                        .and_then(|value| value.as_str())
                        .ok_or_else(|| anyhow::anyhow!("消息事件缺少字段 message_id"))?;

                    let chat_id = event
                        .payload
                        .pointer("/event/message/chat_id")
                        .and_then(|value| value.as_str())
                        .ok_or_else(|| anyhow::anyhow!("消息事件缺少字段 chat_id"))?;

                    let sender_open_id = event
                        .payload
                        .pointer("/event/sender/sender_id/open_id")
                        .and_then(|value| value.as_str())
                        .ok_or_else(|| anyhow::anyhow!("消息事件缺少字段 sender_id/open_id"))?;

                    let content = event
                        .payload
                        .pointer("/event/message/content")
                        .and_then(|value| value.as_str())
                        .ok_or_else(|| anyhow::anyhow!("消息事件缺少字段 content"))?;

                    let parent_message_id = event
                        .payload
                        .pointer("/event/message/parent_id")
                        .and_then(|value| value.as_str())
                        .map(str::to_owned);

                    // 将正文JSON解析为文字内容
                    let message_content: crate::feishu::message::MessageContent =
                        serde_json::from_str(content)?;
                    let text = match message_content {
                        MessageContent::Text { text } => text,
                        MessageContent::Image { .. } => {
                            anyhow::bail!("消息正文识别为文字，却试图输出图片");
                        }
                        MessageContent::Card(_) => {
                            anyhow::bail!("消息正文识别为文字，却试图输出卡片");
                        }
                    };
                    let incoming_message = super::message::IncomingMessage {
                        message_id: message_id.to_owned(),
                        chat_id: chat_id.to_owned(),
                        sender_open_id: sender_open_id.to_owned(),
                        text: text,
                        parent_message_id,
                    };
                    Ok(Some(incoming_message))
                }
                Some(_) => Ok(None),
                None => {
                    anyhow::bail!("缺少字符串字段 message_type")
                }
            }
        }
        _ => Ok(None),
    }
}

// 解析按钮行为
fn parse_card_action(event: &Event) -> anyhow::Result<Option<super::card::IncomingCardAction>> {
    if event.event_type() != Some("card.action.trigger") {
        return Ok(None);
    }

    // 获取
    let message_id = event
        .payload
        .pointer("/event/context/open_message_id")
        .and_then(|value| value.as_str())
        .ok_or_else(|| anyhow::anyhow!("卡片回调缺少message_id"))?
        .to_string();

    let chat_id = event
        .payload
        .pointer("/event/context/open_chat_id")
        .and_then(|value| value.as_str())
        .ok_or_else(|| anyhow::anyhow!("卡片回调缺少chat_id"))?
        .to_string();

    let sender_open_id = event
        .payload
        .pointer("/event/operator/open_id")
        .and_then(|value| value.as_str())
        .ok_or_else(|| anyhow::anyhow!("卡片回调缺少open_id"))?
        .to_string();

    let value = event
        .payload
        .pointer("/event/action/value")
        .ok_or_else(|| anyhow::anyhow!("卡片回调缺少value"))?;

    let action: super::card::CardAction = serde_json::from_value(value.clone())?;

    let event_id = event
        .payload
        .pointer("/header/event_id")
        .and_then(|value| value.as_str())
        .ok_or_else(|| anyhow::anyhow!("卡片回调缺少event_id"))?
        .to_owned();

    let incoming_action = super::card::IncomingCardAction {
        message_id,
        chat_id,
        sender_open_id,
        action,
        event_id,
    };

    Ok(Some(incoming_action))
}

// 依次接收监听到的事件并执行指令
pub(crate) async fn process_events(
    mut message_rx: tokio::sync::mpsc::Receiver<IncomingEvent>,
    feishu_client: &mut crate::feishu::client::FeishuClient,
    yqwork_client: &crate::yqwork::client::YqworkClient,
    shutdown: &tokio_util::sync::CancellationToken,
    storage: &crate::storage::Storage,
) -> anyhow::Result<()> {
    // 创建并使用指令注册表
    let registry = crate::command::build_registry()?;

    // 每小时清理过期事件(每一小时触发一次清理)
    let mut cleanup_timer = tokio::time::interval(
        std::time::Duration::from_secs(60 * 60),
    );
    cleanup_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);


    loop {
        tokio::select! {
            // 同时就绪时优先停止
            biased;

            _ = shutdown.cancelled() => {
                return Ok(());
            }

            _ = cleanup_timer.tick() => {
                // 计算截止时间并清理过期事件(每次清理事件触发将清理一周前的过期事件)
                let cutoff = chrono::Utc::now().timestamp() - 7 * 24 * 60 * 60;
                match storage.delete_received_events_before(cutoff).await {
                    Ok(count) => {
                        println!("清理了{count}条过期事件");
                    },
                    Err(error) => {
                        eprintln!("过期事件清理失败，{error}");
                    }
                }
            }

            item = message_rx.recv() => {
                match item {
                    Some(IncomingEvent::Message(incoming_message)) => {
                        if let Some(command) = crate::command::parse_command(&incoming_message.text) {
                            // 跳过重复消息
                            let event_key = format!("message: {}", incoming_message.message_id);
                            if !storage.claim_event(&event_key).await? {
                                println!("跳过重复消息: {event_key}");
                                continue;
                            }

                            if let Err(error) = crate::command::execute_command(
                                &registry,
                                feishu_client,
                                yqwork_client,
                                &incoming_message,
                                &command,
                                storage)
                            .await {
                                report_operation_error(
                                    feishu_client,
                                    &incoming_message.message_id,
                                    &command.name, &error
                                ).await;
                            }
                        }
                    },
                    Some(IncomingEvent::CardAction(incoming_action)) => {
                        // 跳过重复消息
                        let event_key = format!("card:{}", incoming_action.event_id);
                        if !storage.claim_event(&event_key).await? {
                            println!("跳过重复卡片事件: {event_key}");
                            continue;
                        }

                        if let Err(error) = super::card::handle_card_action(
                            &incoming_action,
                            feishu_client,
                            yqwork_client,
                            storage,
                        ).await {
                            report_operation_error(
                                feishu_client,
                                &incoming_action.message_id,
                                incoming_action.action.name(),
                                &error
                            ).await;
                        }
                    },
                    None => {
                        anyhow::bail!("内部消息通道已关闭");
                    }
                }
            }
        }
    }
}

// 出现错误时发送错误信息
async fn report_operation_error(
    feishu_client: &mut crate::feishu::client::FeishuClient,
    message_id: &str,
    operation: &str,
    error: &anyhow::Error,
) {
    eprintln!("{operation}失败：{error:#}");
    let error_message_content = MessageContent::Text {
        text: format!("执行{operation}时发生错误，请查看日志了解详情"),
    };

    if let Err(notice_error) = feishu_client
        .reply_message(message_id, &error_message_content)
        .await
    {
        eprintln!("错误提示发送失败: {notice_error}");
    }
}
