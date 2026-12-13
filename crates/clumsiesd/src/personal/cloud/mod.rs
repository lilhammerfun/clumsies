//! Session creation and sync share the same server address. The address is part
//! of the local library identity, so equivalent trailing slashes are normalized.

mod merge;
mod sync;

use super::{Error, Result, http};
use clumsies_bridge::api::Problem;
use clumsies_memory::{
    Id, stable_id,
    sync::{
        BrowserRequest, BrowserSignIn, EmailChallenge, EmailRequest, EmailVerification, Methods,
        Redemption, Session,
    },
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

    pub async fn methods(&self) -> Result<Methods> {
        let response = self
            .client
            .get(format!("{}/v1/session/methods", self.origin))
            .send()
            .await
            .map_err(|_| Error::Offline)?;
        http::bounded(checked(response, Operation::Methods).await?, 1024).await
    }

    async fn post(&self, path: &str, body: &impl serde::Serialize) -> Result<Response> {
        self.client
            .post(format!("{}/v1/session/{path}", self.origin))
            .json(body)
            .send()
            .await
            .map_err(|_| Error::Offline)
    }

    pub async fn send(&self, body: EmailRequest) -> Result<EmailChallenge> {
        let response = self.post("email/send", &body).await?;
        http::bounded(checked(response, Operation::Send).await?, 1024).await
    }

    pub async fn verify(&self, body: EmailVerification) -> Result<Session> {
        session(self.post("email/verify", &body).await?, Operation::Verify).await
    }

    pub async fn browser(&self, body: BrowserRequest) -> Result<BrowserSignIn> {
        let response = self.post("browser", &body).await?;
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
    Send,
    Verify,
    Methods,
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
                Operation::Send => "请输入有效的邮箱地址。",
                Operation::Verify => "请输入六位数字验证码。",
                Operation::Methods => "无法获取登录方式，请稍后重试。",
                Operation::Browser => "登录链接无效。请回到 Clumsies 重新发起浏览器登录。",
                Operation::Sync => "个人服务无法读取这批更改。请确认客户端与服务的版本兼容。",
                Operation::Logout => "个人服务未能确认退出登录。",
            },
        ),
        StatusCode::UNAUTHORIZED => (
            "unauthorized",
            match operation {
                Operation::Verify => "验证码有误或已过期，请检查后重试或重新发送。",
                Operation::Send | Operation::Methods => "登录服务暂时不可用。",
                Operation::Browser => "未能验证浏览器登录。请回到 Clumsies 重新登录。",
                Operation::Logout | Operation::Sync => "登录已失效。请重新登录后再试。",
            },
        ),
        StatusCode::FORBIDDEN => (
            "forbidden",
            match operation {
                Operation::Send | Operation::Verify => "邮箱登录暂时不可用。",
                Operation::Browser => "浏览器登录暂时不可用。",
                Operation::Methods => "登录服务暂时不可用。",
                Operation::Sync | Operation::Logout => "个人服务拒绝了请求。请检查账号权限。",
            },
        ),
        StatusCode::TOO_MANY_REQUESTS => ("busy", "尝试次数过多，请稍后再试。"),
        StatusCode::SERVICE_UNAVAILABLE if matches!(operation, Operation::Send) => {
            ("unavailable", "验证码发送失败，请稍后重试。")
        }
        StatusCode::CONFLICT => ("cursor", "本机和云端的同步进度不一致，请稍后重试。"),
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
        let login = failure(StatusCode::UNAUTHORIZED, Operation::Verify).await;
        let sync = failure(StatusCode::UNAUTHORIZED, Operation::Sync).await;
        assert_eq!(login.code, "unauthorized");
        assert_eq!(sync.code, login.code);
        assert!(login.message.contains("验证码"));
        assert!(sync.message.contains("重新登录"));
        assert!(!sync.message.contains("验证码"));

        let malformed = failure(StatusCode::UNPROCESSABLE_ENTITY, Operation::Sync).await;
        assert_eq!(malformed.code, "invalid");
        assert!(malformed.message.contains("更改"));
        assert!(!malformed.message.contains("验证码"));
        for (operation, guidance) in [
            (Operation::Send, "邮箱"),
            (Operation::Browser, "浏览器"),
            (Operation::Verify, "邮箱"),
        ] {
            let problem = failure(StatusCode::FORBIDDEN, operation).await;
            assert_eq!(problem.code, "forbidden");
            assert!(problem.message.contains(guidance));
        }
    }
}
