SELECT json_build_object('days', $1::int,
'totals', (SELECT row_to_json(t) FROM (SELECT (SELECT count(*) FROM "TrackHistory" WHERE "startedAt" > CURRENT_TIMESTAMP - make_interval(days => $1) AND ($2='' OR "guildId"=$2)) AS tracks,
		(SELECT COALESCE(sum("playedMs"),0) FROM "TrackHistory" WHERE "startedAt" > CURRENT_TIMESTAMP - make_interval(days => $1) AND ($2='' OR "guildId"=$2)) AS "playedMs",
		(SELECT count(DISTINCT "requestedById") FROM "TrackHistory" WHERE "startedAt" > CURRENT_TIMESTAMP - make_interval(days => $1) AND ($2='' OR "guildId"=$2)) AS listeners,
		(SELECT count(*) FROM "CommandUsage" WHERE "createdAt" > CURRENT_TIMESTAMP - make_interval(days => $1) AND ($2='' OR "guildId"=$2)) AS commands,
		(SELECT count(*) FROM "CommandUsage" WHERE "createdAt" > CURRENT_TIMESTAMP - make_interval(days => $1) AND ($2='' OR "guildId"=$2) AND NOT success) AS "failedCommands") t),
'topTracks', (SELECT COALESCE(json_agg(q.row_to_json),'[]') FROM (SELECT row_to_json(t) FROM (SELECT title, max(author) AS author, max(uri) AS uri, count(*) AS count FROM "TrackHistory" WHERE "startedAt" > CURRENT_TIMESTAMP - make_interval(days => $1) AND ($2='' OR "guildId"=$2) GROUP BY title ORDER BY count DESC, title LIMIT 10) t) q),
'topRequesters', (SELECT COALESCE(json_agg(q.row_to_json),'[]') FROM (SELECT row_to_json(t) FROM (SELECT "requestedById" AS "userId", max(COALESCE("requestedByName","requestedById")) AS name, count(*) AS count FROM "TrackHistory" WHERE "startedAt" > CURRENT_TIMESTAMP - make_interval(days => $1) AND ($2='' OR "guildId"=$2) AND "requestedByName" IS NOT NULL GROUP BY "requestedById" ORDER BY count DESC LIMIT 10) t) q),
'topCommands', (SELECT COALESCE(json_agg(q.row_to_json),'[]') FROM (SELECT row_to_json(t) FROM (SELECT "commandName", count(*) AS count, count(*) FILTER (WHERE NOT success) AS failures FROM "CommandUsage" WHERE "createdAt" > CURRENT_TIMESTAMP - make_interval(days => $1) AND ($2='' OR "guildId"=$2) GROUP BY "commandName" ORDER BY count DESC, "commandName" LIMIT 20) t) q),
'daily', (SELECT COALESCE(json_agg(q.row_to_json),'[]') FROM (SELECT row_to_json(t) FROM (SELECT d::date::text AS day,
			(SELECT count(*) FROM "TrackHistory" h WHERE ($2='' OR h."guildId"=$2) AND (h."startedAt" AT TIME ZONE 'Asia/Ho_Chi_Minh')::date = d::date) AS tracks,
			(SELECT count(*) FROM "CommandUsage" c WHERE ($2='' OR c."guildId"=$2) AND (c."createdAt" AT TIME ZONE 'Asia/Ho_Chi_Minh')::date = d::date) AS commands
			FROM generate_series((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Ho_Chi_Minh')::date - ($1 - 1), (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Ho_Chi_Minh')::date, interval '1 day') d ORDER BY d) t) q)
)
