import { useEffect, useRef, useState, type FormEvent } from 'react';
import { useSearchParams } from 'react-router-dom';
import { normalize } from '../services/commands';
import {
  Badge,
  Heading,
  Refresh,
  Footer,
  Panel,
  EmptyState,
  PageSkeleton,
  ErrorNotice,
  Icon,
  Modal,
  Input,
  Button,
  Select,
  ToggleSwitch,
  Textarea,
} from '../components/UI';
import { type Guild, type Channel, save, changed, errorMessage } from '../services/api';
import { useResource } from '../services/useResource';
import { useUI } from '../stores/ui';
const logGroups = {
  moderation: 'Xử lý vi phạm và AutoMod',
  members: 'Thành viên và vai trò',
  messages: 'Tin nhắn và cảm xúc',
  voice: 'Thoại và sân khấu',
  channels: 'Kênh và luồng',
  server: 'Máy chủ và sự kiện khác',
};
export function Guilds() {
  const [params, setParams] = useSearchParams(),
    [q, search] = useState(''),
    [filter, setFilter] = useState('');
  const notify = useUI((s) => s.notify);
  const resource = useResource<Guild[]>('/guilds'),
    [selected, setSelected] = useState<Guild | null>(null);
  const rows = resource.data?.filter(
    (g) =>
      normalize(`${g.guildName} ${g.guildId}`).includes(normalize(q)) &&
      (!filter || String(g.botEnabled) === filter),
  );
  useEffect(() => {
    const id = params.get('id');
    if (id && resource.data) {
      setSelected(resource.data.find((g) => g.guildId === id) ?? null);
      setParams({}, { replace: true });
    }
  }, [resource.data, params, setParams]);
  return (
    <>
      <Heading
        title="Máy chủ Discord"
        description="Quản lý hoạt động, kênh ghi log và âm lượng của từng máy chủ."
        action={<Refresh onClick={resource.reload} />}
      />
      <div className="toolbar">
        <div className="search-field">
          <Input
            type="search"
            aria-label="Tìm máy chủ"
            placeholder="Tìm theo tên hoặc ID…"
            value={q}
            onChange={(e) => search(e.target.value)}
          />
        </div>
        <div className="filter-select">
          <Select
            ariaLabel="Trạng thái máy chủ"
            value={filter}
            onChange={setFilter}
            options={[
              { label: 'Tất cả trạng thái', value: '' },
              { label: 'Đang bật', value: 'true' },
              { label: 'Đã tắt', value: 'false' },
            ]}
          />
        </div>
      </div>
      {resource.error && <ErrorNotice message={resource.error} retry={resource.reload} />}
      <Panel title="Danh sách máy chủ" extra={<Badge neutral>{rows?.length || 0}</Badge>}>
        {resource.loading ? (
          <PageSkeleton />
        ) : rows?.length ? (
          <div className="table-wrap responsive-table">
            <table>
              <thead>
                <tr>
                  <th>Máy chủ</th>
                  <th>Trạng thái</th>
                  <th>Kênh ghi log</th>
                  <th>Âm lượng</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {rows.map((g) => (
                  <tr key={g.guildId}>
                    <td className="primary-cell">
                      <div className="guild-name">
                        <div className="guild-avatar">{g.guildName.slice(0, 2).toUpperCase()}</div>
                        <div>
                          <strong>{g.guildName}</strong>
                          <button
                            className="copy-id mono muted"
                            title="Sao chép ID"
                            onClick={async () => {
                              try {
                                await navigator.clipboard.writeText(g.guildId);
                                notify('Đã sao chép ID');
                              } catch {
                                notify('Không thể sao chép ID', true);
                              }
                            }}
                          >
                            {g.guildId}
                          </button>
                        </div>
                      </div>
                    </td>
                    <td data-label="Trạng thái">
                      <Badge ok={g.botEnabled} neutral={!g.botEnabled}>
                        {g.botEnabled ? 'Đang bật' : 'Đã tắt'}
                      </Badge>
                    </td>
                    <td className="mono sub" data-label="Kênh ghi log">
                      {g.logChannelId || 'Chưa cấu hình'}
                    </td>
                    <td className="mono" data-label="Âm lượng">
                      {g.musicVolume}%
                    </td>
                    <td className="action-cell">
                      <Button variant="secondary" size="sm" onClick={() => setSelected(g)}>
                        <Icon name="edit" size={14} />
                        Cấu hình
                      </Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <EmptyState
            title={resource.data?.length ? 'Không có kết quả' : 'Chưa có máy chủ'}
            description={
              resource.data?.length
                ? 'Thử thay đổi bộ lọc.'
                : 'Bot sẽ đồng bộ sau khi được mời vào Discord.'
            }
          />
        )}
      </Panel>
      <GuildModal guild={selected} onClose={() => setSelected(null)} />
      <Footer />
    </>
  );
}
function GuildModal({ guild, onClose }: { guild: Guild | null; onClose: () => void }) {
  const dirty = useRef(false);
  const cancel = () => {
    if (!dirty.current || window.confirm('Bỏ các thay đổi chưa lưu?')) {
      dirty.current = false;
      onClose();
    }
  };
  return (
    <Modal open={!!guild} title={guild ? `Cấu hình · ${guild.guildName}` : ''} onClose={cancel}>
      {guild && (
        <GuildForm
          key={guild.guildId}
          guild={guild}
          onClose={cancel}
          dirty={dirty}
          saved={() => {
            dirty.current = false;
            onClose();
          }}
        />
      )}
    </Modal>
  );
}
function GuildForm({
  guild,
  onClose,
  dirty,
  saved,
}: {
  guild: Guild;
  onClose: () => void;
  dirty: { current: boolean };
  saved: () => void;
}) {
  const [enabled, setEnabled] = useState(guild.botEnabled),
    [channel, setChannel] = useState(guild.logChannelId || ''),
    [welcome, setWelcome] = useState(guild.welcomeChannelId || ''),
    [lobby, setLobby] = useState(guild.voiceLobbyId || ''),
    [welcomeText, setWelcomeText] = useState(
      guild.welcomeText || 'Chào mừng {user} đến với {server}!',
    ),
    [mirror, setMirror] = useState(!!guild.mirrorDetailedLogs),
    [routes, setRoutes] = useState(guild.logRoutes ?? {}),
    [reactions, setReactions] = useState(!!guild.logReactions),
    [counter, setCounter] = useState(!!guild.counterEnabled),
    [volume, setVolume] = useState(guild.musicVolume),
    [announce, setAnnounce] = useState(guild.announceNowPlaying ?? true),
    [musicChannel, setMusicChannel] = useState(guild.musicChannelId || ''),
    [emptyLeave, setEmptyLeave] = useState(guild.emptyLeaveSeconds ?? 0),
    [maxQueue, setMaxQueue] = useState(guild.maxQueueLength ?? 500),
    [playlistLimit, setPlaylistLimit] = useState(guild.playlistLimit ?? 100),
    [busy, setBusy] = useState(false),
    [error, setError] = useState('');
  const channels = useResource<Channel[]>('/channels/' + guild.guildId),
    notify = useUI((s) => s.notify);
  const snapshot = JSON.stringify([
    welcome,
    lobby,
    welcomeText,
    mirror,
    routes,
    reactions,
    counter,
    enabled,
    channel,
    volume,
    announce,
    musicChannel,
    emptyLeave,
    maxQueue,
    playlistLimit,
  ]);
  const initial = useRef(snapshot);
  const modified = initial.current !== snapshot;
  useEffect(() => {
    dirty.current = modified;
  }, [modified, dirty]);
  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError('');
    try {
      await save('/guilds/' + guild.guildId, {
        botEnabled: enabled,
        logChannelId: channel,
        ...(guild.mirrorDetailedLogs !== undefined && {
          welcomeChannelId: welcome,
          voiceLobbyId: lobby,
          welcomeText,
          mirrorDetailedLogs: mirror,
          ...(guild.logRoutes !== undefined && { logRoutes: routes }),
          logReactions: reactions,
          counterEnabled: counter,
        }),
        musicVolume: volume,
        announceNowPlaying: announce,
        musicChannelId: musicChannel,
        emptyLeaveSeconds: emptyLeave,
        maxQueueLength: maxQueue,
        playlistLimit,
      });
      changed();
      notify('Đã lưu cấu hình máy chủ.');
      saved();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <form className="guild-editor" onSubmit={submit}>
      {error && <ErrorNotice message={error} />}
      <div className="form-group toggle-field">
        <ToggleSwitch checked={enabled} onChange={setEnabled} label="Bật bot tại máy chủ này" />
      </div>
      {!enabled && guild.botEnabled && (
        <div className="notice">Tắt bot sẽ dừng phát nhạc tại máy chủ này.</div>
      )}
      <div className="form-group">
        <label id="guild-log-label">Kênh ghi log</label>
        <Select
          value={channel}
          onChange={setChannel}
          ariaLabelledBy="guild-log-label"
          disabled={channels.loading || !!channels.error}
          options={[
            { value: '', label: 'Không đặt kênh mặc định' },
            ...(channels.data || [])
              .filter((c) => [0, 5].includes(c.type))
              .map((c) => ({ value: c.id, label: '#' + c.name })),
          ]}
        />
        {channels.error && <div className="error-text">{channels.error}</div>}
      </div>
      {guild.mirrorDetailedLogs !== undefined && (
        <>
          <div className="form-group toggle-field">
            <ToggleSwitch
              checked={mirror}
              onChange={setMirror}
              label="Gửi log chi tiết lên Discord"
            />
            <p className="small muted">
              Chỉ chọn kênh riêng cho quản trị viên. Nhật ký có thể chứa lý do xử lý và thay đổi
              quyền.
            </p>
          </div>
          {mirror && guild.logRoutes !== undefined && (
            <details className="log-options">
              <summary>Kênh nhận theo nhóm sự kiện</summary>
              <p className="small muted">
                Mỗi sự kiện chỉ gửi đến một kênh. Chọn “Chỉ lưu trên web” để không gửi nhóm đó lên
                Discord.
              </p>
              <div className="log-fields">
                {Object.entries(logGroups).map(([key, label]) => (
                  <div className="form-group" key={key}>
                    <label id={`route-${key}`}>{label}</label>
                    <Select
                      ariaLabelledBy={`route-${key}`}
                      disabled={channels.loading || !!channels.error}
                      value={routes[key] || ''}
                      onChange={(value) => setRoutes((prev) => ({ ...prev, [key]: value }))}
                      options={[
                        { value: '', label: channel ? 'Kênh mặc định' : 'Mặc định: chỉ trên web' },
                        { value: 'off', label: 'Chỉ lưu trên web' },
                        ...(channels.data || [])
                          .filter((c) => [0, 5].includes(c.type))
                          .map((c) => ({ value: c.id, label: '#' + c.name })),
                      ]}
                    />
                  </div>
                ))}
              </div>
            </details>
          )}
          <div className="form-group toggle-field">
            <ToggleSwitch
              checked={reactions}
              onChange={setReactions}
              label="Ghi nhận thay đổi cảm xúc trên tin nhắn"
            />
          </div>
          <div className="settings-heading">
            <h3>Cộng đồng</h3>
            <p>Tắt chức năng tương ứng ở bot cũ trước khi bật.</p>
          </div>
          {(['welcome', 'voice'] as const).map((key) => (
            <div className="form-group" key={key}>
              <label id={`community-${key}`}>
                {key === 'voice' ? 'Kênh chờ tạo phòng thoại tạm' : 'Kênh chào thành viên mới'}
              </label>
              <Select
                ariaLabelledBy={`community-${key}`}
                disabled={channels.loading || !!channels.error}
                value={key === 'voice' ? lobby : welcome}
                onChange={key === 'voice' ? setLobby : setWelcome}
                options={[
                  { value: '', label: 'Không bật' },
                  ...(channels.data || [])
                    .filter((c) => (key === 'voice' ? c.type === 2 : [0, 5].includes(c.type)))
                    .map((c) => ({ value: c.id, label: c.name })),
                ]}
              />
            </div>
          ))}
          {welcome && (
            <Textarea
              name="welcomeText"
              label="Lời chào"
              value={welcomeText}
              onChange={setWelcomeText}
              required
              hint="Dùng {user} và {server} để chèn tên. Tối đa 1.500 ký tự."
            />
          )}
          <div className="form-group toggle-field">
            <ToggleSwitch
              checked={counter}
              onChange={setCounter}
              label="Cập nhật các kênh đếm mỗi 10 phút"
            />
            <p className="small muted">
              Chỉ đổi tên kênh thoại dạng Member Count: 132, User Count, Bot Count, Channel Count
              hoặc Role Count.
            </p>
          </div>
        </>
      )}
      <Input
        label="Âm lượng mặc định (%)"
        name="musicVolume"
        type="number"
        min={0}
        max={200}
        value={volume}
        onChange={(e) => setVolume(Number(e.target.value))}
        required
      />
      <div className="settings-heading">
        <h3>Âm nhạc</h3>
        <p>Thông báo trình phát, giới hạn hàng chờ và tự rời voice.</p>
      </div>
      <div className="form-group toggle-field">
        <ToggleSwitch
          checked={announce}
          onChange={setAnnounce}
          label="Gửi thông báo “Đang phát” và hết hàng chờ"
        />
      </div>
      <div className="form-group">
        <label id="guild-music-label">Kênh thông báo nhạc</label>
        <Select
          value={musicChannel}
          onChange={setMusicChannel}
          ariaLabelledBy="guild-music-label"
          disabled={channels.loading || !!channels.error || !announce}
          options={[
            { value: '', label: 'Kênh nơi người dùng gõ lệnh' },
            ...(channels.data || [])
              .filter((c) => [0, 5].includes(c.type))
              .map((c) => ({ value: c.id, label: '#' + c.name })),
          ]}
        />
      </div>
      <div className="form-grid">
        <Input
          label="Tối đa bài trong hàng chờ"
          name="maxQueueLength"
          type="number"
          min={10}
          max={2000}
          value={maxQueue}
          onChange={(e) => setMaxQueue(Number(e.target.value))}
          required
        />
        <Input
          label="Tối đa bài mỗi playlist"
          name="playlistLimit"
          type="number"
          min={1}
          max={500}
          value={playlistLimit}
          onChange={(e) => setPlaylistLimit(Number(e.target.value))}
          required
        />
        <div className="full">
          <Input
            label="Tự rời voice khi kênh vắng (giây)"
            name="emptyLeaveSeconds"
            type="number"
            min={0}
            max={3600}
            value={emptyLeave}
            onChange={(e) => setEmptyLeave(Number(e.target.value))}
            hint="0 = tắt, bot ở lại voice kể cả khi không còn ai."
            required
          />
        </div>
      </div>
      <div className="form-actions">
        <Button variant="secondary" type="button" disabled={busy} onClick={onClose}>
          Hủy
        </Button>
        <Button type="submit" disabled={!modified} loading={busy}>
          Lưu cấu hình
        </Button>
      </div>
    </form>
  );
}
