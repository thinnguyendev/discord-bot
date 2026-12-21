use super::*;
use chrono::{Datelike, Timelike};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Schedule {
    name: String,
    guild_id: String,
    channel_id: String,
    message: String,
    frequency: String,
    days_of_week: Option<String>,
    hour: Option<u32>,
    minute: Option<u32>,
    run_at: Option<DateTime<Utc>>,
    enabled: bool,
}
impl Schedule {
    fn next(&self, now: DateTime<Utc>) -> Result<DateTime<Utc>> {
        if self.frequency == "ONCE" {
            return self.run_at.filter(|t| *t > now).context("runAt");
        }
        ensure!(matches!(self.frequency.as_str(), "DAILY" | "WEEKLY"));
        let days = self
            .days_of_week
            .as_deref()
            .unwrap_or("")
            .split([',', ' '])
            .filter(|s| !s.is_empty())
            .map(str::parse::<u32>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        ensure!(days.iter().all(|d| *d < 7));
        let offset = chrono::Duration::hours(7);
        for day in 0..=7 {
            let date = (now + offset + chrono::Duration::days(day)).date_naive();
            if self.frequency == "DAILY" || days.contains(&date.weekday().num_days_from_sunday()) {
                let time = date
                    .and_hms_opt(
                        self.hour.context("hour")?,
                        self.minute.context("minute")?,
                        0,
                    )
                    .context("time")?
                    .and_utc()
                    - offset;
                if time > now {
                    return Ok(time);
                }
            }
        }
        anyhow::bail!("days")
    }
}
pub async fn save(a: &App, key: Option<&str>, v: &V) -> Result<V> {
    let s: Schedule = serde_json::from_value(v.clone())?;
    ensure!(
        id(&s.guild_id)
            && id(&s.channel_id)
            && !s.name.trim().is_empty()
            && s.name.len() <= 160
            && !s.message.trim().is_empty()
            && s.message.chars().count() <= 2000
    );
    let next = s.next(Utc::now())?;
    if a.mode != "web" {
        a.validate_channel(&s.guild_id, &s.channel_id, false)
            .await?;
    }
    let sql = if key.is_some() {
        r#"UPDATE "ScheduledMessage" SET name=$2,"guildId"=$3,"channelId"=$4,message=$5,frequency=$6::text::"ScheduledMessageFrequency","daysOfWeek"=$7,hour=$8,minute=$9,"runAt"=$10,enabled=$11,"nextRunAt"=$12,"updatedAt"=NOW() WHERE id=$1"#
    } else {
        r#"INSERT INTO "ScheduledMessage"(id,name,"guildId","channelId",message,frequency,"daysOfWeek",hour,minute,"runAt",enabled,"nextRunAt","updatedAt") VALUES($1,$2,$3,$4,$5,$6::text::"ScheduledMessageFrequency",$7,$8,$9,$10,$11,$12,NOW())"#
    };
    let key = key.map(str::to_owned).unwrap_or_else(uid);
    let saved = sqlx::query(sql)
        .bind(&key)
        .bind(s.name)
        .bind(s.guild_id)
        .bind(s.channel_id)
        .bind(s.message)
        .bind(s.frequency)
        .bind(s.days_of_week)
        .bind(s.hour.map(|n| n as i32))
        .bind(s.minute.map(|n| n as i32))
        .bind(s.run_at.map(|t| t.naive_utc()))
        .bind(s.enabled)
        .bind(s.enabled.then_some(next.naive_utc()))
        .execute(&a.db)
        .await?;
    ensure!(saved.rows_affected() == 1);
    Ok(json!({"id":key}))
}
async fn send_due(a: &App) -> Result<()> {
    for _ in 0..20 {
        let mut tx = a.db.begin().await?;
        let row:Option<V>=sqlx::query_scalar(r#"SELECT to_jsonb(s)||jsonb_build_object('runAt',"runAt" AT TIME ZONE 'UTC') FROM "ScheduledMessage" s JOIN "GuildConfig" g USING ("guildId") WHERE enabled AND "botEnabled" AND "nextRunAt"<=NOW() ORDER BY "nextRunAt" LIMIT 1 FOR UPDATE OF s SKIP LOCKED"#).fetch_optional(&mut *tx).await?;
        let Some(v) = row else { break };
        let s: Schedule = serde_json::from_value(v.clone())?;
        let sent = a
            .post(&s.channel_id, json!({"content":s.message}))
            .await
            .is_ok();
        let next = if !sent {
            Some(Utc::now() + chrono::Duration::minutes(5))
        } else if s.frequency == "ONCE" {
            None
        } else {
            Some(s.next(Utc::now())?)
        };
        sqlx::query(r#"UPDATE "ScheduledMessage" SET enabled=$2,"nextRunAt"=$3,"lastSentAt"=CASE WHEN $4 THEN NOW() ELSE "lastSentAt" END WHERE id=$1"#).bind(text(&v["id"])).bind(next.is_some()).bind(next.map(|t|t.naive_utc())).bind(sent).execute(&mut *tx).await?;
        tx.commit().await?;
        if !sent {
            a.log("warn", "Gửi lịch thất bại, thử lại sau 5 phút").await;
        }
    }
    Ok(())
}
async fn maintain(a: &App) -> Result<()> {
    let days = a.system().await?["logRetentionDays"]
        .as_i64()
        .context("retention")? as i32;
    sqlx::query(r#"DELETE FROM "AdminSession" WHERE "expiresAt"<NOW()"#)
        .execute(&a.db)
        .await?;
    if days <= 0 {
        return Ok(());
    }
    for (table, col) in [
        ("TrackHistory", "startedAt"),
        ("LogRecord", "createdAt"),
        ("CommandUsage", "createdAt"),
        ("AdminAuditLog", "createdAt"),
        ("CommunityDraw", "publishedAt"),
    ] {
        let sql = format!(
            r#"DELETE FROM "{table}" WHERE id IN (SELECT id FROM "{table}" WHERE "{col}"<NOW()-make_interval(days=>$1) LIMIT 5000)"#
        );
        for _ in 0..200 {
            if sqlx::query(&sql)
                .bind(if table == "AdminAuditLog" {
                    days.max(180)
                } else {
                    days
                })
                .execute(&a.db)
                .await?
                .rows_affected()
                < 5000
            {
                break;
            }
        }
    }
    Ok(())
}
async fn presence(a: &App) -> Result<()> {
    let config = a.system().await?;
    let key = match (Utc::now().hour() + 7) % 24 {
        5..=10 => "idleMorningText",
        11..=16 => "idleNoonText",
        17..=21 => "idleEveningText",
        _ => "idleNightText",
    };
    let playing = a.music.title().await;
    let title = playing.as_deref().unwrap_or(text(&config[key]));
    a.bot.send(json!({"op":3,"d":{"since":null,"activities":[{"name":cut(title,120),"type":2}],"status":"online","afk":false}}))
}
pub async fn run(a: App) {
    let mut tick = tokio::time::interval(Duration::from_secs(15));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut i = 0_u64;
    loop {
        tick.tick().await;
        i += 1;
        if i % 5760 == 4 && maintain(&a).await.is_err() {
            a.log("warn", "Không thể dọn nhật ký").await;
        }
        if !a.bot.ready() {
            continue;
        }
        if send_due(&a).await.is_err() {
            a.log("warn", "Lỗi kiểm tra lịch gửi").await;
        }
        if community::finish_draws(&a).await.is_err() {
            a.log("warn", "Lỗi xử lý bốc thăm").await;
        }
        if community::clean_rooms(&a).await.is_err() {
            a.log("warn", "Không thể kiểm tra phòng thoại tạm").await;
        }
        if i.is_multiple_of(2) {
            let _ = presence(&a).await;
        }
        if i % 40 == 2
            && let Ok(guilds) = sqlx::query_scalar::<_, String>(
                r#"SELECT "guildId" FROM "GuildConfig" WHERE "botEnabled" AND "counterEnabled""#,
            )
            .fetch_all(&a.db)
            .await
        {
            for g in guilds {
                if community::counters(&a, &g).await.is_err() {
                    a.log("warn", "Không cập nhật được kênh đếm").await;
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weekly_vietnam_rollover() {
        let s:Schedule=serde_json::from_value(json!({"name":"test","guildId":"g","channelId":"c","message":"m","enabled":true,"frequency":"WEEKLY","daysOfWeek":"1","hour":0,"minute":15})).unwrap();
        let t = "2026-11-01T17:15:00Z".parse().unwrap();
        assert_eq!(s.next(t).unwrap(), t + chrono::Duration::days(7));
    }
}
