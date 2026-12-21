import { useState, type FormEvent } from 'react';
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
  Input,
  Button,
  Select,
  Modal,
  Tabs,
  date,
} from '../components/UI';
import { useResource } from '../services/useResource';
import type { Log, Logs as LogData } from '../services/api';
import { useUI } from '../stores/ui';
const extraFields = {
  userId: 'ID người thực hiện',
  targetId: 'ID đối tượng',
  channelId: 'ID kênh',
  from: 'Từ ngày (GMT+7)',
  to: 'Đến ngày (GMT+7)',
};
const emptyExtra = { userId: '', targetId: '', channelId: '', from: '', to: '' };
const emptyFilter = { q: '', guildId: '', action: '', level: '', ...emptyExtra };
const actions = [
  'CHANNEL_CREATE',
  'CHANNEL_UPDATE',
  'CHANNEL_DELETE',
  'VOICE_JOIN',
  'VOICE_LEAVE',
  'VOICE_MOVE',
];
export function Logs() {
  const [live, setLive] = useState(false),
    [selected, select] = useState<Log | null>(null);
  const notify = useUI((s) => s.notify);
  const [source, setSource] = useState('guild'),
    [page, setPage] = useState(1),
    [query, setQuery] = useState(''),
    [guild, setGuild] = useState(''),
    [action, setAction] = useState(''),
    [level, setLevel] = useState(''),
    [extra, setExtra] = useState(emptyExtra),
    [filter, setFilter] = useState(emptyFilter);
  const params = new URLSearchParams({ source, page: String(page), ...filter });
  const resource = useResource<LogData>(
      '/logs?' + params,
      live && !selected && page === 1 ? 15000 : 0,
    ),
    data = resource.data;
  function submit(e: FormEvent) {
    e.preventDefault();
    setPage(1);
    setFilter({ q: query, guildId: guild, action, level, ...extra });
  }
  const system = source === 'system';
  const audit = source === 'audit';
  return (
    <>
      <Heading
        title="Nhật ký hệ thống"
        description="Tra cứu hoạt động Discord và sự kiện vận hành. Thời gian GMT+7."
        action={
          <div className="row">
            <Button variant="ghost" disabled={page !== 1} onClick={() => setLive(!live)}>
              {live && page === 1 ? 'Tạm dừng' : 'Theo dõi'}
            </Button>
            <Refresh onClick={resource.reload} />
          </div>
        }
      />
      <Tabs
        value={source}
        onChange={(v) => {
          setSource(v);
          setAction('');
          setGuild('');
          setLevel('');
          setPage(1);
          setExtra(emptyExtra);
          setFilter({ ...emptyFilter, q: query });
        }}
        items={[
          { value: 'guild', label: 'Hoạt động Discord' },
          { value: 'system', label: 'Nhật ký ứng dụng' },
          { value: 'audit', label: 'Quản trị' },
        ]}
      />
      <form onSubmit={submit}>
        <div className="toolbar">
          <div className="search-field">
            <Input
              name="q"
              aria-label="Tìm nhật ký"
              placeholder={
                audit
                  ? 'Tìm theo hành động hoặc quản trị viên…'
                  : 'Tìm nội dung, ID người dùng, kênh, đối tượng…'
              }
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              rightElement={<Icon name="search" size={15} />}
            />
          </div>
          {audit ? null : system ? (
            <div className="filter-select">
              <Select
                value={level}
                onChange={setLevel}
                ariaLabel="Mức độ"
                options={[
                  { value: '', label: 'Tất cả mức độ' },
                  ...['info', 'warn', 'error'].map((v) => ({ value: v, label: v })),
                ]}
              />
            </div>
          ) : (
            <>
              <div className="filter-id">
                <Input
                  name="guildId"
                  aria-label="Guild ID"
                  placeholder="Guild ID"
                  value={guild}
                  onChange={(e) => setGuild(e.target.value)}
                />
              </div>
              <div className="filter-select">
                <Select
                  value={action}
                  onChange={setAction}
                  ariaLabel="Loại sự kiện"
                  options={[
                    { value: '', label: 'Tất cả sự kiện' },
                    ...(data?.actions ?? actions).map((v) => ({ value: v, label: v })),
                  ]}
                />
              </div>
            </>
          )}
          <Button variant="secondary" type="submit">
            <Icon name="search" size={15} />
            Lọc
          </Button>
        </div>
        {source === 'guild' && (
          <details className="log-options">
            <summary>
              Lọc nâng cao
              {Object.keys(extraFields).some((key) => filter[key as keyof typeof extra]) &&
                ' · Đang áp dụng'}
            </summary>
            <div className="log-fields">
              {(Object.keys(extraFields) as (keyof typeof extra)[]).map((key) => (
                <Input
                  key={key}
                  label={extraFields[key]}
                  name={key}
                  {...(key === 'from' || key === 'to'
                    ? { type: 'date' as const, min: key === 'to' ? extra.from : undefined }
                    : { inputMode: 'numeric' as const, pattern: '[0-9]{10,20}' })}
                  value={extra[key]}
                  onChange={(e) => setExtra({ ...extra, [key]: e.target.value })}
                />
              ))}
            </div>
            <div className="row">
              <Button type="submit" variant="secondary">
                Áp dụng
              </Button>
              <Button
                type="button"
                variant="ghost"
                onClick={() => {
                  setExtra(emptyExtra);
                  setAction('');
                  setGuild('');
                  setQuery('');
                  setPage(1);
                  setFilter(emptyFilter);
                }}
              >
                Xóa bộ lọc
              </Button>
            </div>
          </details>
        )}
      </form>
      {resource.error && <ErrorNotice message={resource.error} retry={resource.reload} />}
      <Panel>
        {resource.loading && !data ? (
          <PageSkeleton />
        ) : data?.items.length && audit ? (
          <div className="table-wrap responsive-table">
            <table>
              <thead>
                <tr>
                  <th>Thời gian</th>
                  <th>Quản trị viên</th>
                  <th>Hành động</th>
                  <th>Kết quả</th>
                  <th>Chi tiết</th>
                </tr>
              </thead>
              <tbody>
                {data.items.map((l) => {
                  const ok = (l.status || 0) < 400;
                  return (
                    <tr key={l.id}>
                      <td className="time primary-cell">{date(l.createdAt)}</td>
                      <td data-label="Quản trị viên">
                        {l.username || '—'}
                        <div className="small muted mono">{l.ip}</div>
                      </td>
                      <td data-label="Hành động">
                        {l.message}
                        <div className="small muted mono">
                          {l.method} {l.path}
                        </div>
                      </td>
                      <td data-label="Kết quả">
                        <Badge ok={ok}>{ok ? 'Thành công' : `Lỗi ${l.status}`}</Badge>
                      </td>
                      <td className="message full-cell mono small">
                        <button className="log-open" onClick={() => select(l)}>
                          Xem chi tiết
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        ) : data?.items.length ? (
          <div className="table-wrap responsive-table log-table">
            <table>
              <thead>
                <tr>
                  <th>Thời gian</th>
                  <th>{system ? 'Mức độ' : 'Sự kiện'}</th>
                  {!system && <th>Máy chủ</th>}
                  <th>Nội dung</th>
                </tr>
              </thead>
              <tbody>
                {data.items.map((l) => (
                  <tr key={l.id}>
                    <td className="time primary-cell">{date(l.createdAt)}</td>
                    <td data-label={system ? 'Mức độ' : 'Sự kiện'}>
                      <Badge neutral={!system || l.level === 'info'} ok={l.level !== 'error'}>
                        {system ? l.level : l.action}
                      </Badge>
                    </td>
                    {!system && <td data-label="Máy chủ">{l.guildName}</td>}
                    <td className="message full-cell">
                      <button className="log-open" onClick={() => select(l)}>
                        {l.message}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <EmptyState
            title="Không tìm thấy nhật ký"
            description="Thử thay đổi bộ lọc hoặc chờ sự kiện mới."
          />
        )}
        <div className="panel-footer">
          <span>
            {data?.total || 0} kết quả · Trang {page}/
            {Math.max(1, Math.ceil((data?.total || 0) / 30))}
          </span>
          <div className="pager">
            <Button
              variant="secondary"
              size="sm"
              disabled={page <= 1 || resource.loading}
              onClick={() => setPage((v) => v - 1)}
            >
              Trước
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={page * 30 >= (data?.total || 0) || resource.loading}
              onClick={() => setPage((v) => v + 1)}
            >
              Sau
            </Button>
          </div>
        </div>
      </Panel>
      <Modal open={!!selected} title="Chi tiết nhật ký" onClose={() => select(null)}>
        {selected && (
          <div className="log-detail">
            <p>
              {date(selected.createdAt)} · {selected.action || selected.level || selected.username}
            </p>
            <p>{selected.guildName}</p>
            <strong>{selected.message}</strong>
            {source === 'guild' && <GuildDetails log={selected} />}
            <p>
              {selected.method} {selected.path} {selected.status}
            </p>
            <pre>{selected.detail}</pre>
            <Button
              variant="secondary"
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(
                    [
                      selected.message,
                      selected.detail,
                      source === 'guild' &&
                        JSON.stringify(
                          {
                            userId: selected.userId,
                            channelId: selected.channelId,
                            targetId: selected.targetId,
                            ...selected.metadata,
                          },
                          null,
                          2,
                        ),
                    ]
                      .filter(Boolean)
                      .join('\n'),
                  );
                  notify('Đã sao chép nhật ký');
                } catch {
                  notify('Không thể sao chép', true);
                }
              }}
            >
              Sao chép
            </Button>
          </div>
        )}
      </Modal>
      <Footer />
    </>
  );
}

function GuildDetails({ log }: { log: Log }) {
  const { changes, reason, auditId, subject, from, to, ...meta } = log.metadata ?? {};
  const labels: Record<string, string> = {
    name: 'Tên',
    topic: 'Chủ đề',
    nick: 'Biệt danh',
    permissions: 'Quyền',
    allow: 'Cho phép',
    deny: 'Từ chối',
    self_mute: 'Tự tắt mic',
    self_deaf: 'Tự tắt âm thanh',
    mute: 'Máy chủ tắt mic',
    deaf: 'Máy chủ tắt âm thanh',
    self_stream: 'Chia sẻ màn hình',
    self_video: 'Camera',
    rate_limit_per_user: 'Chế độ chậm (giây)',
    communication_disabled_until: 'Hạn chế đến',
    position: 'Vị trí',
    bitrate: 'Tốc độ bit',
    user_limit: 'Giới hạn người',
    parent_id: 'Danh mục',
    $add: 'Thêm vai trò',
    $remove: 'Gỡ vai trò',
  };
  const fields = [
    ['Người thực hiện', log.userId],
    ['Đối tượng', log.targetId],
    ['Tác giả tin nhắn', subject],
    ['Kênh', log.channelId],
    ['Từ kênh', from],
    ['Đến kênh', to],
    ['ID nhật ký Discord', auditId],
    ['Lý do', reason],
  ];
  const value = (s: string) => (s === 'true' ? 'Bật' : s === 'false' ? 'Tắt' : s);
  return (
    <div className="guild-diff">
      {fields.map(
        ([label, v]) =>
          v && (
            <div key={label}>
              <span className="muted">{label}</span>
              <div>{v}</div>
            </div>
          ),
      )}
      {Array.isArray(changes) &&
        changes.map((c, i) => (
          <section key={i}>
            <b>{labels[c.field] || c.field}</b>
            <div>
              <span className="muted">Trước</span> {value(c.before)}
            </div>
            <div>
              <span className="muted">Sau</span> {value(c.after)}
            </div>
          </section>
        ))}
      {Object.values(meta).some((v) => v != null && JSON.stringify(v) !== '{}') && (
        <pre>{JSON.stringify(meta, null, 2)}</pre>
      )}
    </div>
  );
}
