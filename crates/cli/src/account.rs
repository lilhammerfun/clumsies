use super::{Client, Command, Envelope, Problem, Result, Value, args::SignIn, call, input, typed};
use clumsies_bridge::api::BrowserChallenge;
use clumsies_memory::sync::{EmailChallenge, EmailRequest, EmailVerification, Provider};

pub async fn login(client: &Client, options: SignIn) -> Result<Value> {
    if let Some(email) = options.email {
        let challenge: EmailChallenge =
            typed(call(client, None, Command::SendEmail(EmailRequest { email })).await?)?;
        eprintln!("验证码已发送，10 分钟内有效。");
        let mut remaining = if options.code_stdin { 1 } else { 5 };
        loop {
            let code = input::code(options.code_stdin)?;
            let result = call(
                client,
                None,
                Command::VerifyEmail(EmailVerification {
                    id: challenge.id,
                    code,
                }),
            )
            .await;
            remaining -= 1;
            match result {
                Err(problem)
                    if remaining > 0
                        && matches!(problem.code.as_str(), "unauthorized" | "invalid") =>
                {
                    eprintln!("{}", problem.message);
                }
                other => return other,
            }
        }
    }
    let provider = match options.provider.as_deref() {
        Some("github") => Provider::Github,
        Some("google") => Provider::Google,
        _ => return Err(Problem::new("invalid", "请选择登录方式。")),
    };
    let flow: BrowserChallenge = typed(
        client
            .call(Envelope {
                library: None,
                command: Command::BrowserLogin { provider },
            })
            .await?,
    )?;
    eprintln!("请在浏览器中登录\n{}", flow.url);
    for _ in 0..150 {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let result = call(client, None, Command::CompleteLogin { id: flow.id }).await?;
        if !result.is_null() {
            return Ok(result);
        }
    }
    let _ = call(client, None, Command::CancelLogin { id: flow.id }).await;
    Err(Problem::new("timeout", "浏览器登录已超时。"))
}
