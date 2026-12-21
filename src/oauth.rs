use super::*;
use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use sha2::{Digest, Sha256};
const KEY: &str = "youtube-oauth-refresh-token";
#[derive(Default)]
pub struct OAuth {
    flows: HashMap<String, Flow>,
    applied: bool,
}
struct Flow {
    device: String,
    user: String,
    url: String,
    expires: DateTime<Utc>,
    next: DateTime<Utc>,
    interval: i64,
}
fn cipher(secret: &str) -> Aes256Gcm {
    Aes256Gcm::new(&Sha256::digest(format!(
        "discord-control/youtube-oauth/v1\0{secret}"
    )))
}
fn encrypt(secret: &str, token: &str) -> Result<Vec<u8>> {
    let nonce = rand::random::<[u8; 12]>();
    let mut out = vec![1];
    out.extend(nonce);
    out.extend(
        cipher(secret)
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: token.as_bytes(),
                    aad: KEY.as_bytes(),
                },
            )
            .map_err(|_| anyhow::anyhow!("encrypt"))?,
    );
    Ok(out)
}
fn decrypt(secret: &str, data: &[u8]) -> Result<String> {
    ensure!(data.len() >= 29 && data[0] == 1);
    Ok(String::from_utf8(
        cipher(secret)
            .decrypt(
                Nonce::from_slice(&data[1..13]),
                Payload {
                    msg: &data[13..],
                    aad: KEY.as_bytes(),
                },
            )
            .map_err(|_| anyhow::anyhow!("decrypt"))?,
    )?)
}
async fn apply(a: &App, token: Option<&str>) -> Result<()> {
    let res = a
        .http
        .post(format!("{}/youtube", a.lava_url))
        .header("Authorization", &a.lava_password)
        .json(
            &json!({"refreshToken":token,"skipInitialization":true,"poToken":"","visitorData":""}),
        )
        .send()
        .await?;
    ensure!(
        res.status() == 204,
        api::Public("Lavalink chưa nhận xác thực YouTube.")
    );
    Ok(())
}
async fn saved(a: &App) -> Result<Option<Vec<u8>>> {
    Ok(
        sqlx::query_scalar(r#"SELECT ciphertext FROM "IntegrationSecret" WHERE name=$1"#)
            .bind(KEY)
            .fetch_optional(&a.db)
            .await?,
    )
}
pub async fn restore(a: &App) -> Result<()> {
    let mut state = a.oauth.lock().await;
    state.applied = false;
    if let Some(data) = saved(a).await? {
        apply(a, Some(&decrypt(&a.secret, &data)?)).await?;
        state.applied = true;
    }
    Ok(())
}
fn provider(key: &str) -> Result<String> {
    env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| api::Public("Chưa cấu hình OAuth client YouTube.").into())
}
pub async fn handle(a: &App, m: &str, path: &[&str], key: &str) -> Result<V> {
    let mut state = a.oauth.lock().await;
    let mut status = "";
    let now = Utc::now();
    if state.flows.get(key).is_some_and(|f| f.expires <= now) {
        status = "expired"
    }
    state.flows.retain(|_, f| f.expires > now);
    match (m, path) {
        ("GET", []) => {}
        ("POST", ["start"]) => {
            if !state.flows.contains_key(key) {
                let client = provider("YOUTUBE_CLIENT_ID")?;
                provider("YOUTUBE_CLIENT_SECRET")?;
                let v: V = a
                    .http
                    .post("https://www.youtube.com/o/oauth2/device/code")
                    .form(&[
                        ("client_id", client.as_str()),
                        (
                            "scope",
                            "http://gdata.youtube.com https://www.googleapis.com/auth/youtube",
                        ),
                        ("device_id", &uid()[..32]),
                        ("device_model", "ytlr::"),
                    ])
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
                let url = reqwest::Url::parse(text(&v["verification_url"]))?;
                ensure!(
                    url.scheme() == "https"
                        && url.username().is_empty()
                        && url.password().is_none()
                        && url.port().is_none()
                        && matches!(
                            url.host_str(),
                            Some(
                                "www.youtube.com"
                                    | "youtube.com"
                                    | "www.google.com"
                                    | "google.com"
                                    | "accounts.google.com"
                            )
                        )
                );
                let interval = v["interval"].as_i64().unwrap_or(5).clamp(5, 60);
                let ttl = v["expires_in"].as_i64().unwrap_or(0).min(1800);
                ensure!(
                    ttl > 0
                        && !text(&v["device_code"]).is_empty()
                        && (1..=64).contains(&text(&v["user_code"]).len())
                );
                state.flows.insert(
                    key.into(),
                    Flow {
                        device: text(&v["device_code"]).into(),
                        user: text(&v["user_code"]).into(),
                        url: url.to_string(),
                        expires: now + chrono::Duration::seconds(ttl),
                        next: now + chrono::Duration::seconds(interval),
                        interval,
                    },
                );
            }
        }
        ("POST", ["poll"]) => {
            if let Some(f) = state.flows.get_mut(key)
                && now >= f.next
            {
                f.next = now + chrono::Duration::seconds(f.interval);
                let v: V = a
                    .http
                    .post("https://www.youtube.com/o/oauth2/token")
                    .form(&[
                        ("client_id", provider("YOUTUBE_CLIENT_ID")?),
                        ("client_secret", provider("YOUTUBE_CLIENT_SECRET")?),
                        ("code", f.device.clone()),
                        (
                            "grant_type",
                            "http://oauth.net/grant_type/device/1.0".into(),
                        ),
                    ])
                    .send()
                    .await?
                    .json()
                    .await?;
                match text(&v["error"]) {
                    "authorization_pending" => {}
                    "slow_down" => {
                        f.interval += 5;
                        f.next = now + chrono::Duration::seconds(f.interval);
                    }
                    "access_denied" | "expired_token" => {
                        status = if v["error"] == "access_denied" {
                            "denied"
                        } else {
                            "expired"
                        };
                        state.flows.remove(key);
                    }
                    "" => {
                        let token = text(&v["refresh_token"]);
                        ensure!(!token.is_empty());
                        sqlx::query(r#"INSERT INTO "IntegrationSecret"(name,ciphertext) VALUES($1,$2) ON CONFLICT(name) DO UPDATE SET ciphertext=excluded.ciphertext,"updatedAt"=NOW()"#).bind(KEY).bind(encrypt(&a.secret,token)?).execute(&a.db).await?;
                        state.flows.clear();
                        state.applied = apply(a, Some(token)).await.is_ok();
                    }
                    _ => anyhow::bail!(api::Public("YouTube từ chối yêu cầu xác thực.")),
                }
            }
        }
        ("POST", ["apply"]) => {
            let data = saved(a).await?.context("not saved")?;
            apply(a, Some(&decrypt(&a.secret, &data)?)).await?;
            state.applied = true;
        }
        ("DELETE", ["pending"]) => {
            state.flows.remove(key);
        }
        ("DELETE", []) => {
            apply(a, None).await?;
            sqlx::query(r#"DELETE FROM "IntegrationSecret" WHERE name=$1"#)
                .bind(KEY)
                .execute(&a.db)
                .await?;
            state.applied = false;
            state.flows.clear();
        }
        _ => anyhow::bail!("oauth action"),
    }
    let connected = saved(a).await?.is_some();
    if let Some(f) = state.flows.get(key) {
        return Ok(
            json!({"connected":connected,"applied":state.applied,"state":"pending","verificationUrl":f.url,"userCode":f.user,"expiresAt":f.expires,"interval":f.interval}),
        );
    }
    if status.is_empty() {
        status = if !connected {
            "idle"
        } else if state.applied {
            "connected"
        } else {
            "saved"
        };
    }
    Ok(json!({"state":status,"connected":connected,"applied":state.applied}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_roundtrip() {
        let data = encrypt("demo", "fixture").unwrap();
        assert_eq!(decrypt("demo", &data).unwrap(), "fixture");
        assert!(decrypt("invalid", &data).is_err());
    }
}
