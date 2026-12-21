export interface Guild {
  guildId: string;
  guildName: string;
  botEnabled: boolean;
  logChannelId: string | null;
  welcomeChannelId?: string | null;
  voiceLobbyId?: string | null;
  welcomeText?: string;
  logReactions?: boolean;
  mirrorDetailedLogs?: boolean;
  logRoutes?: Record<string, string>;
  counterEnabled?: boolean;
  musicVolume: number;
  logCount: number;
  emptyLeaveSeconds: number;
  maxQueueLength: number;
  playlistLimit: number;
  announceNowPlaying: boolean;
  musicChannelId: string | null;
}
export interface Track {
  encoded: string;
  id?: string;
  requestedBy?: string;
  requestedByName?: string;
  info: {
    title: string;
    author: string;
    length: number;
    artworkUrl: string;
    identifier: string;
    uri?: string;
    isStream?: boolean;
    isSeekable?: boolean;
    sourceName?: string;
  };
}
export type LoopMode = 'off' | 'track' | 'queue';
export interface Player {
  guildId: string;
  guildName?: string;
  voiceChannelId: string;
  voiceChannelName?: string;
  lastChannelId?: string;
  currentTrack: Track | null;
  queue?: Track[];
  queueLength: number;
  queueDurationMs?: number;
  paused: boolean;
  halted?: boolean;
  volume: number;
  positionMs: number;
  connected: boolean;
  inVoice?: boolean;
  loop?: LoopMode;
}
export interface MusicPlayers {
  players: Player[];
  connected: boolean;
}
export interface HistoryItem {
  id: string;
  guildId: string;
  guildName: string;
  title: string;
  author: string;
  uri: string;
  lengthMs: number;
  requestedById: string | null;
  requestedByName: string | null;
  startedAt: string;
  endedAt: string | null;
  endReason: string | null;
  playedMs: number | null;
}
export interface Paged<T> {
  items: T[];
  total: number;
  page: number;
}
export interface Stats {
  days: number;
  totals: {
    tracks?: number;
    playedMs?: number;
    listeners?: number;
    commands?: number;
    failedCommands?: number;
  };
  topTracks: { title: string; author: string; uri: string; count: number }[];
  topRequesters: { userId: string | null; name: string; count: number }[];
  topCommands: { commandName: string; count: number; failures: number }[];
  daily: { day: string; tracks: number; commands: number }[];
}
export interface Status {
  runtime: string;
  uptimeSeconds: number;
  memoryMB: number;
  goroutines: number;
  guildCount: number;
  logCount: number;
  scheduleCount: number;
  startedAt: string;
  bot: {
    ready: boolean;
    enabled: boolean;
    currentUserTag?: string;
    pingMs?: number;
    guildCount?: number;
  };
  music: {
    connected: boolean;
    nodeVersion?: string;
    sources: string[];
    plugins: string[];
    lastError?: string;
    sessions: Player[];
    queuedTracks: number;
    activeTracks: number;
  };
}
export interface SystemConfig {
  ownerDiscordIds: string;
  queuePageSize: number;
  idleMorningText: string;
  idleNoonText: string;
  idleEveningText: string;
  idleNightText: string;
  logRetentionDays: number;
}
export interface Schedule {
  id?: string;
  name: string;
  guildId: string;
  channelId: string;
  message: string;
  frequency: 'DAILY' | 'WEEKLY' | 'ONCE';
  daysOfWeek: string | null;
  hour: number | null;
  minute: number | null;
  runAt: string | null;
  enabled: boolean;
  nextRunAt?: string | null;
  lastSentAt?: string | null;
}
export interface Settings {
  system: SystemConfig;
  policies: { commandName: string; accessLevel: string }[];
  schedules: Schedule[];
  commands: string[];
}
export interface Channel {
  id: string;
  name: string;
  type: number;
}
export interface Log {
  channelId?: string;
  userId?: string;
  targetId?: string;
  metadata?: {
    changes?: { field: string; before: string; after: string }[];
    reason?: string;
    auditId?: string;
    subject?: string;
    from?: string;
    to?: string;
    [key: string]: unknown;
  };
  id: string;
  createdAt: string;
  level?: string;
  action?: string;
  message: string;
  guildName?: string;
  username?: string;
  method?: string;
  path?: string;
  status?: number;
  ip?: string;
  detail?: string;
}
export interface Logs {
  actions?: string[];
  items: Log[];
  total: number;
  page: number;
}
export class ApiError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message);
  }
}
export async function api<T>(path: string, init: RequestInit = {}): Promise<T> {
  const response = await fetch('/api' + path, {
    credentials: 'same-origin',
    ...init,
    headers: { 'Content-Type': 'application/json', ...init.headers },
  });
  let data: unknown;
  try {
    data = await response.json();
  } catch {
    throw new ApiError('Phản hồi máy chủ không hợp lệ.', response.status);
  }
  if (!response.ok) {
    if (response.status === 401 && path !== '/login')
      window.dispatchEvent(new Event('session-expired'));
    throw new ApiError(
      typeof data === 'object' && data !== null && 'error' in data
        ? String(data.error)
        : `Lỗi HTTP ${response.status}`,
      response.status,
    );
  }
  return data as T;
}
export const save = <T = unknown>(path: string, data: unknown, method = 'PUT') =>
  api<T>(path, { method, body: JSON.stringify(data) });
export function changed() {
  window.dispatchEvent(new Event('data-changed'));
}
export const errorMessage = (error: unknown) =>
  error instanceof Error ? error.message : 'Không thể hoàn tất yêu cầu.';
