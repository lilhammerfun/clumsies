use super::{Client, Command, Envelope, Problem, Result, Value, args::SignIn, call, input, typed};
use clumsies_bridge::api::BrowserChallenge;
use clumsies_memory::sync::Credentials;

pub async fn login(
    client: &Client,
    default_server: String,
    options: SignIn,
    username: Option<String>,
    register: bool,
) -> Result<Value> {
    let server = options.server.unwrap_or(default_server);
    if let Some(username) = username {
        let credentials = Credentials {
            username,
            password: input::password(options.password_stdin)?,
        };
        return call(
            client,
            None,
            Command::Authenticate {
                server,
                credentials,
                register,
            },
        )
        .await;
    }
    let flow: BrowserChallenge = typed(
        client
            .call(Envelope {
                library: None,
                command: Command::BrowserLogin { server },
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
    Err(Problem::new("timeout", "浏览器登录已超时。"))
}
