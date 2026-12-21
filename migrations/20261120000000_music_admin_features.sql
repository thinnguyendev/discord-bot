ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "emptyLeaveSeconds" INTEGER NOT NULL DEFAULT 0;
ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "maxQueueLength" INTEGER NOT NULL DEFAULT 500;
ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "playlistLimit" INTEGER NOT NULL DEFAULT 100;
ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "announceNowPlaying" BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE "GuildConfig" ADD COLUMN IF NOT EXISTS "musicChannelId" TEXT;
ALTER TABLE "SystemConfig" ADD COLUMN IF NOT EXISTS "logRetentionDays" INTEGER NOT NULL DEFAULT 90;

CREATE TABLE IF NOT EXISTS "MusicSession" (
  "guildId" TEXT PRIMARY KEY,
  "voiceChannelId" TEXT,
  "textChannelId" TEXT,
  "currentTrack" JSONB,
  "queue" JSONB NOT NULL DEFAULT '[]'::jsonb,
  "positionMs" BIGINT NOT NULL DEFAULT 0,
  "paused" BOOLEAN NOT NULL DEFAULT false,
  "volume" INTEGER NOT NULL DEFAULT 100,
  "loopMode" TEXT NOT NULL DEFAULT 'off',
  "updatedAt" TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS "TrackHistory" (
  "id" TEXT PRIMARY KEY,
  "guildId" TEXT NOT NULL,
  "title" TEXT NOT NULL,
  "author" TEXT NOT NULL DEFAULT '',
  "uri" TEXT NOT NULL DEFAULT '',
  "sourceName" TEXT NOT NULL DEFAULT '',
  "identifier" TEXT NOT NULL DEFAULT '',
  "lengthMs" BIGINT NOT NULL DEFAULT 0,
  "requestedById" TEXT,
  "requestedByName" TEXT,
  "startedAt" TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
  "endedAt" TIMESTAMPTZ,
  "endReason" TEXT,
  "playedMs" BIGINT
);
CREATE INDEX IF NOT EXISTS "TrackHistory_startedAt_idx" ON "TrackHistory"("startedAt" DESC);
CREATE INDEX IF NOT EXISTS "TrackHistory_guildId_startedAt_idx" ON "TrackHistory"("guildId", "startedAt" DESC);

CREATE TABLE IF NOT EXISTS "CommandUsage" (
  "id" TEXT PRIMARY KEY,
  "guildId" TEXT NOT NULL,
  "commandName" TEXT NOT NULL,
  "userId" TEXT NOT NULL,
  "userName" TEXT,
  "success" BOOLEAN NOT NULL,
  "createdAt" TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS "CommandUsage_createdAt_idx" ON "CommandUsage"("createdAt" DESC);
CREATE INDEX IF NOT EXISTS "CommandUsage_guildId_createdAt_idx" ON "CommandUsage"("guildId", "createdAt" DESC);

CREATE TABLE IF NOT EXISTS "AdminAuditLog" (
  "id" TEXT PRIMARY KEY,
  "adminUserId" TEXT,
  "username" TEXT NOT NULL DEFAULT '',
  "method" TEXT NOT NULL,
  "path" TEXT NOT NULL,
  "action" TEXT NOT NULL,
  "status" INTEGER NOT NULL,
  "detail" JSONB,
  "ip" TEXT,
  "createdAt" TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS "AdminAuditLog_createdAt_idx" ON "AdminAuditLog"("createdAt" DESC);
