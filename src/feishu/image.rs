#[derive(serde::Deserialize)]
struct ImageUploadResponse {
    code: i32,
    msg: String,
    data: Option<UploadedImage>,
}

#[derive(serde::Deserialize)]
struct UploadedImage {
    image_key: String, // 将图片上传到飞书之后，飞书会分配一个编号，之后发送消息时引用这个编号就能发送图片
}

pub async fn upload_image(
    client: &reqwest::Client,
    access_token: &str,
    image_data: Vec<u8>,
) -> anyhow::Result<String> {
    // 将字节包装进文件项
    let image_part = reqwest::multipart::Part::bytes(image_data).file_name("feedback-image");

    // 构造表单
    let form = reqwest::multipart::Form::new()
        .text("image_type", "message")
        .part("image", image_part);

    let post_response = client
        .post("https://open.feishu.cn/open-apis/im/v1/images")
        .bearer_auth(access_token)
        .multipart(form)
        .send()
        .await?
        .error_for_status()?;
    let image_upload_response = post_response.json::<ImageUploadResponse>().await?;

    if image_upload_response.code != 0 {
        anyhow::bail!(
            "图片上传失败，错误码: {}，原因: {}",
            image_upload_response.code,
            image_upload_response.msg
        );
    }
    let data = image_upload_response
        .data
        .ok_or_else(|| anyhow::anyhow!("上传图片响应缺少data"))?;
    if data.image_key.trim().is_empty() {
        anyhow::bail!("上传图片响应中的 image_key 为空");
    }

    Ok(data.image_key)
}

pub async fn download_image(client: &reqwest::Client, url: &str) -> anyhow::Result<Vec<u8>> {
    let response = client.get(url).send().await?;

    let status = response.status();
    if !status.is_success() {
        anyhow::bail!("下载图片失败，HTTP状态: {status}");
    }

    let image_data = response.bytes().await?.to_vec();

    Ok(image_data)
}

pub async fn feedback_image_content(
    feishu_client: &mut super::client::FeishuClient,
    feedback: &crate::yqwork::models::FeedbackDetail,
) -> anyhow::Result<super::message::MessageContent> {
    match feedback.img_url.as_deref() {
        Some(url) => {
            let image_data = feishu_client.download_image(url).await?;
            let image_key = feishu_client.upload_image(image_data).await?;

            Ok(super::message::MessageContent::Image { image_key })
        }
        None => Ok(super::message::MessageContent::Text {
            text: "该反馈没有附加图片".to_string(),
        }),
    }
}
