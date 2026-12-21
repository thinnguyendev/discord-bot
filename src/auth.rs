use super::*;
use axum::http::HeaderMap;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use sqlx::{Postgres, Transaction};

type Signature = Hmac<Sha256>;
const COOKIE: &str = "discord_bot_admin_session";
pub struct Session {
    pub sid: String,
    pub id: String,
    pub name: String,
}
#[derive(Default)]
pub struct Limits {
    attempts: Mutex<HashMap<String, (usize, Instant)>>,
    work: Mutex<()>,
}
fn sign(secret: &str, sid: &str) -> Signature {
    let mut mac = Signature::new_from_slice(secret.as_bytes()).expect("HMAC");
    mac.update(sid.as_bytes());
    mac
}
fn signed(secret: &str, sid: &str) -> String {
    format!(
        "{sid}.{}",
        B64.encode(sign(secret, sid).finalize().into_bytes())
    )
}
fn verify(secret: &str, value: &str) -> Option<String> {
    let (sid, sig) = value.rsplit_once('.')?;
    sign(secret, sid)
        .verify_slice(&B64.decode(sig).ok()?)
        .ok()?;
    Some(sid.into())
}
pub async fn session(app: &Server, h: &HeaderMap) -> Result<Option<Session>> {
    let Some(sid) = h
        .get("cookie")
        .and_then(|c| c.to_str().ok())
        .and_then(|s| {
            s.split(';')
                .find_map(|v| v.trim().strip_prefix(&format!("{COOKIE}=")))
        })
        .and_then(|v| verify(&app.secret, v))
    else {
        return Ok(None);
    };
    let row:Option<(String,String)>=sqlx::query_as(r#"SELECT u.id,u.username FROM "AdminSession" s JOIN "AdminUser" u ON u.id=s."adminUserId" WHERE s.id=$1 AND s."expiresAt">NOW()"#).bind(&sid).fetch_optional(&app.db).await?;
    Ok(row.map(|(id, name)| Session { sid, id, name }))
}
async fn hash(p: &str) -> Result<String> {
    ensure!(p.chars().count() >= 8 && p.len() <= 72, "password length");
    let p = p.to_owned();
    Ok(tokio::task::spawn_blocking(move || bcrypt::hash(p, 12)).await??)
}
pub async fn bootstrap(tx: &mut Transaction<'_, Postgres>) -> Result<()> {
    if !sqlx::query_scalar::<_, bool>(r#"SELECT EXISTS(SELECT FROM "AdminUser")"#)
        .fetch_one(&mut **tx)
        .await?
    {
        let name = env::var("ADMIN_BOOTSTRAP_USERNAME")?;
        ensure!(!name.trim().is_empty());
        let password = hash(&env::var("ADMIN_BOOTSTRAP_PASSWORD")?).await?;
        sqlx::query(r#"INSERT INTO "AdminUser"(id,username,"passwordHash","updatedAt") VALUES ($1,$2,$3,NOW())"#).bind(uid()).bind(name).bind(password).execute(&mut **tx).await?;
    }
    Ok(())
}
pub async fn update(
    app: &Server,
    action: &str,
    s: Option<&Session>,
    body: &V,
    ip: &str,
    secure: bool,
) -> Result<(u16, V, String)> {
    let cookie = |v: &str, ttl: i32| {
        format!(
            "{COOKIE}={v}; Path=/; Max-Age={ttl}; HttpOnly; SameSite=Strict{}",
            if secure { "; Secure" } else { "" }
        )
    };
    if action == "logout" {
        sqlx::query(r#"DELETE FROM "AdminSession" WHERE id=$1"#)
            .bind(&s.context("session")?.sid)
            .execute(&app.db)
            .await?;
        return Ok((200, ok(), cookie("", 0)));
    }
    let change = action == "account/password";
    let (name, key, pass) = if change {
        let s = s.context("session")?;
        (
            &*s.name,
            format!("password:{}", s.id),
            text(&body["currentPassword"]),
        )
    } else {
        (
            text(&body["username"]).trim(),
            ip.into(),
            text(&body["password"]),
        )
    };
    let reject = |code, msg: &str| Ok((code, json!({"error":msg}), String::new()));
    let _work = app.auth.work.lock().await;
    {
        let mut attempts = app.auth.attempts.lock().await;
        attempts.retain(|_, (_, t)| t.elapsed() < Duration::from_secs(900));
        if attempts.get(&key).is_some_and(|v| v.0 >= 8) {
            return reject(429, "Thử lại sau 15 phút.");
        }
    }
    let row: Option<(String, String)> =
        sqlx::query_as(r#"SELECT id,"passwordHash" FROM "AdminUser" WHERE username=$1"#)
            .bind(name)
            .fetch_optional(&app.db)
            .await?;
    let (user, old) = row.unwrap_or_else(|| {
        (
            String::new(),
            "$2a$12$Cnvt0O0T/zHwyDQqA0C9meSDAxD/5Aa9zZPxcO.hYRftkDjTHrg96".into(),
        )
    });
    let (input, stored) = (pass.to_owned(), old.clone());
    if pass.len() > 72
        || !tokio::task::spawn_blocking(move || bcrypt::verify(input, &stored)).await??
        || user.is_empty()
    {
        let mut attempts = app.auth.attempts.lock().await;
        let count = attempts.get(&key).map_or(1, |v| v.0 + 1);
        attempts.insert(key, (count, Instant::now()));
        return reject(
            if change { 400 } else { 401 },
            "Tên đăng nhập hoặc mật khẩu không đúng.",
        );
    }
    let mut tx = app.db.begin().await?;
    let current: String =
        sqlx::query_scalar(r#"SELECT "passwordHash" FROM "AdminUser" WHERE id=$1 FOR UPDATE"#)
            .bind(&user)
            .fetch_one(&mut *tx)
            .await?;
    if old != current {
        return reject(401, "Vui lòng đăng nhập lại.");
    }
    if change {
        let p = text(&body["newPassword"]);
        if p == pass || p != text(&body["confirmPassword"]) || p.chars().count() < 8 || p.len() > 72
        {
            return reject(
                400,
                "Kiểm tra mật khẩu mới và xác nhận (8 ký tự, tối đa 72 byte).",
            );
        }
        let valid:bool=sqlx::query_scalar(r#"SELECT EXISTS(SELECT FROM "AdminSession" WHERE id=$1 AND "adminUserId"=$2 AND "expiresAt">NOW())"#).bind(&s.context("session")?.sid).bind(&user).fetch_one(&mut *tx).await?;
        if !valid {
            return reject(401, "Phiên đã hết hạn.");
        }
        sqlx::query(r#"UPDATE "AdminUser" SET "passwordHash"=$1,"updatedAt"=NOW() WHERE id=$2"#)
            .bind(hash(p).await?)
            .bind(&user)
            .execute(&mut *tx)
            .await?;
        sqlx::query(r#"DELETE FROM "AdminSession" WHERE "adminUserId"=$1"#)
            .bind(&user)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query(r#"UPDATE "AdminUser" SET "lastLoginAt"=NOW(),"updatedAt"=NOW() WHERE id=$1"#)
            .bind(&user)
            .execute(&mut *tx)
            .await?;
    }
    let sid = uid();
    let hours = setting("ADMIN_SESSION_TTL_HOURS")
        .parse::<i32>()
        .ok()
        .filter(|n| *n > 0 && *n <= 87600)
        .unwrap_or(168);
    sqlx::query(r#"INSERT INTO "AdminSession"(id,"adminUserId","expiresAt","lastSeenAt") VALUES($1,$2,NOW()+make_interval(hours=>$3),NOW())"#).bind(&sid).bind(user).bind(hours).execute(&mut *tx).await?;
    tx.commit().await?;
    app.auth.attempts.lock().await.remove(&key);
    Ok((
        200,
        if change {
            ok()
        } else {
            json!({"username":name})
        },
        cookie(&signed(&app.secret, &sid), hours * 3600),
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_cookie() {
        let v = signed("test", "123");
        assert_eq!(verify("test", &v).as_deref(), Some("123"));
        assert!(verify("other", &v).is_none());
        assert!(verify("test", &v.replace("123.", "124.")).is_none());
    }
}
