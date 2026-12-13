//! Session creation and sync share the same server address. The address is part
//! of the local library identity, so equivalent trailing slashes are normalized.

mod merge;
mod sync;

use super::{Error, Result, http};
use clumsies_bridge::api::Problem;
use clumsies_memory::{
    Id, stable_id,
    sync::{BrowserSignIn, Credentials, Redemption, Session},
};
use reqwest::{Client, Response, StatusCode};
use std::time::Duration;

#[derive(Clone)]
pub(super) struct Service {
    origin: String,
    client: Client,
}

impl Service {
    pub fn new(address: &str) -> Result<Self> {
        let origin = http::endpoint(address)?
            .as_str()
            .trim_end_matches('/')
            .to_owned();
        Ok(Self {
            origin,
            client: http::client(Duration::from_secs(20))?,
        })
    }

    pub fn address(&self) -> &str {
        &self.origin
    }

    pub fn library(&self, account: Id) -> Id {
        stable_id("personal-library", &[&self.origin, &account.to_string()])
    }

    pub async fn authenticate(&self, register: bool, credentials: Credentials) -> Result<Session> {
        let path = if register { "register" } else { "login" };
        let response = self
            .client
            .post(format!("{}/v1/session/{path}", self.origin))
            .json(&credentials)
            .send()
            .await
            .map_err(|_| Error::Offline)?;
        session(
            response,
            if register {
                Operation::Register
            } else {
                Operation::Password
            },
        )
        .await
    }

    pub async fn browser(&self) -> Result<BrowserSignIn> {
        let response = self
            .client
            .post(format!("{}/v1/session/oidc", self.origin))
            .send()
            .await
            .map_err(|_| Error::Offline)?;
        http::bounded(checked(response, Operation::Browser).await?, 16 * 1024).await
    }

    pub async fn redeem(&self, proof: &Redemption) -> Result<Option<Session>> {
        let response = self
            .client
            .post(format!("{}/v1/session/redeem", self.origin))
            .json(proof)
            .send()
            .await
            .map_err(|_| Error::Offline)?;
        if response.status() == StatusCode::ACCEPTED {
            return Ok(None);
        }
        session(response, Operation::Browser).await.map(Some)
    }

    pub async fn logout(&self, token: &str) -> Result<()> {
        let response = self
            .client
            .post(format!("{}/v1/session/logout", self.origin))
            .bearer_auth(token)
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .map_err(|_| Error::Offline)?;
        checked(response, Operation::Logout).await?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Operation {
    Register,
    Password,
    Browser,
    Logout,
    Sync,
}

async fn session(response: Response, operation: Operation) -> Result<Session> {
    let session: Session = http::bounded(checked(response, operation).await?, 8192).await?;
    if session.account.is_nil()
        || session.username.is_empty()
        || session.token.len() != 64
        || !session.token.bytes().all(|b| b.is_ascii_hexdigit())
        || session.expires_at <= super::now()
    {
        return Err(Error::Integrity);
    }
    Ok(session)
}

async fn checked(response: Response, operation: Operation) -> Result<Response> {
    if response.status().is_success() {
        return Ok(response);
    }
    let (code, message) = match response.status() {
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => (
            "invalid",
            match operation {
                Operation::Register => "请检查用户名格式，并设置至少 15 个字符的密码。",
                Operation::Password => "请检查用户名和密码的格式。",
                Operation::Browser => "登录链接无效。请回到 Clumsies 重新发起浏览器登录。",
                Operation::Sync => "个人服务无法读取这批更改。请确认客户端与服务的版本兼容。",
                Operation::Logout => "个人服务未能确认退出登录。",
            },
        ),
        StatusCode::UNAUTHORIZED => (
            "unauthorized",
            match operation {
                Operation::Password | Operation::Register => {
                    "登录失败。请核对个人服务地址、用户名和密码。"
                }
                Operation::Browser => "未能验证浏览器登录。请回到 Clumsies 重新登录。",
                Operation::Logout | Operation::Sync => "登录已失效。请重新登录后再试。",
            },
        ),
        StatusCode::FORBIDDEN => (
            "forbidden",
            match operation {
                Operation::Register => "这个服务暂不接受新注册。请使用已有账号登录。",
                Operation::Browser => "这个服务未开启浏览器登录。请检查服务地址或使用密码登录。",
                Operation::Password => "这个服务未开启密码登录。请检查服务地址或通过浏览器登录。",
                Operation::Sync | Operation::Logout => "个人服务拒绝了请求。请检查账号权限。",
            },
        ),
        StatusCode::TOO_MANY_REQUESTS => ("busy", "尝试次数过多，请稍后再试。"),
        StatusCode::CONFLICT => {
            let body: serde_json::Value = http::bounded(response, 1024).await?;
            if body["code"] == "name_taken" {
                ("name_taken", "这个用户名已被使用。请换个名字，或直接登录。")
            } else {
                (
                    "cursor",
                    "本机和个人服务的同步进度不一致。请确认连接的是原来的服务，并检查是否恢复过备份。",
                )
            }
        }
        StatusCode::PAYLOAD_TOO_LARGE => (
            "too_large",
            "本次发送的记录过大，超过了个人服务允许的大小。",
        ),
        _ => return Err(Error::Offline),
    };
    Err(Error::Service(Problem::new(code, message)))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn failure(status: StatusCode, operation: Operation) -> Problem {
        let response = axum::http::Response::builder()
            .status(status)
            .body("private server diagnostic")
            .unwrap();
        let problem = checked(response.into(), operation)
            .await
            .unwrap_err()
            .problem();
        assert!(!problem.message.contains("private server diagnostic"));
        problem
    }

    #[tokio::test]
    async fn error_guidance_matches_the_failed_operation() {
        let login = failure(StatusCode::UNAUTHORIZED, Operation::Password).await;
        let sync = failure(StatusCode::UNAUTHORIZED, Operation::Sync).await;
        assert_eq!(login.code, "unauthorized");
        assert_eq!(sync.code, login.code);
        assert!(login.message.contains("密码"));
        assert!(sync.message.contains("重新登录"));
        assert!(!sync.message.contains("密码"));

        let malformed = failure(StatusCode::UNPROCESSABLE_ENTITY, Operation::Sync).await;
        assert_eq!(malformed.code, "invalid");
        assert!(malformed.message.contains("更改"));
        assert!(!malformed.message.contains("密码"));
        for (operation, guidance) in [
            (Operation::Register, "注册"),
            (Operation::Browser, "浏览器"),
            (Operation::Password, "密码"),
        ] {
            let problem = failure(StatusCode::FORBIDDEN, operation).await;
            assert_eq!(problem.code, "forbidden");
            assert!(problem.message.contains(guidance));
        }
    }
}
