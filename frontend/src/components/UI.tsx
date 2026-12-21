import { useEffect, useId, useRef, type ReactNode } from 'react';
import { motion, AnimatePresence, useReducedMotion } from 'motion/react';
import {
  Activity,
  AudioLines,
  Bot,
  ChartColumn,
  CalendarDays,
  ChevronRight,
  CircleAlert,
  CircleUser,
  FileText,
  House,
  LayoutDashboard,
  ListMusic,
  LogOut,
  Music2,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Server,
  Settings,
  Trash2,
  X,
  type LucideIcon,
} from 'lucide-react';
import {
  Select,
  Button,
  Input,
  Card,
  EmptyState,
  Modal,
  ToggleSwitch,
  Skeleton,
} from '@tnvn/cli-ui';
import { useUI } from '../stores/ui';
import { Glyph, ThemeSegments, isIconName, type IconName } from './M3';
export { Select, Button, Input, Card, EmptyState, Modal, ToggleSwitch, Skeleton };
const aliases: Record<string, IconName> = {
  grid: 'dashboard',
  arrow: 'chevron',
  clock: 'schedule',
  pulse: 'insights',
};
const symbols: Record<string, LucideIcon> = {
  grid: LayoutDashboard,
  server: Server,
  music: Music2,
  logs: FileText,
  clock: CalendarDays,
  chart: ChartColumn,
  settings: Settings,
  pulse: Activity,
  refresh: RefreshCw,
  search: Search,
  account: CircleUser,
  logout: LogOut,
  home: House,
  arrow: ChevronRight,
  chevron: ChevronRight,
  edit: Pencil,
  trash: Trash2,
  close: X,
  bot: Bot,
  queue: ListMusic,
  headphones: AudioLines,
  error: CircleAlert,
  plus: Plus,
};
export function Icon({ name, size = 20 }: { name: string; size?: number }) {
  const Symbol = symbols[name];
  if (Symbol) return <Symbol size={size} aria-hidden />;
  const glyph = aliases[name] ?? (isIconName(name) ? name : 'bot');
  return <Glyph name={glyph} size={size} />;
}
export function Badge({
  children,
  ok,
  neutral = false,
}: {
  children: ReactNode;
  ok?: boolean;
  neutral?: boolean;
}) {
  return (
    <span className={`badge ${neutral ? '' : ok ? 'ok' : 'error'}`}>
      <i className="dot" />
      {children}
    </span>
  );
}
export const date = (v?: string | null) =>
  v
    ? new Intl.DateTimeFormat('vi-VN', {
        timeZone: 'Asia/Ho_Chi_Minh',
        day: '2-digit',
        month: '2-digit',
        year: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
      }).format(new Date(v))
    : '—';
export function duration(s = 0) {
  return s >= 86400
    ? `${Math.floor(s / 86400)} ngày ${Math.floor((s % 86400) / 3600)} giờ`
    : s >= 3600
      ? `${Math.floor(s / 3600)} giờ ${Math.floor((s % 3600) / 60)} phút`
      : `${Math.floor(s / 60)} phút ${Math.floor(s % 60)} giây`;
}
export const trackTime = (ms = 0) =>
  `${Math.floor(ms / 60000)}:${String(Math.floor((ms % 60000) / 1000)).padStart(2, '0')}`;
export function ThemePicker({ compact = false }: { compact?: boolean }) {
  return <ThemeSegments compact={compact} />;
}
export function Heading({
  title,
  description,
  action,
}: {
  title: string;
  description: string;
  action?: ReactNode;
}) {
  return (
    <div className="page-heading">
      <div className="page-heading-text">
        <h1>{title}</h1>
        <p className="description">{description}</p>
      </div>
      {action && <div className="page-actions">{action}</div>}
    </div>
  );
}
export function Refresh({ onClick }: { onClick: () => void }) {
  return (
    <Button variant="secondary" aria-label="Làm mới" onClick={onClick}>
      <Icon name="refresh" size={18} />
      <span className="refresh-label">Làm mới</span>
    </Button>
  );
}
export function Footer() {
  return (
    <footer className="footer">
      <span>Discord Control / {location.hostname}</span>
      <span>Múi giờ GMT+7</span>
    </footer>
  );
}
export function ErrorNotice({ message, retry }: { message: string; retry?: () => void }) {
  return (
    <div role="alert" className="notice error">
      <Icon name="error" />
      <span className="spacer">{message}</span>
      {retry && (
        <Button variant="ghost" onClick={retry}>
          Thử lại
        </Button>
      )}
    </div>
  );
}
export function PageSkeleton() {
  return (
    <div aria-label="Đang tải dữ liệu" className="stack">
      <div className="stats">
        {[0, 1, 2, 3].map((n) => (
          <Skeleton key={n} height={132} />
        ))}
      </div>
      <Skeleton height={260} />
    </div>
  );
}
export function Panel({
  title,
  description,
  extra,
  children,
  className = '',
}: {
  title?: string;
  description?: string;
  extra?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <Card
      className={`panel-card ${className}`}
      title={
        title && (
          <div>
            <h2>{title}</h2>
            {description && <p className="small muted">{description}</p>}
          </div>
        )
      }
      extra={extra}
    >
      {children}
    </Card>
  );
}
export function Textarea({
  label,
  name,
  value,
  onChange,
  hint,
  required = false,
  maxLength,
}: {
  label: string;
  name: string;
  value: string;
  onChange: (s: string) => void;
  hint?: string;
  required?: boolean;
  maxLength?: number;
}) {
  const id = useId();
  return (
    <div className="form-group">
      <label htmlFor={id}>{label}</label>
      <textarea
        id={id}
        name={name}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        required={required}
        maxLength={maxLength}
        aria-describedby={hint ? id + '-hint' : undefined}
      />
      {hint && (
        <div id={id + '-hint'} className="hint">
          {hint}
        </div>
      )}
    </div>
  );
}
export function Tabs({
  items,
  value,
  onChange,
}: {
  items: { value: string; label: string }[];
  value: string;
  onChange: (v: string) => void;
}) {
  const reduce = useReducedMotion();
  const id = useId();
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const tab = list.current?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (tab && list.current && list.current.scrollWidth > list.current.clientWidth)
      list.current.scrollTo({
        left: tab.offsetLeft - (list.current.clientWidth - tab.offsetWidth) / 2,
        behavior: reduce ? 'auto' : 'smooth',
      });
  }, [value, reduce]);
  return (
    <div className="tabs" role="tablist" ref={list}>
      {items.map((item, index) => (
        <button
          type="button"
          key={item.value}
          role="tab"
          aria-selected={value === item.value}
          tabIndex={value === item.value ? 0 : -1}
          onKeyDown={(e) => {
            const next = (
              {
                ArrowRight: index + 1,
                ArrowLeft: index - 1,
                ArrowDown: index + 1,
                ArrowUp: index - 1,
                Home: 0,
                End: items.length - 1,
              } as Record<string, number>
            )[e.key];
            if (next === undefined) return;
            e.preventDefault();
            const i = (next + items.length) % items.length;
            list.current?.querySelectorAll('button')[i]?.focus();
            onChange(items[i].value);
          }}
          className={`tab m3-ripple ${value === item.value ? 'active' : ''}`}
          onClick={() => onChange(item.value)}
        >
          <span className="tab-label">
            {item.label}
            {value === item.value && (
              <motion.span
                className="tab-indicator"
                layoutId={id}
                transition={
                  reduce ? { duration: 0 } : { type: 'spring', stiffness: 450, damping: 38 }
                }
              />
            )}
          </span>
        </button>
      ))}
    </div>
  );
}
export function Toasts() {
  const toasts = useUI((s) => s.toasts),
    dismiss = useUI((s) => s.dismiss);
  const reduce = useReducedMotion();
  return (
    <div className="toast-stack" aria-live="polite">
      <AnimatePresence>
        {toasts.map((t) => (
          <motion.div
            key={t.id}
            className={`toast ${t.error ? 'error' : ''}`}
            initial={{ opacity: 0, y: reduce ? 0 : 12, scale: reduce ? 1 : 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: reduce ? 0 : 8 }}
            transition={{ duration: 0.18 }}
          >
            <Icon name={t.error ? 'error' : 'check'} />
            <span>{t.message}</span>
            <button className="m3-ripple" onClick={() => dismiss(t.id)} aria-label="Đóng thông báo">
              <Icon name="close" size={18} />
            </button>
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}

export function Ranking({
  items,
  unit,
}: {
  items: { key: string; label: ReactNode; sub?: string; value: number }[];
  unit: string;
}) {
  const max = Math.max(1, ...items.map((i) => i.value));
  if (!items.length)
    return (
      <EmptyState title="Chưa có dữ liệu" description="Dữ liệu sẽ xuất hiện khi có hoạt động." />
    );
  return (
    <ol className="ranking">
      {items.map((item, index) => (
        <li key={item.key + index}>
          <span className="ranking-index">{index + 1}</span>
          <div className="ranking-body">
            <div className="ranking-label">
              <span>{item.label}</span>
              <strong>
                {item.value} {unit}
              </strong>
            </div>
            {item.sub && <div className="small muted">{item.sub}</div>}
            <div className="ranking-bar">
              <i style={{ width: `${(item.value / max) * 100}%` }} />
            </div>
          </div>
        </li>
      ))}
    </ol>
  );
}
