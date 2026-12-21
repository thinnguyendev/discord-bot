import { useEffect, useState, type FormEvent } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { motion } from 'motion/react';
import './Player.scss';
import {
  Heading,
  Refresh,
  Footer,
  Panel,
  EmptyState,
  PageSkeleton,
  ErrorNotice,
  Icon,
  Badge,
  Button,
  Input,
  Select,
  Tabs,
  Modal,
  Ranking,
  trackTime,
  date,
  duration,
} from '../components/UI';
import { useStatus, Stat, DailyChart } from './Dashboard';
import { useResource } from '../services/useResource';
import {
  save,
  api,
  changed,
  errorMessage,
  type Channel,
  type Guild,
  type HistoryItem,
  type LoopMode,
  type MusicPlayers,
  type Paged,
  type Player,
  type Stats,
  type Track,
} from '../services/api';
import { useUI } from '../stores/ui';

export function Music() {
  const [params, setParams] = useSearchParams();
  const tab = ['player', 'history', 'stats', 'diagnostics'].includes(params.get('tab') || '')
    ? (params.get('tab') as string)
    : 'player';
  return (
    <>
      <Heading
        title={tab === 'stats' ? 'Thống kê' : 'Âm nhạc'}
        description="Điều khiển trình phát, hàng chờ và xem lịch sử nghe nhạc."
        action={<Refresh onClick={changed} />}
      />
      <Tabs
        value={tab}
        onChange={(v) => setParams(v === 'player' ? {} : { tab: v })}
        items={[
          { value: 'player', label: 'Trình phát' },
          { value: 'history', label: 'Lịch sử' },
          { value: 'stats', label: 'Thống kê' },
          { value: 'diagnostics', label: 'Chẩn đoán' },
        ]}
      />
      {tab === 'player' || tab === 'diagnostics' ? (
        <PlayerTab diagnostics={tab === 'diagnostics'} />
      ) : tab === 'history' ? (
        <HistoryTab />
      ) : (
        <StatsTab />
      )}
      <Footer />
    </>
  );
}

function useMusicAction() {
  const notify = useUI((s) => s.notify);
  const [busy, setBusy] = useState('');
  async function run(key: string, path: string, body: unknown, message?: string) {
    setBusy(key);
    try {
      await save(path, body, 'POST');
      if (message) notify(message);
      changed();
      return true;
    } catch (e) {
      notify(errorMessage(e), true);
      return false;
    } finally {
      setBusy('');
    }
  }
  async function remove(key: string, path: string, message?: string) {
    setBusy(key);
    try {
      await api(path, { method: 'DELETE' });
      if (message) notify(message);
      changed();
    } catch (e) {
      notify(errorMessage(e), true);
    } finally {
      setBusy('');
    }
  }
  return { busy, run, remove };
}

function PlayerTab({ diagnostics }: { diagnostics: boolean }) {
  const [params, setParams] = useSearchParams();
  const status = useStatus(),
    players = useResource<MusicPlayers>(diagnostics ? '' : '/music', 5000),
    guilds = useResource<Guild[]>(diagnostics ? '' : '/guilds');
  const oauth = useResource<{ connected: boolean; applied: boolean }>(
    diagnostics ? '/integrations/youtube/oauth' : '',
  );
  const s = status.data;
  const list = [...(players.data?.players || [])].sort((a, b) =>
    (a.guildName || a.guildId).localeCompare(b.guildName || b.guildId),
  );
  const available = new Map(list.map((p) => [p.guildId, p.guildName || p.guildId]));
  for (const g of guilds.data ?? []) if (g.botEnabled) available.set(g.guildId, g.guildName);
  const requested = params.get('guild') || status.preferred;
  const selected = available.has(requested)
    ? requested
    : list.find((p) => p.currentTrack)?.guildId || available.keys().next().value || '';
  const current = list.find((p) => p.guildId === selected);
  useEffect(() => {
    if (!diagnostics && selected && players.data && guilds.data) {
      status.setPreferred(selected);
      if (params.has('add'))
        document.querySelector<HTMLInputElement>('.add-track input[name=query]')?.focus();
    }
  }, [diagnostics, selected, !!players.data, !!guilds.data, params]);
  if (!s && !players.data)
    return status.error || players.error ? (
      <ErrorNotice message={status.error || players.error} retry={players.reload} />
    ) : (
      <PageSkeleton />
    );
  const m = s?.music;
  if (!diagnostics)
    return (
      <>
        {players.error && <ErrorNotice message={players.error} retry={players.reload} />}
        {guilds.error && <ErrorNotice message={guilds.error} retry={guilds.reload} />}
        {m && !m.connected && (
          <Link className="notice error" to="/music?tab=diagnostics">
            Lavalink chưa kết nối · Xem chẩn đoán
          </Link>
        )}
        {players.loading || guilds.loading ? (
          <PageSkeleton />
        ) : available.size ? (
          <div className="deck">
            <div className="row between deck-tools">
              <div className="filter-select">
                <Select
                  ariaLabel="Máy chủ điều khiển"
                  value={selected}
                  onChange={(guild) => setParams({ guild })}
                  options={Array.from(available, ([value, label]) => ({ value, label }))}
                />
              </div>
              <Button
                onClick={() =>
                  document.querySelector<HTMLInputElement>('.add-track input[name=query]')?.focus()
                }
                disabled={!guilds.data?.some((g) => g.guildId === selected && g.botEnabled)}
              >
                <Icon name="plus" size={16} /> Thêm bài
              </Button>
            </div>
            {current && <PlayerCard key={selected} player={current} />}
            <AddTrack
              key={'add' + selected}
              guilds={(guilds.data || []).filter((g) => g.botEnabled && g.guildId === selected)}
              players={list}
            />
          </div>
        ) : (
          <EmptyState
            title="Chưa có máy chủ đang bật"
            description="Bật bot trong mục Máy chủ để thêm bài."
          />
        )}
      </>
    );
  return (
    <>
      {m && (
        <section className="stats">
          <Stat
            label="Trình phát"
            value={m.sessions?.length || 0}
            note="Phiên trên máy chủ"
            icon="music"
          />
          <Stat
            index={1}
            label="Bài đang phát"
            value={m.activeTracks || 0}
            note={m.connected ? 'Lavalink đã kết nối' : 'Chờ Lavalink'}
            icon="pulse"
          />
          <Stat
            index={2}
            label="Trong hàng chờ"
            value={m.queuedTracks || 0}
            unit="bài"
            note="Tổng các máy chủ"
            icon="queue"
          />
          <Stat
            index={3}
            label="Lavalink"
            value={m.nodeVersion || '—'}
            note={`${m.sources?.length || 0} nguồn âm thanh`}
            icon="server"
          />
        </section>
      )}
      {(m?.lastError || players.error) && <ErrorNotice message={m?.lastError || players.error} />}
      <Panel
        title="Kết nối"
        extra={
          <Link className="inline-link" to="/settings?tab=youtube">
            Quản lý YouTube
          </Link>
        }
      >
        <div className="panel-body stack">
          <span>Lavalink · {m?.connected ? 'Đã kết nối' : 'Chưa kết nối'}</span>
          <span>
            YouTube ·{' '}
            {oauth.error ||
              (!oauth.data
                ? 'Đang kiểm tra…'
                : oauth.data.applied
                  ? 'Đã áp dụng'
                  : oauth.data.connected
                    ? 'Đã liên kết'
                    : 'Chưa liên kết')}
          </span>
          {m?.sessions?.map((p) => (
            <Link key={p.guildId} to={`/music?guild=${p.guildId}`} className="row between">
              {p.guildName || p.guildId} · {p.voiceChannelName || 'Ngoài voice'} {stateBadge(p)}
            </Link>
          ))}
        </div>
      </Panel>
      {m && (
        <Panel title="Nguồn và plugin" className="mt22">
          <div className="panel-body row wrap">
            {(m.sources || []).map((source) => (
              <Badge key={source} neutral>
                {source}
              </Badge>
            ))}
            {(m.plugins || []).map((plugin) => (
              <Badge key={plugin} ok>
                {plugin}
              </Badge>
            ))}
          </div>
        </Panel>
      )}
    </>
  );
}

function stateBadge(p: Player) {
  if (!p.inVoice) return <Badge neutral>Ngoài voice</Badge>;
  if (p.halted) return <Badge>Đã dừng do lỗi</Badge>;
  if (!p.currentTrack) return <Badge neutral>Chờ bài mới</Badge>;
  if (p.paused) return <Badge neutral>Tạm dừng</Badge>;
  return <Badge ok={p.connected}>{p.connected ? 'Đang phát' : 'Chờ voice'}</Badge>;
}

function Requester({ track }: { track: Track }) {
  const name = track.requestedByName || (track.requestedBy ? `ID ${track.requestedBy}` : '');
  return name ? <span>Yêu cầu bởi {name}</span> : null;
}

function PlayerCard({ player: p }: { player: Player }) {
  const { busy, run, remove } = useMusicAction();
  const base = `/music/${p.guildId}`;
  const t = p.currentTrack;
  const [position, setPosition] = useState(p.positionMs);
  const [seeking, setSeeking] = useState(false);
  const [volumeText, setVolumeText] = useState<string | null>(null);
  const [volume, setVolume] = useState(p.volume);
  const [volumeDrag, setVolumeDrag] = useState(false);
  const [confirm, setConfirm] = useState<'' | 'clear' | 'leave' | 'stop'>('');
  const [drag, setDrag] = useState('');
  const [artFailed, setArtFailed] = useState('');
  useEffect(() => {
    setSeeking(false);
    setPosition(p.positionMs);
  }, [t?.id]);
  useEffect(() => {
    if (!seeking) setPosition(p.positionMs);
  }, [p.positionMs, t?.id, seeking]);
  useEffect(() => {
    if (!volumeDrag) setVolume(p.volume);
  }, [p.volume, volumeDrag]);
  const live = !!t && !p.paused && !p.halted && p.connected && !t.info.isStream;
  useEffect(() => {
    if (!live || seeking) return;
    const timer = window.setInterval(() => {
      if (!document.hidden) setPosition((v) => Math.min(v + 250, t?.info.length || v));
    }, 250);
    return () => clearInterval(timer);
  }, [live, seeking, t?.info.length]);
  const seekable = !!t && !!t.info.isSeekable && !t.info.isStream;
  const commitSeek = () => {
    if (!seeking) return;
    setSeeking(false);
    void run('seek', base + '/seek', { positionMs: position });
  };
  const commitVolume = (text = volumeText) => {
    if (!volumeDrag && text === null) return;
    const next =
      text === null
        ? volume
        : text.trim() === ''
          ? p.volume
          : Math.round(Math.min(200, Math.max(0, +text)));
    setVolumeText(null);
    setVolumeDrag(false);
    if (next !== p.volume) void run('volume', base + '/volume', { value: next });
  };
  const queue = p.queue || [];
  const control = (action: string, message?: string) =>
    run(action, base + '/control', { action }, message);
  return (
    <Panel
      title={p.guildName || p.guildId}
      description={
        p.inVoice
          ? `Voice: ${p.voiceChannelName || p.voiceChannelId}`
          : p.voiceChannelName
            ? `Đã rời ${p.voiceChannelName} · hàng chờ được giữ lại`
            : 'Bot không ở trong voice'
      }
      extra={stateBadge(p)}
      className="player-card"
    >
      {(p.halted || (!p.inVoice && p.queueLength > 0)) && (
        <div className="notice player-notice">
          <Icon name="info" />
          <span className="spacer">
            {p.halted
              ? 'Tự chuyển bài đã dừng sau nhiều lần phát lỗi. Các bài còn lại vẫn trong hàng chờ.'
              : `Hàng chờ ${p.queueLength} bài đang chờ phát tiếp.`}
          </span>
          <Button
            size="sm"
            variant="secondary"
            loading={busy === 'resume'}
            onClick={() => control('resume', 'Đã phát tiếp hàng chờ.')}
          >
            Phát tiếp
          </Button>
        </div>
      )}
      <div className="console-grid">
        <div className="transport-panel">
          <div className="now-playing">
            {t?.info.artworkUrl && artFailed !== t.info.artworkUrl ? (
              <img
                className="album"
                src={t.info.artworkUrl}
                alt=""
                onError={() => setArtFailed(t.info.artworkUrl)}
              />
            ) : (
              <div className="album service-icon">
                <Icon name="music" size={32} />
              </div>
            )}
            <div className="spacer">
              <div className="upper">
                {t
                  ? p.halted
                    ? 'Đã dừng'
                    : !p.connected
                      ? 'Chờ kết nối'
                      : p.paused
                        ? 'Đã tạm dừng'
                        : 'Đang phát'
                  : 'Không có bài đang phát'}
              </div>
              <div className="track-title">
                {t ? (
                  t.info.uri ? (
                    <a href={t.info.uri} target="_blank" rel="noopener noreferrer">
                      {t.info.title}
                    </a>
                  ) : (
                    t.info.title
                  )
                ) : p.queueLength ? (
                  'Hàng chờ đã lưu'
                ) : (
                  'Hàng chờ trống'
                )}
              </div>
              <div className="small sub track-meta">
                {t ? (
                  <>
                    <span>{t.info.author}</span>
                    <Requester track={t} />
                  </>
                ) : (
                  <span>Thêm bài bên dưới hoặc dùng /play trong Discord.</span>
                )}
              </div>
              {t && (
                <div className="seek">
                  <input
                    type="range"
                    className="m3-slider"
                    min={0}
                    max={t.info.length || 1}
                    step={1000}
                    style={{
                      backgroundSize: `${Math.min(100, (position / (t.info.length || 1)) * 100)}% 4px, 100% 4px`,
                    }}
                    value={Math.min(position, t.info.length || 0)}
                    disabled={!seekable || busy === 'seek'}
                    aria-label="Tua bài hát"
                    aria-valuetext={trackTime(position)}
                    onChange={(e) => {
                      setSeeking(true);
                      setPosition(Number(e.target.value));
                    }}
                    onPointerUp={commitSeek}
                    onPointerCancel={() => setSeeking(false)}
                    onKeyUp={commitSeek}
                    onBlur={commitSeek}
                  />
                  <div className="row between small muted">
                    <span>{trackTime(position)}</span>
                    <span>{t.info.isStream ? 'Trực tiếp' : trackTime(t.info.length)}</span>
                  </div>
                </div>
              )}
            </div>
          </div>
          <div className="player-controls">
            <div className="player-buttons">
              <IconAction
                icon="shuffle"
                label="Trộn hàng chờ"
                disabled={queue.length < 2 || !!busy}
                onClick={() => control('shuffle', 'Đã trộn hàng chờ.')}
              />
              <button
                type="button"
                className="player-main m3-ripple"
                aria-label={t && !p.paused ? 'Tạm dừng' : 'Phát'}
                disabled={(!t && p.queueLength === 0) || !!busy}
                onClick={() => control(t && !p.paused ? 'pause' : 'resume')}
              >
                <Icon name={t && !p.paused ? 'pause' : 'play'} size={28} />
              </button>
              <IconAction
                icon="next"
                label="Bỏ qua"
                disabled={!t || !!busy}
                onClick={() => control('skip')}
              />
              <IconAction
                icon="stop"
                label="Dừng và xóa hàng chờ"
                disabled={(!t && !queue.length) || !!busy}
                onClick={() => setConfirm('stop')}
              />
            </div>
            <div
              className="m3-segmented compact loop-select"
              role="radiogroup"
              aria-label="Chế độ lặp"
            >
              {(
                [
                  ['off', 'Không lặp', 'close'],
                  ['track', 'Lặp bài', 'repeatOne'],
                  ['queue', 'Lặp hàng chờ', 'repeat'],
                ] as [LoopMode, string, string][]
              ).map(([mode, label, icon]) => (
                <button
                  key={mode}
                  type="button"
                  role="radio"
                  aria-checked={(p.loop || 'off') === mode}
                  aria-label={label}
                  title={label}
                  className="m3-segment m3-ripple"
                  disabled={!p.inVoice || !!busy}
                  onClick={() => run('loop', base + '/loop', { mode })}
                >
                  <Icon name={icon} size={18} />
                  <span className="m3-segment-label">{label}</span>
                </button>
              ))}
            </div>
            <div className="volume-control">
              <Icon name="volume" size={20} />
              <input
                type="range"
                className="m3-slider"
                min={0}
                max={200}
                step={1}
                style={{ backgroundSize: `${volume / 2}% 4px, 100% 4px` }}
                value={volume}
                disabled={!p.inVoice}
                aria-label="Âm lượng"
                onChange={(e) => {
                  setVolumeDrag(true);
                  setVolume(Number(e.target.value));
                }}
                onPointerUp={() => commitVolume()}
                onPointerCancel={() => setVolumeDrag(false)}
                onKeyUp={() => commitVolume()}
                onBlur={() => commitVolume()}
              />
              <input
                type="number"
                className="volume-value"
                aria-label="Âm lượng phần trăm"
                min={0}
                max={200}
                value={volumeText ?? volume}
                disabled={!p.inVoice}
                onChange={(e) => setVolumeText(e.target.value)}
                onBlur={() => commitVolume()}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') e.currentTarget.blur();
                }}
              />
              %
            </div>
          </div>
        </div>
        <div className="queue-panel">
          <div className="queue-head">
            <div>
              <h3>Hàng chờ</h3>
              <span className="small muted">
                {p.queueLength} bài · {trackTime(p.queueDurationMs || 0)}
              </span>
            </div>
            <div className="row">
              <Button
                size="sm"
                variant="ghost"
                disabled={!queue.length}
                onClick={() => setConfirm('clear')}
              >
                Xóa hàng chờ
              </Button>
              <Button
                size="sm"
                variant="ghost"
                disabled={!p.inVoice}
                onClick={() => setConfirm('leave')}
              >
                Rời voice
              </Button>
            </div>
          </div>
          {queue.length ? (
            <ol className="queue-list">
              {queue.map((q, index) => (
                <motion.li
                  layout="position"
                  key={q.id || index}
                  className="queue-item"
                  draggable={!!q.id && !busy}
                  onDragStartCapture={(e) => {
                    setDrag(q.id!);
                    e.dataTransfer.setData('text/plain', q.id!);
                  }}
                  onDragEndCapture={() => setDrag('')}
                  onDragOver={(e) => {
                    if (drag) e.preventDefault();
                  }}
                  onDrop={(e) => {
                    e.preventDefault();
                    if (!busy && drag && drag !== q.id && queue.some((track) => track.id === drag))
                      void run('move', `${base}/queue/${drag}/move`, { to: index });
                    setDrag('');
                  }}
                >
                  <span className="queue-index">{index + 1}</span>
                  <div className="queue-text">
                    <strong>{q.info.title}</strong>
                    <span>
                      {q.info.author} · {q.info.isStream ? 'Trực tiếp' : trackTime(q.info.length)}
                      {q.requestedByName ? ` · ${q.requestedByName}` : ''}
                    </span>
                  </div>
                  <div className="queue-actions">
                    <IconAction
                      icon="up"
                      label={`Đưa ${q.info.title} lên`}
                      disabled={index === 0 || !!busy || !q.id}
                      onClick={() => run('move', `${base}/queue/${q.id}/move`, { to: index - 1 })}
                    />
                    <IconAction
                      icon="down"
                      label={`Đưa ${q.info.title} xuống`}
                      disabled={index === queue.length - 1 || !!busy || !q.id}
                      onClick={() => run('move', `${base}/queue/${q.id}/move`, { to: index + 1 })}
                    />
                    <IconAction
                      icon="close"
                      label={`Xóa ${q.info.title}`}
                      disabled={!!busy || !q.id}
                      onClick={() =>
                        remove('remove', `${base}/queue/${q.id}`, 'Đã xóa bài khỏi hàng chờ.')
                      }
                    />
                  </div>
                </motion.li>
              ))}
              {p.queueLength > queue.length && (
                <li className="queue-more small muted">
                  … và {p.queueLength - queue.length} bài nữa
                </li>
              )}
            </ol>
          ) : (
            <p className="queue-empty small muted">Không có bài tiếp theo.</p>
          )}
        </div>
      </div>
      <Modal
        open={!!confirm}
        title={
          confirm === 'stop' ? 'Dừng phát' : confirm === 'clear' ? 'Xóa hàng chờ' : 'Rời voice'
        }
        onClose={() => setConfirm('')}
        footer={
          <>
            <Button variant="secondary" onClick={() => setConfirm('')}>
              Hủy
            </Button>
            <Button
              variant="danger"
              loading={!!busy}
              onClick={async () => {
                const ok =
                  confirm === 'stop'
                    ? await control('stop', 'Đã dừng phát. Bot vẫn ở trong voice.')
                    : confirm === 'clear'
                      ? await control('clear', 'Đã xóa hàng chờ.')
                      : await control('leave', 'Bot đã rời voice.');
                if (ok) setConfirm('');
              }}
            >
              {confirm === 'stop'
                ? 'Dừng phát'
                : confirm === 'clear'
                  ? 'Xóa hàng chờ'
                  : 'Rời voice'}
            </Button>
          </>
        }
      >
        <p>
          {confirm === 'stop'
            ? 'Dừng bài hiện tại và xóa hàng chờ. Bot vẫn ở trong kênh thoại.'
            : confirm === 'clear'
              ? `Xóa ${p.queueLength} bài trong hàng chờ. Bài đang phát vẫn tiếp tục.`
              : 'Bot sẽ rời voice channel và xóa toàn bộ hàng chờ của máy chủ này.'}
        </p>
      </Modal>
    </Panel>
  );
}

function IconAction({
  icon,
  label,
  onClick,
  disabled,
}: {
  icon: string;
  label: string;
  onClick: () => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      className="icon-btn"
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={onClick}
    >
      <Icon name={icon} />
    </button>
  );
}

function AddTrack({ guilds, players }: { guilds: Guild[]; players: Player[] }) {
  const { busy, run } = useMusicAction();
  const [voice, setVoice] = useState('');
  const [query, setQuery] = useState('');
  const selected = guilds[0]?.guildId || '';
  const player = players.find((p) => p.guildId === selected);
  const needsVoice = !player?.inVoice;
  const channels = useResource<Channel[]>(selected && needsVoice ? '/channels/' + selected : '');
  const voices = (channels.data || []).filter((c) => c.type === 2 || c.type === 13);
  const chosenVoice = voice || player?.lastChannelId || voices[0]?.id || '';
  async function submit(e: FormEvent) {
    e.preventDefault();
    if (
      await run(
        'add',
        `/music/${selected}/tracks`,
        {
          query,
          voiceChannelId: needsVoice ? chosenVoice : '',
        },
        'Đã thêm vào hàng chờ.',
      )
    )
      setQuery('');
  }
  if (!guilds.length) return null;
  return (
    <Panel
      title="Thêm bài"
      description="Tìm theo tên bài hát hoặc dán URL YouTube, SoundCloud, playlist"
      extra={<Icon name="plus" />}
      className="mt22"
    >
      <form className="panel-body add-track" onSubmit={submit}>
        {needsVoice && (
          <div className="form-group">
            <label id="add-voice-label">Voice channel</label>
            <Select
              value={chosenVoice}
              ariaLabelledBy="add-voice-label"
              onChange={setVoice}
              disabled={channels.loading || !voices.length}
              options={
                voices.length
                  ? voices.map((c) => ({ value: c.id, label: c.name }))
                  : [
                      {
                        value: '',
                        label: channels.loading ? 'Đang tải kênh…' : 'Không có voice channel',
                      },
                    ]
              }
            />
            {channels.error && <div className="error-text">{channels.error}</div>}
          </div>
        )}
        <div className="add-track-query">
          <Input
            label="Bài hát hoặc URL"
            name="query"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Ví dụ: lofi chill hoặc https://youtu.be/…"
            maxLength={2000}
            required
          />
          <Button
            type="submit"
            loading={busy === 'add'}
            disabled={!query.trim() || (needsVoice && !chosenVoice)}
          >
            <Icon name="plus" size={18} />
            Thêm
          </Button>
        </div>
      </form>
    </Panel>
  );
}

const endReasons: Record<string, [string, boolean | undefined, boolean]> = {
  finished: ['Phát xong', true, false],
  skipped: ['Bỏ qua', undefined, true],
  stopped: ['Đã dừng', undefined, true],
  left: ['Rời voice', undefined, true],
  disconnected: ['Mất voice', undefined, true],
  failed: ['Lỗi phát', false, false],
};

function HistoryTab() {
  const guilds = useResource<Guild[]>('/guilds');
  const [page, setPage] = useState(1),
    [query, setQuery] = useState(''),
    [guild, setGuild] = useState(''),
    [filter, setFilter] = useState({ q: '', guildId: '' });
  const resource = useResource<Paged<HistoryItem>>(
    '/history?' + new URLSearchParams({ page: String(page), ...filter }),
  );
  const data = resource.data;
  return (
    <>
      <form
        className="toolbar"
        onSubmit={(e) => {
          e.preventDefault();
          setPage(1);
          setFilter({ q: query, guildId: guild });
        }}
      >
        <div className="search-field">
          <Input
            name="q"
            aria-label="Tìm bài hát hoặc người yêu cầu"
            placeholder="Tìm bài hát, nghệ sĩ hoặc người yêu cầu…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            rightElement={<Icon name="search" size={18} />}
          />
        </div>
        <GuildFilter guilds={guilds.data || []} value={guild} onChange={setGuild} />
        <Button variant="secondary" type="submit">
          <Icon name="search" size={18} />
          Lọc
        </Button>
      </form>
      {resource.error && <ErrorNotice message={resource.error} retry={resource.reload} />}
      <Panel>
        {resource.loading && !data ? (
          <PageSkeleton />
        ) : data?.items.length ? (
          <div className="table-wrap responsive-table">
            <table>
              <thead>
                <tr>
                  <th>Thời gian</th>
                  <th>Bài hát</th>
                  <th>Người yêu cầu</th>
                  <th>Máy chủ</th>
                  <th>Đã phát</th>
                  <th>Kết thúc</th>
                </tr>
              </thead>
              <tbody>
                {data.items.map((h) => {
                  const [label, ok, neutral] = h.endedAt
                    ? endReasons[h.endReason || ''] || [h.endReason || '—', undefined, true]
                    : ['Đang phát', true, false];
                  return (
                    <tr key={h.id}>
                      <td className="time primary-cell">{date(h.startedAt)}</td>
                      <td data-label="Bài hát" className="history-track">
                        <div>
                          {h.uri ? (
                            <a href={h.uri} target="_blank" rel="noopener noreferrer">
                              {h.title}
                            </a>
                          ) : (
                            h.title
                          )}
                          <div className="small muted">{h.author}</div>
                        </div>
                      </td>
                      <td data-label="Người yêu cầu">{h.requestedByName || '—'}</td>
                      <td data-label="Máy chủ">{h.guildName}</td>
                      <td data-label="Đã phát" className="mono">
                        {trackTime(h.playedMs || 0)} / {trackTime(h.lengthMs)}
                      </td>
                      <td data-label="Kết thúc">
                        <Badge ok={ok} neutral={neutral}>
                          {label}
                        </Badge>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        ) : (
          <EmptyState
            title="Chưa có lịch sử phát"
            description="Các bài được phát sẽ xuất hiện tại đây."
          />
        )}
        <Pager page={page} total={data?.total || 0} loading={resource.loading} onPage={setPage} />
      </Panel>
    </>
  );
}

export function Pager({
  page,
  total,
  loading,
  onPage,
  size = 30,
}: {
  page: number;
  total: number;
  loading: boolean;
  onPage: (page: number) => void;
  size?: number;
}) {
  return (
    <div className="panel-footer">
      <span>
        {total} kết quả · Trang {page}/{Math.max(1, Math.ceil(total / size))}
      </span>
      <div className="pager">
        <Button
          variant="secondary"
          size="sm"
          disabled={page <= 1 || loading}
          onClick={() => onPage(page - 1)}
        >
          Trước
        </Button>
        <Button
          variant="secondary"
          size="sm"
          disabled={page * size >= total || loading}
          onClick={() => onPage(page + 1)}
        >
          Sau
        </Button>
      </div>
    </div>
  );
}

function GuildFilter({
  guilds,
  value,
  onChange,
}: {
  guilds: Guild[];
  value: string;
  onChange: (v: string) => void;
}) {
  return (
    <div className="filter-select">
      <Select
        value={value}
        onChange={onChange}
        ariaLabel="Máy chủ"
        options={[
          { value: '', label: 'Tất cả máy chủ' },
          ...guilds.map((g) => ({ value: g.guildId, label: g.guildName })),
        ]}
      />
    </div>
  );
}

function StatsTab() {
  const guilds = useResource<Guild[]>('/guilds');
  const [days, setDays] = useState(7),
    [guild, setGuild] = useState('');
  const resource = useResource<Stats>(
    '/stats?' + new URLSearchParams({ days: String(days), guildId: guild }),
  );
  const s = resource.data;
  return (
    <>
      <div className="stats-toolbar">
        <div className="m3-segmented" role="radiogroup" aria-label="Khoảng thời gian">
          {[7, 30, 90].map((d) => (
            <button
              key={d}
              type="button"
              role="radio"
              aria-checked={days === d}
              className="m3-segment m3-ripple"
              onClick={() => setDays(d)}
            >
              {days === d && <Icon name="check" size={18} />}
              {d} ngày
            </button>
          ))}
        </div>
        <GuildFilter guilds={guilds.data || []} value={guild} onChange={setGuild} />
      </div>
      {resource.error && <ErrorNotice message={resource.error} retry={resource.reload} />}
      {!s ? (
        <PageSkeleton />
      ) : (
        <>
          <section className="stats">
            <Stat
              label="Bài đã phát"
              value={s.totals.tracks || 0}
              note={`Trong ${days} ngày`}
              icon="music"
            />
            <Stat
              index={1}
              label="Thời gian nghe"
              value={duration(Math.round((s.totals.playedMs || 0) / 1000))}
              note="Tổng thời lượng đã phát"
              icon="clock"
            />
            <Stat
              index={2}
              label="Người yêu cầu"
              value={s.totals.listeners || 0}
              note="Thành viên đã thêm bài"
              icon="account"
            />
            <Stat
              index={3}
              label="Lệnh đã dùng"
              value={s.totals.commands || 0}
              note={`${s.totals.failedCommands || 0} lệnh bị lỗi hoặc từ chối`}
              icon="code"
            />
          </section>
          <Panel
            title="Hoạt động theo ngày"
            description="Số bài phát và lệnh sử dụng (GMT+7)"
            className="mt22"
          >
            <DailyChart data={s.daily} />
          </Panel>
          <div className="grid mt22">
            <Panel title="Bài phát nhiều nhất">
              <Ranking
                items={s.topTracks.map((t) => ({
                  key: t.title,
                  label: t.uri ? (
                    <a href={t.uri} target="_blank" rel="noopener noreferrer">
                      {t.title}
                    </a>
                  ) : (
                    t.title
                  ),
                  sub: t.author,
                  value: t.count,
                }))}
                unit="lượt"
              />
            </Panel>
            <Panel title="Người yêu cầu nhiều nhất">
              <Ranking
                items={s.topRequesters.map((r) => ({
                  key: r.userId || r.name,
                  label: r.name,
                  value: r.count,
                }))}
                unit="bài"
              />
            </Panel>
            <Panel title="Lệnh dùng nhiều nhất" className="wide">
              <Ranking
                items={s.topCommands.map((c) => ({
                  key: c.commandName,
                  label: <code>/{c.commandName}</code>,
                  sub: c.failures ? `${c.failures} lần lỗi/từ chối` : undefined,
                  value: c.count,
                }))}
                unit="lần"
              />
            </Panel>
          </div>
        </>
      )}
    </>
  );
}
