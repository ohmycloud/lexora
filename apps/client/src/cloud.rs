//! Explicit cloud requests. Authentication tokens live only in memory for this app session.
use lexora_learning::Collection;
use lexora_sync::{PullResponse, PushRequest, PushResponse, Replica};
use nsh_core::{platform::HttpCache, prelude::*};
use serde::{Deserialize, de::DeserializeOwned};

#[derive(Clone, Deserialize, PartialEq)]
pub(crate) struct Account {
    pub id: String,
    pub username: String,
}
#[derive(Clone, Deserialize, PartialEq)]
pub(crate) struct Session {
    pub token: String,
    pub account: Account,
    #[serde(skip)]
    pub server: String,
}
// Deliberately omit Debug: bearer tokens must never enter debug logs.
pub(crate) fn server_url(raw: &str) -> Result<String, String> {
    let url = url::Url::parse(raw.trim()).map_err(|_| "服务器地址无效")?;
    let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !(url.scheme() == "https" || (url.scheme() == "http" && loopback))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err("请使用 HTTPS 服务器根地址；本机开发允许 HTTP localhost".into());
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}
pub(crate) async fn request<T: DeserializeOwned>(
    server: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Vec<u8>>,
) -> Result<T, String> {
    let mut request = HttpRequest::new(
        if body.is_some() { "POST" } else { "GET" },
        format!("{server}/api/v1/{path}"),
    );
    request.follow_redirects = false;
    request = request
        .cache(HttpCache::NoStore)
        .header("accept", "application/json");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    if let Some(body) = body {
        request = request
            .header("content-type", "application/json")
            .body(body);
    }
    let response = fetch(request)
        .await
        .map_err(|_| "无法连接服务器，请检查网络与地址".to_owned())?;
    if !response.ok() {
        return Err(match response.status() {
            401 => "登录已失效或账号密码错误",
            409 => "账号已存在或同步事件冲突",
            422 if path.starts_with("auth/") => "输入无效：账号 3–64 位，密码至少 12 字节",
            422 => "提交内容未通过服务器校验，请保留本机资料并检查版本兼容性",
            429 => "请求过于频繁，请稍后重试",
            503 => "服务器尚未配置云端服务",
            _ => "服务器请求失败",
        }
        .to_owned());
    }
    if response.body.len() > 16 * 1024 * 1024 {
        return Err("服务器响应超过安全上限".into());
    }
    serde_json::from_slice(&response.body).map_err(|_| "服务器返回格式不正确".into())
}
pub(crate) async fn authenticate(
    server: &str,
    username: &str,
    password: &str,
    register: bool,
) -> Result<Session, String> {
    let mut session: Session = request(
        server,
        if register {
            "auth/register"
        } else {
            "auth/login"
        },
        None,
        Some(
            serde_json::to_vec(&serde_json::json!({"username":username,"password":password}))
                .map_err(|e| e.to_string())?,
        ),
    )
    .await?;
    session.server = server.into();
    Ok(session)
}
pub(crate) async fn synchronize(
    server: &str,
    session: &Session,
    replica: &Replica,
    collection: &Collection,
) -> Result<(Replica, Collection, Vec<String>), String> {
    if server != session.server {
        return Err("服务器地址已更改，请退出后重新登录".into());
    }
    let namespace = format!("{server}/{}", session.account.id);
    if replica.account.as_ref().is_some_and(|a| a != &namespace) {
        return Err(
            "此本地资料已绑定其他账号或服务器。请使用独立应用资料目录，避免混合同步。".into(),
        );
    }
    let mut next = replica.clone();
    let mut personal = collection.clone();
    next.account = Some(namespace);
    let mut accepted = Vec::new();
    let mut events = Vec::new();
    let mut bytes = 0;
    for event in &next.outbox {
        let size = serde_json::to_vec(event).map_err(|e| e.to_string())?.len();
        if events.len() == 100 || bytes + size > 1_500_000 {
            break;
        }
        bytes += size;
        events.push(event.clone());
    }
    if !events.is_empty() {
        let uploaded: PushResponse = request(
            server,
            "sync/push",
            Some(&session.token),
            Some(
                serde_json::to_vec(&PushRequest {
                    events: events.clone(),
                })
                .map_err(|e| e.to_string())?,
            ),
        )
        .await?;
        if uploaded
            .accepted
            .iter()
            .any(|id| !events.iter().any(|e| e.id == *id))
        {
            return Err("服务器确认了未发送的事件".into());
        }
        accepted = uploaded.accepted;
    }
    // Apply bounded pages; failure before local commit keeps both cursor and the complete outbox.
    for _ in 0..100 {
        let page: PullResponse = request(
            server,
            &format!("sync/pull?cursor={}", next.cursor),
            Some(&session.token),
            None,
        )
        .await?;
        if page.events.len() > 100 || (page.has_more && page.next_cursor == next.cursor) {
            return Err("服务器分页无效".into());
        }
        next.apply(&mut personal, &page)
            .map_err(|e| e.to_string())?;
        if !page.has_more {
            next.acknowledge(&accepted).map_err(|e| e.to_string())?;
            return Ok((next, personal, accepted));
        }
    }
    Err("同步记录超过单次限制，请先导出备份并联系服务管理员".into())
}
