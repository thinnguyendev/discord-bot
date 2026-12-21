import { useState, type ReactNode } from 'react';
import { Link, useOutletContext } from 'react-router-dom';
import { motion, useReducedMotion } from 'motion/react';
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
  Ranking,
  date,
  duration,
} from '../components/UI';
import { useResource } from '../services/useResource';
import { type Guild, type Logs, type Stats, type Status, changed } from '../services/api';
type StatusResource = {
  preferred: string;
  setPreferred: (guild: string) => void;
  data: Status | undefined;
  error: string;
  loading: boolean;
  reload: () => void;
};
export const useStatus = () => useOutletContext<StatusResource>();
function Stat({
  label,
  value,
  unit,
  note,
  icon,
  index = 0,
}: {
  label: string;
  value: ReactNode;
  unit?: string;
  note: string;
  icon: string;
  index?: number;
}) {
  const reduce = useReducedMotion();
  return (
    <motion.article
      className="stat"
      initial={{ opacity: 0, y: reduce ? 0 : 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.25, delay: reduce ? 0 : index * 0.035, ease: [0.23, 1, 0.32, 1] }}
    >
      <div className="upper">{label}</div>
      <span className="stat-icon">
        <Icon name={icon} />
      </span>
      <div className="stat-value">
        {value}
        {unit && <span>{unit}</span>}
      </div>
      <div className="stat-note">{note}</div>
    </motion.article>
  );
}
export { Stat };
export function Dashboard() {
  const [days, setDays] = useState(7);
  const status = useStatus(),
    guilds = useResource<Guild[]>('/guilds'),
    logs = useResource<Logs>('/logs?source=guild&page=1', 15000),
    stats = useResource<Stats>('/stats?days=' + days, 60000);
  const s = status.data;
  if (!s)
    return status.error ? (
      <ErrorNotice message={status.error} retry={status.reload} />
    ) : (
      <PageSkeleton />
    );
  return (
    <>
      <Heading
        title="Tổng quan hệ thống"
        description="Theo dõi bot, máy chủ và hoạt động trong thời gian thực."
        action={<Refresh onClick={changed} />}
      />
      {status.error && <ErrorNotice message={status.error} />}
      {!status.error && (!s.bot.ready || !s.music.connected) && (
        <div className="notice error" role="alert">
          {!s.bot.ready ? 'Discord chưa kết nối.' : 'Lavalink đã ngắt kết nối.'}
          <Link className="inline-link" to={!s.bot.ready ? '/logs' : '/music?tab=diagnostics'}>
            Kiểm tra
          </Link>
        </div>
      )}
      <section className="stats" aria-label="Thống kê">
        <Stat
          label="Máy chủ Discord"
          value={s.guildCount}
          note={s.bot.ready ? 'Bot đã kết nối' : 'Đang chờ kết nối'}
          icon="server"
        />
        <Stat
          index={1}
          label="Độ trễ Discord"
          value={s.bot.pingMs ?? '—'}
          unit="ms"
          note="Độ trễ kết nối Discord"
          icon="pulse"
        />
        <Stat
          index={2}
          label="Bài đang phát"
          value={s.music.activeTracks || 0}
          note={`${s.music.queuedTracks || 0} bài đang chờ phát`}
          icon="music"
        />
        <Stat
          index={3}
          label={`Lệnh · ${days} ngày`}
          value={stats.data?.totals?.commands ?? '—'}
          note={`${s.scheduleCount} lịch gửi đang bật`}
          icon="logs"
        />
      </section>
      <div className="grid overview">
        <Panel
          title="Hoạt động"
          className="activity"
          extra={
            <select
              aria-label="Khoảng thời gian"
              value={days}
              onChange={(e) => setDays(+e.target.value)}
            >
              {[7, 30, 90].map((d) => (
                <option key={d} value={d}>
                  {d} ngày
                </option>
              ))}
            </select>
          }
        >
          {stats.error ? (
            <ErrorNotice message={stats.error} />
          ) : stats.data?.daily?.length ? (
            <DailyChart data={stats.data.daily} />
          ) : (
            <p className="panel-body muted">
              {stats.loading ? 'Đang tải…' : 'Chưa có dữ liệu trong khoảng này.'}
            </p>
          )}
        </Panel>
        <Panel
          title="Máy chủ của bạn"
          description="Cấu hình và trạng thái hoạt động"
          extra={
            <Link className="inline-link" to="/guilds">
              Quản lý <Icon name="arrow" size={14} />
            </Link>
          }
        >
          {guilds.error ? (
            <ErrorNotice message={guilds.error} />
          ) : guilds.data?.length ? (
            <div className="table-wrap responsive-table">
              <table>
                <thead>
                  <tr>
                    <th>Máy chủ</th>
                    <th>Trạng thái</th>
                    <th>Sự kiện</th>
                  </tr>
                </thead>
                <tbody>
                  {guilds.data.slice(0, 5).map((g) => (
                    <tr key={g.guildId}>
                      <td className="primary-cell">
                        <div className="guild-name">
                          <div className="guild-avatar">
                            {g.guildName.slice(0, 2).toUpperCase()}
                          </div>
                          <div>
                            <Link className="inline-link" to={`/guilds?id=${g.guildId}`}>
                              {g.guildName}
                            </Link>
                            <div className="mono muted small">{g.guildId}</div>
                          </div>
                        </div>
                      </td>
                      <td data-label="Trạng thái">
                        <Badge ok={g.botEnabled} neutral={!g.botEnabled}>
                          {g.botEnabled ? 'Đang bật' : 'Đã tắt'}
                        </Badge>
                      </td>
                      <td className="mono" data-label="Sự kiện">
                        {g.logCount}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : guilds.loading ? (
            <PageSkeleton />
          ) : (
            <EmptyState title="Chưa có máy chủ" description="Mời bot vào Discord để bắt đầu." />
          )}
          <div className="panel-footer">
            <span>{guilds.data?.length || 0} máy chủ được quản lý</span>
            <span>Tự động đồng bộ</span>
          </div>
        </Panel>
        <Panel
          title="Trạng thái dịch vụ"
          className="services"
          description="Các kết nối đang vận hành"
          extra={<Icon name="pulse" />}
        >
          <div className="panel-body">
            <Service
              icon="bot"
              title="Discord Gateway"
              description={s.bot.currentUserTag || 'Đang kết nối'}
              ready={!status.error && s.bot.ready}
            />
            <Service
              icon="music"
              title="Lavalink"
              description={
                s.music.nodeVersion ? `Phiên bản ${s.music.nodeVersion}` : 'Music playback'
              }
              ready={!status.error && s.music.connected}
            />
            <Link className="inline-link" to="/music?tab=diagnostics">
              Chẩn đoán nhạc <Icon name="arrow" size={14} />
            </Link>
          </div>
          <div className="panel-footer">
            <span>Đã hoạt động</span>
            <span>{duration(s.uptimeSeconds)}</span>
          </div>
        </Panel>
        <Panel
          title="Hoạt động gần đây"
          description="Những sự kiện mới nhất từ Discord"
          extra={
            <Link className="inline-link" to="/logs">
              Xem tất cả <Icon name="arrow" size={14} />
            </Link>
          }
        >
          {logs.error ? (
            <ErrorNotice message={logs.error} />
          ) : logs.data?.items.length ? (
            logs.data.items.slice(0, 5).map((l) => (
              <div className="log-row" key={l.id}>
                <div className="log-marker">
                  <Icon name={l.action?.startsWith('VOICE') ? 'music' : 'logs'} size={14} />
                </div>
                <div>
                  <div className="log-text">{l.message}</div>
                  <div className="log-meta">
                    <span>{l.guildName}</span>
                    <span>·</span>
                    <span>{date(l.createdAt)}</span>
                  </div>
                </div>
              </div>
            ))
          ) : (
            <EmptyState
              title="Chưa có hoạt động"
              description="Sự kiện Discord sẽ xuất hiện tại đây."
            />
          )}
        </Panel>
        <Panel
          title="Thông tin vận hành"
          description="Tài nguyên ứng dụng hiện tại"
          extra={<Icon name="code" />}
        >
          <dl className="panel-body">
            <Detail label="Runtime" value={s.runtime} />
            <Detail label="Sự kiện ghi nhận" value={s.logCount} />
            <Detail label="Bộ nhớ sử dụng" value={`${s.memoryMB.toFixed(1)} MB`} />
            <Detail label="Goroutines" value={s.goroutines} />
            <Detail label="Bắt đầu lúc" value={date(s.startedAt)} />
            <Detail label="Múi giờ hiển thị" value="GMT+7" />
          </dl>
        </Panel>
        <Panel
          title="Lệnh dùng nhiều"
          description={`Slash command trong ${days} ngày qua`}
          className="wide"
          extra={
            <Link className="inline-link" to="/music?tab=stats">
              Thống kê <Icon name="arrow" size={14} />
            </Link>
          }
        >
          {stats.error ? (
            <ErrorNotice message={stats.error} />
          ) : (
            <Ranking
              items={(stats.data?.topCommands || []).slice(0, 5).map((c) => ({
                key: c.commandName,
                label: <code>/{c.commandName}</code>,
                value: c.count,
              }))}
              unit="lần"
            />
          )}
        </Panel>
      </div>
      <Footer />
    </>
  );
}
export function DailyChart({ data }: { data: Stats['daily'] }) {
  const max = Math.max(1, ...data.flatMap((d) => [d.commands, d.tracks]));
  const [hover, setHover] = useState('');
  return (
    <div className="trend">
      <div className="bars">
        {data.map((d) => (
          <div
            key={d.day}
            onMouseEnter={() => setHover(`${d.day}: ${d.tracks} bài · ${d.commands} lệnh`)}
            onMouseLeave={() => setHover('')}
          >
            <i style={{ height: `${(100 * d.tracks) / max}%` }} />
            <i style={{ height: `${(100 * d.commands) / max}%` }} />
          </div>
        ))}
      </div>
      <div className="row between muted small">
        <span>{data[0]?.day}</span>
        <span>{data.at(-1)?.day}</span>
      </div>
      <div className="legend">
        {hover || (
          <>
            <span>Bài phát</span>
            <span>Lệnh</span>
          </>
        )}
      </div>
      <details>
        <summary>Xem số liệu</summary>
        <table>
          <thead>
            <tr>
              <th>Ngày</th>
              <th>Bài phát</th>
              <th>Lệnh</th>
            </tr>
          </thead>
          <tbody>
            {data.map((d) => (
              <tr key={d.day}>
                <td>{d.day}</td>
                <td>{d.tracks}</td>
                <td>{d.commands}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </details>
    </div>
  );
}
function Service({
  icon,
  title,
  description,
  ready,
}: {
  icon: string;
  title: string;
  description: string;
  ready: boolean;
}) {
  return (
    <div className="service-row">
      <div className="service-icon">
        <Icon name={icon} />
      </div>
      <div className="spacer">
        <div className="service-title">{title}</div>
        <div className="service-sub">{description}</div>
      </div>
      <Badge ok={ready}>{ready ? 'Kết nối' : 'Chưa sẵn sàng'}</Badge>
    </div>
  );
}
function Detail({ label, value }: { label: string; value: ReactNode }) {
  return (
    <div className="detail-row">
      <dt>{label}</dt>
      <dd className="mono">{value}</dd>
    </div>
  );
}
