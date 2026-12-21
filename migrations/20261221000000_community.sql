ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "welcomeChannelId" TEXT;
ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "welcomeText" TEXT NOT NULL DEFAULT 'Chào mừng {user} đến với {server}!';
ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "mirrorDetailedLogs" BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "logReactions" BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "voiceLobbyId" TEXT;
ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "counterEnabled" BOOLEAN NOT NULL DEFAULT false;

CREATE TABLE IF NOT EXISTS "CommunityPlayer" (
  "guildId" TEXT NOT NULL, "userId" TEXT NOT NULL,
  points BIGINT NOT NULL DEFAULT 0, "lastDaily" DATE, "lastHunt" TIMESTAMPTZ,
  xp BIGINT NOT NULL DEFAULT 0, "lastXP" TIMESTAMPTZ,
  PRIMARY KEY ("guildId","userId")
);
CREATE TABLE IF NOT EXISTS "CommunityDraw" (
  id TEXT PRIMARY KEY, "guildId" TEXT NOT NULL, "channelId" TEXT NOT NULL,
  prize TEXT NOT NULL, "endsAt" TIMESTAMPTZ NOT NULL, "messageId" TEXT,
  "winnerId" TEXT, "drawnAt" TIMESTAMPTZ, "publishedAt" TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS "CommunityDraw_pending" ON "CommunityDraw" ("endsAt") WHERE "publishedAt" IS NULL;
CREATE TABLE IF NOT EXISTS "CommunityEntry" (
  "drawId" TEXT REFERENCES "CommunityDraw"(id) ON DELETE CASCADE,
  "userId" TEXT NOT NULL, PRIMARY KEY ("drawId","userId")
);
CREATE TABLE IF NOT EXISTS "CommunityVoice" (
  "channelId" TEXT PRIMARY KEY, "guildId" TEXT NOT NULL, "ownerId" TEXT NOT NULL,
  "createdAt" TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
