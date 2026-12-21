use super::*;
use api::{Public, number};
use rand::Rng;

pub fn handles(name: &str) -> bool {
    discord::permission(name) != 0
        || matches!(
            name,
            "members" | "rank" | "top" | "daily" | "hunt" | "coin" | "roll" | "rps"
        )
}
async fn community_counts(a: &App, g: &str) -> Result<[usize; 5]> {
    let mut after = "0".to_owned();
    let (mut total, mut bots) = (0, 0);
    loop {
        let page = a
            .discord(
                "GET",
                &format!("/guilds/{g}/members?limit=1000&after={after}"),
                None,
            )
            .await?;
        let list = page.as_array().context("members")?;
        total += list.len();
        bots += list.iter().filter(|x| x["user"]["bot"] == true).count();
        if list.len() < 1000 {
            break;
        }
        let next = text(&list[999]["user"]["id"]);
        ensure!(id(next) && after != next);
        after = next.into();
    }
    let channels = a
        .discord("GET", &format!("/guilds/{g}/channels"), None)
        .await?;
    let roles = a
        .discord("GET", &format!("/guilds/{g}/roles"), None)
        .await?;
    Ok([
        total,
        total - bots,
        bots,
        array(&channels).len(),
        array(&roles).len(),
    ])
}
pub async fn counters(a: &App, g: &str) -> Result<()> {
    let counts = community_counts(a, g).await?;
    let ch = a
        .discord("GET", &format!("/guilds/{g}/channels"), None)
        .await?;
    for c in array(&ch).iter().filter(|c| c["type"] == 2) {
        let name = text(&c["name"]);
        for (prefix, count) in ["Member", "User", "Bot", "Channel", "Role"]
            .iter()
            .zip(counts)
        {
            let label = format!("{prefix} Count: ");
            if let Some(n) = name.strip_prefix(&label)
                && n.parse::<usize>().is_ok_and(|old| old != count)
            {
                a.discord(
                    "PATCH",
                    &format!("/channels/{}", text(&c["id"])),
                    Some(json!({"name":format!("{label}{count}")})),
                )
                .await?;
            }
        }
    }
    Ok(())
}
pub async fn open_room(a: &App, d: &V) -> Result<()> {
    let _lock = a.bot.rooms.lock().await;
    let (g, c, u) = (
        text(&d["guild_id"]),
        text(&d["channel_id"]),
        text(&d["user_id"]),
    );
    if a.bot.channel(g, u).await != c || a.guild(g).await?["voiceLobbyId"] != c {
        return Ok(());
    }
    let lobby = a.validate_channel(g, c, true).await?;
    let name = cut(text(&d["member"]["user"]["username"]), 60);
    let new=a.discord("POST",&format!("/guilds/{g}/channels"),Some(json!({"name":format!("Voice · {name}"),"type":2,"parent_id":lobby["parent_id"],"permission_overwrites":lobby["permission_overwrites"]}))).await?;
    let room = text(&new["id"]);
    ensure!(id(room));
    sqlx::query(
        r#"INSERT INTO "CommunityVoice" ("channelId","guildId","ownerId") VALUES ($1,$2,$3)"#,
    )
    .bind(room)
    .bind(g)
    .bind(u)
    .execute(&a.db)
    .await?;
    if a.bot.channel(g, u).await == c {
        a.discord(
            "PATCH",
            &format!("/guilds/{g}/members/{u}"),
            Some(json!({"channel_id":room})),
        )
        .await?;
    }
    Ok(())
}
pub async fn clean_rooms(a: &App) -> Result<()> {
    let rows:Vec<(String,String)>=sqlx::query_as(r#"SELECT "guildId","channelId" FROM "CommunityVoice" WHERE "createdAt"<NOW()-interval '1 minute'"#).fetch_all(&a.db).await?;
    for (g, c) in rows {
        if !a.bot.ready()
            || !a.bot.guilds.read().await.contains_key(&g)
            || a.guild(&g).await.is_err()
        {
            continue;
        }
        let _guard = a.bot.rooms.lock().await;
        let ch = a.validate_channel(&g, &c, true).await?;
        if ch["type"] != 2
            || !text(&ch["name"]).starts_with("Voice · ")
            || a.bot
                .voices
                .read()
                .await
                .values()
                .any(|v| v["channel_id"] == c)
        {
            continue;
        }
        a.discord("DELETE", &format!("/channels/{c}"), None).await?;
        sqlx::query(r#"DELETE FROM "CommunityVoice" WHERE "channelId"=$1"#)
            .bind(c)
            .execute(&a.db)
            .await?;
    }
    Ok(())
}
fn rank(roles: &V, member: &V, g: &str) -> Result<(i64, bool)> {
    let mut pos = 0;
    let mut admin = false;
    for rid in array(&member["roles"])
        .iter()
        .filter_map(V::as_str)
        .chain([g])
    {
        let r = array(roles)
            .iter()
            .find(|r| r["id"] == rid)
            .context("role")?;
        pos = pos.max(r["position"].as_i64().context("position")?);
        admin |= text(&r["permissions"]).parse::<u64>()? & 8 != 0;
    }
    Ok((pos, admin))
}
async fn moderate(a: &App, d: &V, name: &str, o: &V) -> Result<String> {
    let g = text(&d["guild_id"]);
    let actor = text(&d["member"]["user"]["id"]);
    let target = text(&o["user"]);
    let reason = text(&o["reason"]).trim();
    ensure!(
        id(target)
            && actor != target
            && target != a.bot_id
            && !reason.is_empty()
            && reason.chars().count() <= 400
    );
    let guild = a.discord("GET", &format!("/guilds/{g}"), None).await?;
    let user = a
        .discord("GET", &format!("/guilds/{g}/members/{target}"), None)
        .await?;
    let me = a
        .discord("GET", &format!("/guilds/{g}/members/{}", a.bot_id), None)
        .await?;
    let roles = &guild["roles"];
    let (level, admin) = rank(roles, &user, g)?;
    ensure!(
        guild["owner_id"] != target
            && !admin
            && (guild["owner_id"] == actor || rank(roles, &d["member"], g)?.0 > level)
            && rank(roles, &me, g)?.0 > level,
        Public("Không thể xử lý chủ máy chủ, quản trị viên hoặc vai trò ngang/cao hơn.")
    );
    let path = format!("/guilds/{g}/members/{target}");
    match name {
        "warn" => {}
        "kick" => {
            a.discord("DELETE", &path, None).await?;
        }
        "ban" => {
            a.discord(
                "PUT",
                &format!("/guilds/{g}/bans/{target}"),
                Some(json!({"delete_message_seconds":0})),
            )
            .await?;
        }
        "timeout" | "untimeout" => {
            let until = if name == "timeout" {
                Some(Utc::now() + chrono::Duration::minutes(number(o, "minutes", 1, 40320)? as i64))
            } else {
                None
            };
            a.discord(
                "PATCH",
                &path,
                Some(json!({"communication_disabled_until":until})),
            )
            .await?;
        }
        _ => anyhow::bail!("action"),
    }
    Ok(format!("Đã thực hiện /{name} với <@{target}>."))
}
async fn draw(a: &App, d: &V, o: &V) -> Result<String> {
    let (g, c, u) = (
        text(&d["guild_id"]),
        text(&d["channel_id"]),
        text(&d["member"]["user"]["id"]),
    );
    if let Some(key) = text(&d["data"]["custom_id"]).strip_prefix("draw:") {
        let inserted=sqlx::query(r#"INSERT INTO "CommunityEntry"("drawId","userId") SELECT id,$2 FROM "CommunityDraw" WHERE id=$1 AND "guildId"=$3 AND "channelId"=$4 AND "messageId"=$5 AND "endsAt">NOW() AND "drawnAt" IS NULL FOR UPDATE ON CONFLICT DO NOTHING"#)
            .bind(key).bind(u).bind(g).bind(c).bind(text(&d["message"]["id"])).execute(&a.db).await?;
        return Ok(if inserted.rows_affected() > 0 {
            "Đã ghi nhận lượt tham gia."
        } else {
            "Bạn đã tham gia hoặc sự kiện đã đóng."
        }
        .into());
    }
    let prize = text(&o["prize"]).trim();
    ensure!(!prize.is_empty() && prize.chars().count() <= 180);
    let end = Utc::now() + chrono::Duration::minutes(number(o, "minutes", 1, 40320)? as i64);
    let key = uid();
    let msg=a.post(c,json!({"content":format!("🎁 **{prize}** · Kết thúc <t:{}:R>",end.timestamp()),"components":[{"type":1,"components":[{"type":2,"style":1,"label":"Tham gia","custom_id":format!("draw:{key}")}]}]})).await?;
    sqlx::query(r#"INSERT INTO "CommunityDraw"(id,"guildId","channelId","messageId",prize,"endsAt") VALUES($1,$2,$3,$4,$5,$6)"#).bind(key).bind(g).bind(c).bind(text(&msg["id"])).bind(prize).bind(end).execute(&a.db).await?;
    Ok("Đã mở bốc thăm.".into())
}
pub async fn finish_draws(a: &App) -> Result<()> {
    let draws:Vec<V>=sqlx::query_scalar(r#"SELECT to_jsonb(d) FROM "CommunityDraw" d JOIN "GuildConfig" g USING ("guildId") WHERE g."botEnabled" AND "endsAt"<=NOW() AND "publishedAt" IS NULL ORDER BY "endsAt" LIMIT 20"#).fetch_all(&a.db).await?;
    for d in draws {
        let key = text(&d["id"]);
        if d["drawnAt"].is_null() {
            let mut tx = a.db.begin().await?;
            let Some(_)=sqlx::query(r#"SELECT id FROM "CommunityDraw" WHERE id=$1 AND "drawnAt" IS NULL FOR UPDATE SKIP LOCKED"#).bind(key).fetch_optional(&mut *tx).await? else{continue};
            let entries: Vec<String> =
                sqlx::query_scalar(r#"SELECT "userId" FROM "CommunityEntry" WHERE "drawId"=$1"#)
                    .bind(key)
                    .fetch_all(&mut *tx)
                    .await?;
            let winner = if entries.is_empty() {
                None
            } else {
                Some(&entries[rand::thread_rng().gen_range(0..entries.len())])
            };
            sqlx::query(r#"UPDATE "CommunityDraw" SET "drawnAt"=NOW(),"winnerId"=$2 WHERE id=$1"#)
                .bind(key)
                .bind(winner)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
        }
        let winner: Option<String> =
            sqlx::query_scalar(r#"SELECT "winnerId" FROM "CommunityDraw" WHERE id=$1"#)
                .bind(key)
                .fetch_one(&a.db)
                .await?;
        let result = winner.map_or_else(
            || "Không có người tham gia".into(),
            |s| format!("Người thắng: <@{s}>"),
        );
        let path = format!(
            "/channels/{}/messages/{}",
            text(&d["channelId"]),
            text(&d["messageId"])
        );
        let msg = json!({"content":format!("🎁 **{}** · {result}",text(&d["prize"])),"components":[],"allowed_mentions":{"parse":[]}});
        if a.discord("PATCH", &path, Some(msg)).await.is_ok() {
            sqlx::query(r#"UPDATE "CommunityDraw" SET "publishedAt"=NOW() WHERE id=$1"#)
                .bind(key)
                .execute(&a.db)
                .await?;
        } else {
            a.log("warn", "Không thể công bố kết quả bốc thăm").await;
        }
    }
    Ok(())
}
pub async fn command(a: &App, d: &V, cfg: &V, name: &str, o: &V) -> Result<V> {
    let (g, c, u) = (
        text(&d["guild_id"]),
        text(&d["channel_id"]),
        text(&d["member"]["user"]["id"]),
    );
    let result = match name {
        "warn" | "kick" | "ban" | "timeout" | "untimeout" => moderate(a, d, name, o).await?,
        "warnings" => {
            let list:Vec<String>=sqlx::query_scalar(r#"SELECT to_char("createdAt",'YYYY-MM-DD')||' · '||(metadata->>'reason') FROM "LogRecord" WHERE "guildId"=$1 AND "targetId"=$2 AND action='MOD_WARN' ORDER BY "createdAt" DESC LIMIT 8"#).bind(g).bind(text(&o["user"])).fetch_all(&a.db).await?;
            if list.is_empty() {
                "Chưa có cảnh cáo trong thời gian lưu log.".into()
            } else {
                list.join("\n")
            }
        }
        "unban" => {
            let target = text(&o["userid"]);
            ensure!(id(target) && !text(&o["reason"]).trim().is_empty());
            a.discord("DELETE", &format!("/guilds/{g}/bans/{target}"), None)
                .await?;
            format!("Đã gỡ cấm {target}.")
        }
        "slowmode" => {
            let seconds = number(o, "seconds", 0, 21600)?;
            a.validate_channel(g, c, false).await?;
            a.discord(
                "PATCH",
                &format!("/channels/{c}"),
                Some(json!({"rate_limit_per_user":seconds})),
            )
            .await?;
            format!("Chế độ chậm: {seconds}s.")
        }
        "announce" => {
            let msg = text(&o["message"]).trim();
            ensure!(!msg.is_empty() && msg.chars().count() <= 1900);
            a.post(c, json!({"content":msg})).await?;
            "Đã gửi thông báo.".into()
        }
        "poll" => {
            let question = text(&o["question"]);
            let answers = text(&o["answers"])
                .split('|')
                .map(str::trim)
                .collect::<Vec<_>>();
            ensure!(
                (1..=300).contains(&question.chars().count())
                    && (2..=10).contains(&answers.len())
                    && answers
                        .iter()
                        .all(|s| (1..=55).contains(&s.chars().count())),
                Public("Nhập 2–10 lựa chọn, tối đa 55 ký tự mỗi lựa chọn, cách nhau bằng |.")
            );
            let items: Vec<_> = answers
                .iter()
                .map(|v| json!({"poll_media":{"text":v}}))
                .collect();
            a.post(c,json!({"poll":{"question":{"text":question},"answers":items,"duration":o["hours"].as_u64().unwrap_or(24).clamp(1,168),"allow_multiselect":false}})).await?;
            "Đã tạo bình chọn.".into()
        }
        "giveaway" => draw(a, d, o).await?,
        "members" => {
            let [n, h, b, ch, r] = community_counts(a, g).await?;
            format!("**{n} thành viên** · {h} người · {b} bot · {ch} kênh · {r} vai trò")
        }
        "roll" => format!(
            "🎲 {}",
            rand::thread_rng().gen_range(1..=o["sides"].as_u64().unwrap_or(6).clamp(2, 1000))
        ),
        "coin" => if rand::random() {
            "Mặt sấp"
        } else {
            "Mặt ngửa"
        }
        .into(),
        "rps" => {
            let moves = ["kéo", "búa", "bao"];
            let you = moves
                .iter()
                .position(|&v| v == o["choice"])
                .context("choice")?;
            let bot = rand::thread_rng().gen_range(0..3);
            format!(
                "Bạn: {} · Bot: {} · {}",
                moves[you],
                moves[bot],
                ["Hòa", "Bạn thắng", "Bot thắng"][(you + 3 - bot) % 3]
            )
        }
        "rank" => {
            let (xp, points): (i64, i64) = sqlx::query_as(
                r#"SELECT xp,points FROM "CommunityPlayer" WHERE "guildId"=$1 AND "userId"=$2"#,
            )
            .bind(g)
            .bind(u)
            .fetch_optional(&a.db)
            .await?
            .unwrap_or_default();
            format!("Cấp {} · {xp} XP · {points} điểm", 1 + xp / 500)
        }
        "top" => {
            let list:Vec<(String,i64,i64)>=sqlx::query_as(r#"SELECT "userId",xp,points FROM "CommunityPlayer" WHERE "guildId"=$1 ORDER BY xp DESC,points DESC,"userId" LIMIT 10"#).bind(g).fetch_all(&a.db).await?;
            let mut out = "**Bảng xếp hạng máy chủ**".to_owned();
            for (i, (user, xp, points)) in list.iter().enumerate() {
                out += &format!("\n{}. <@{user}> · {xp} XP · {points} điểm", i + 1);
            }
            out
        }
        "daily" | "hunt" => {
            let (reward, label, sql) = if name == "daily" {
                (
                    100_i64,
                    "Điểm danh",
                    r#"INSERT INTO "CommunityPlayer" ("guildId","userId",points,"lastDaily") VALUES($1,$2,$3,(NOW() AT TIME ZONE 'Asia/Ho_Chi_Minh')::date) ON CONFLICT ("guildId","userId") DO UPDATE SET points="CommunityPlayer".points+$3,"lastDaily"=excluded."lastDaily" WHERE "CommunityPlayer"."lastDaily" IS DISTINCT FROM excluded."lastDaily" RETURNING points"#,
                )
            } else {
                let (n, s) = match rand::thread_rng().gen_range(0..100) {
                    0..=64 => (5, "Thỏ"),
                    65..=94 => (15, "Cáo"),
                    _ => (50, "Rồng"),
                };
                (
                    n,
                    s,
                    r#"INSERT INTO "CommunityPlayer" ("guildId","userId",points,"lastHunt") VALUES($1,$2,$3,NOW()) ON CONFLICT ("guildId","userId") DO UPDATE SET points="CommunityPlayer".points+$3,"lastHunt"=NOW() WHERE "CommunityPlayer"."lastHunt" IS NULL OR "CommunityPlayer"."lastHunt"<=NOW()-interval '60 seconds' RETURNING points"#,
                )
            };
            match sqlx::query_scalar::<_, i64>(sql)
                .bind(g)
                .bind(u)
                .bind(reward)
                .fetch_optional(&a.db)
                .await?
            {
                Some(total) => format!("{label} · +{reward} điểm · Tổng {total}"),
                None => if name == "daily" {
                    "Bạn đã nhận điểm hôm nay."
                } else {
                    "Mỗi lượt săn cách nhau 60 giây."
                }
                .into(),
            }
        }
        _ => anyhow::bail!("unknown command"),
    };
    if discord::permission(name) != 0 && name != "warnings" && d["data"]["custom_id"].is_null() {
        let e = events::Log {
            action: format!("MOD_{}", name.to_uppercase()),
            message: format!("Thực hiện /{name}"),
            user: u.into(),
            channel: c.into(),
            target: o["user"].as_str().unwrap_or(text(&o["userid"])).into(),
            meta: json!({"reason":events::safe(text(&o["reason"])),"minutes":o["minutes"],"seconds":o["seconds"]}),
        };
        events::store(a, cfg, e).await?;
    }
    Ok(json!({"content":result}))
}
