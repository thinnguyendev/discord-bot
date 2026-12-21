use super::*;
use rand::Rng;

// Opt-in only: never migrate the DATABASE_URL of a running Discord bot.
#[tokio::test]
#[ignore = "requires a dedicated discord_rust_test database on localhost"]
async fn migration_and_workflows() -> Result<()> {
    let url = env::var("TEST_DATABASE_URL")?;
    let parsed = reqwest::Url::parse(&url)?;
    ensure!(
        parsed.host_str() == Some("127.0.0.1")
            && parsed.path() == "/discord_rust_test"
            && parsed.query().is_none()
    );
    let db = PgPool::connect(&url).await?;
    migrate(&db).await?;
    migrate(&db).await?;
    let a = server(db, "web".into(), uid())?;
    let s = auth::Session {
        sid: uid(),
        id: uid(),
        name: "fixture".into(),
    };
    let params = HashMap::new();
    let mut system = a.system().await?;
    system["idleNightText"] = json!("night-test");
    system["logRetentionDays"] = json!(84);
    api::dispatch(&a, "PUT", "settings", &s, &params, &system).await?;
    let read = a.system().await?;
    assert_eq!(read["idleNightText"], "night-test");
    assert_eq!(read["logRetentionDays"], 84);
    let g = rand::thread_rng()
        .gen_range(100000000000000000u64..999999999999999999)
        .to_string();
    let u = "200000000000000000";
    let c = "300000000000000000";
    events::dispatch(
        &a,
        "GUILD_CREATE",
        &json!({"id":g,"name":"test","channels":[{"id":c,"name":"voice"}]}),
    )
    .await?;
    let cfg = a.guild(&g).await?;
    let audit = json!({"id":"1400000000000000000","guild_id":g,"action_type":11,"user_id":u,"target_id":c,"changes":[{"key":"name","old_value":"room","new_value":"studio"}]});
    for _ in 0..2 {
        events::dispatch(&a, "GUILD_AUDIT_LOG_ENTRY_CREATE", &audit).await?;
    }
    let filters = HashMap::from([("guildId".into(), g.clone()), ("q".into(), "studio".into())]);
    let results = api::dispatch(&a, "GET", "logs", &s, &filters, &V::Null).await?;
    assert_eq!(results["total"], 1);
    assert_eq!(results["items"][0]["userId"], u);
    let path = format!("guilds/{g}");
    let mut update = json!({"botEnabled":true,"musicVolume":50,"mirrorDetailedLogs":true,"logRoutes":{"voice":"off"}});
    api::dispatch(&a, "PUT", &path, &s, &params, &update).await?;
    assert_eq!(a.guild(&g).await?["logRoutes"]["voice"], "off");
    update["logRoutes"]["unknown"] = json!("off");
    assert!(
        api::dispatch(&a, "PUT", &path, &s, &params, &update)
            .await
            .is_err()
    );
    let mut exact = HashMap::from([
        ("guildId".into(), g.clone()),
        ("userId".into(), u.into()),
        ("channelId".into(), c.into()),
        ("targetId".into(), c.into()),
    ]);
    sqlx::query(r#"UPDATE "LogRecord" SET "createdAt"='2026-12-20 17:00:00' WHERE "guildId"=$1"#)
        .bind(&g)
        .execute(&a.db)
        .await?;
    for (day, n) in [("2026-12-20", 0), ("2026-12-21", 1)] {
        exact.insert("from".into(), day.into());
        exact.insert("to".into(), day.into());
        assert_eq!(
            api::dispatch(&a, "GET", "logs", &s, &exact, &V::Null).await?["total"],
            n
        );
    }
    exact.insert("userId".into(), c.into());
    assert_eq!(
        api::dispatch(&a, "GET", "logs", &s, &exact, &V::Null).await?["total"],
        0
    );
    let mut msg = json!({"id":"400000000000000000","guild_id":g,"channel_id":c,"author":{"id":u},"content":"not stored"});
    for _ in 0..2 {
        events::dispatch(&a, "MESSAGE_CREATE", &msg).await?;
    }
    msg["author"] = V::Null;
    events::dispatch(&a, "MESSAGE_DELETE", &msg).await?;
    let filters = HashMap::from([
        ("guildId".into(), g.clone()),
        ("action".into(), "MESSAGE_DELETE".into()),
    ]);
    let logs = api::dispatch(&a, "GET", "logs", &s, &filters, &V::Null).await?;
    assert_eq!(logs["items"][0]["metadata"]["subject"], u);
    assert!(!logs.to_string().contains("not stored"));
    let mut interaction = json!({"guild_id":g,"channel_id":c,"member":{"user":{"id":u}}});
    let (r1, r2) = tokio::join!(
        community::command(&a, &interaction, &cfg, "daily", &V::Null),
        community::command(&a, &interaction, &cfg, "daily", &V::Null)
    );
    r1?;
    r2?;
    let (points, xp): (i64, i64) = sqlx::query_as(
        r#"SELECT points,xp FROM "CommunityPlayer" WHERE "guildId"=$1 AND "userId"=$2"#,
    )
    .bind(&g)
    .bind(u)
    .fetch_one(&a.db)
    .await?;
    assert_eq!((points, xp), (100, 10));
    let draw = uid();
    sqlx::query(r#"INSERT INTO "CommunityDraw"(id,"guildId","channelId","messageId",prize,"endsAt") VALUES($1,$2,$3,'post','gift',NOW()+interval '2 minutes')"#).bind(&draw).bind(&g).bind(c).execute(&a.db).await?;
    interaction["message"] = json!({"id":"post"});
    interaction["data"] = json!({"custom_id":format!("draw:{draw}")});
    for _ in 0..2 {
        community::command(&a, &interaction, &cfg, "giveaway", &V::Null).await?;
    }
    let n: i64 = sqlx::query_scalar(r#"SELECT count(*) FROM "CommunityEntry" WHERE "drawId"=$1"#)
        .bind(&draw)
        .fetch_one(&a.db)
        .await?;
    assert_eq!(n, 1);
    sqlx::query(r#"UPDATE "CommunityDraw" SET "endsAt"=NOW() WHERE id=$1"#)
        .bind(&draw)
        .execute(&a.db)
        .await?;
    community::finish_draws(&a).await?;
    let winner: String =
        sqlx::query_scalar(r#"SELECT "winnerId" FROM "CommunityDraw" WHERE id=$1"#)
            .bind(&draw)
            .fetch_one(&a.db)
            .await?;
    assert_eq!(winner, u);
    let stats = api::dispatch(&a, "GET", "stats", &s, &params, &V::Null).await?;
    assert_eq!(array(&stats["daily"]).len(), 7);
    music::test_playback(a.db.clone(), &g, u, c).await?;
    Ok(())
}
