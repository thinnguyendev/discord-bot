import { useEffect, useRef, useState } from 'react';
import { Link, Outlet, useLocation, useNavigate } from 'react-router-dom';
import { Search, Ellipsis, Moon, Sun, PanelLeft, X } from 'lucide-react';
import { normalize } from '../services/commands';
import { MiniPlayer } from './MiniPlayer';
import { AnimatePresence, motion, useReducedMotion } from 'motion/react';
import { Icon } from './UI';
import { ThemeSegments } from './M3';
import { api, errorMessage, type Guild, type Status } from '../services/api';
import { useResource } from '../services/useResource';
import { useAuth, useUI } from '../stores/ui';
const navigation = [
  { path: '/dashboard', icon: 'grid', label: 'Tổng quan', short: 'Tổng quan' },
  { path: '/guilds', icon: 'server', label: 'Máy chủ Discord', short: 'Máy chủ' },
  { path: '/music', icon: 'music', label: 'Âm nhạc', short: 'Âm nhạc' },
  { path: '/logs', icon: 'logs', label: 'Nhật ký hệ thống', short: 'Nhật ký' },
  { path: '/settings?tab=schedules', icon: 'clock', label: 'Lịch gửi', short: 'Lịch gửi' },
  { path: '/music?tab=stats', icon: 'chart', label: 'Thống kê', short: 'Thống kê' },
  { path: '/settings', icon: 'settings', label: 'Cài đặt', short: 'Cài đặt' },
];
export function Brand({ href = '/dashboard' }: { href?: string }) {
  return (
    <Link to={href} className="brand">
      <img width="30" height="30" src="/assets/favicon.svg" alt="" />
      <span className="brand-label">Discord Control</span>
    </Link>
  );
}
function Launcher({ more, close }: { more: boolean; close: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [query, search] = useState('');
  const guilds = useResource<Guild[]>(more ? '' : '/guilds');
  const navigate = useNavigate();
  const targets = [
    ...navigation.slice(more ? 4 : 0),
    { label: 'Tài khoản', path: '/settings?tab=account', icon: 'account' },
    { label: 'YouTube', path: '/settings?tab=youtube', icon: 'music' },
    { label: 'Chẩn đoán nhạc', path: '/music?tab=diagnostics', icon: 'pulse' },
    { label: 'Thêm bài hát', path: '/music?add=1', icon: 'plus' },
    { label: 'Tạo lịch gửi', path: '/settings?tab=schedules&new=1', icon: 'plus' },
    ...(guilds.data ?? []).map((g) => ({
      label: `${g.guildName} · ${g.guildId}`,
      path: `/guilds?id=${g.guildId}`,
      icon: 'server',
    })),
  ].filter((item) => normalize(item.label).includes(normalize(query)));
  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  function go(path: string) {
    close();
    navigate(path);
  }
  return (
    <dialog
      className={`launcher ${more ? 'more' : ''}`}
      ref={ref}
      onCancel={close}
      aria-label={more ? 'Thêm' : 'Tìm kiếm nhanh'}
      onClick={(e) => {
        if (e.target === ref.current) close();
      }}
      onKeyDown={(e) => {
        const buttons = Array.from(ref.current!.querySelectorAll<HTMLButtonElement>('.target'));
        const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault();
          buttons[
            (index + (e.key === 'ArrowDown' ? 1 : index < 0 ? 0 : -1) + buttons.length) %
              buttons.length
          ]?.focus();
        }
        if (e.key === 'Enter' && e.target instanceof HTMLInputElement && targets.length) {
          e.preventDefault();
          go(targets[0].path);
        }
      }}
    >
      <div>
        <div className="row">
          {more ? (
            <strong className="spacer">Thêm</strong>
          ) : (
            <>
              <Search size={18} />
              <input
                aria-label="Tìm kiếm nhanh"
                placeholder="Tìm trang, máy chủ, thao tác…"
                value={query}
                onChange={(e) => search(e.target.value)}
              />
            </>
          )}
          <button className="icon-btn" aria-label="Đóng" onClick={close}>
            <X size={18} />
          </button>
        </div>
        {targets.map((t) => (
          <button key={t.path} className="target" onClick={() => go(t.path)}>
            <Icon name={t.icon} size={17} />
            {t.label}
          </button>
        ))}
        {!targets.length && <p>Không tìm thấy kết quả.</p>}
      </div>
    </dialog>
  );
}
function AccountMenu({
  username,
  ready,
  onLogout,
}: {
  username: string | null;
  ready: boolean;
  onLogout: () => void;
}) {
  const [open, setOpen] = useState(false),
    reduce = useReducedMotion();
  const [density, setDensity] = useState(localStorage.getItem('pulse-density') || 'auto');
  useEffect(() => {
    document.documentElement.dataset.density = density;
  }, [density]);
  const root = useRef<HTMLDivElement>(null),
    trigger = useRef<HTMLButtonElement>(null),
    menu = useRef<HTMLDivElement>(null);
  const location = useLocation();
  useEffect(() => setOpen(false), [location.pathname, location.search]);
  useEffect(() => {
    if (!open) return;
    menu.current?.querySelector<HTMLElement>('[role=menuitem]')?.focus();
    const outside = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    const keys = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLSelectElement) return;
      if (e.key === 'Escape') {
        setOpen(false);
        trigger.current?.focus();
      }
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      const items = [...(menu.current?.querySelectorAll<HTMLElement>('[role=menuitem]') || [])];
      const index = items.indexOf(document.activeElement as HTMLElement);
      if (!items.length) return;
      e.preventDefault();
      items[(index + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length].focus();
    };
    document.addEventListener('pointerdown', outside);
    document.addEventListener('keydown', keys);
    return () => {
      document.removeEventListener('pointerdown', outside);
      document.removeEventListener('keydown', keys);
    };
  }, [open]);
  const initial = username?.slice(0, 1).toUpperCase() || '?';
  return (
    <div className="account-menu" ref={root}>
      <button
        ref={trigger}
        type="button"
        className="avatar-button m3-ripple"
        aria-label="Tài khoản và tùy chọn"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
      >
        <span className="avatar">{initial}</span>
      </button>
      <AnimatePresence>
        {open && (
          <motion.div
            ref={menu}
            role="menu"
            aria-label="Tài khoản"
            className="m3-menu"
            initial={{ opacity: 0, y: reduce ? 0 : -8, scale: reduce ? 1 : 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: reduce ? 0 : -4 }}
            transition={{ duration: reduce ? 0.01 : 0.18, ease: [0.2, 0, 0, 1] }}
          >
            <div className="m3-menu-header">
              <span className="avatar large">{initial}</span>
              <div>
                <strong>{username}</strong>
                <span>Quản trị viên · {window.location.hostname}</span>
              </div>
            </div>
            <div className={`m3-menu-status ${ready ? 'ok' : ''}`}>
              <i className="dot" />
              {ready ? 'Hệ thống trực tuyến' : 'Bot chưa kết nối'}
            </div>
            <div className="m3-menu-section">
              <span className="m3-label">Giao diện</span>
              <ThemeSegments />
              <label className="density">
                Mật độ
                <select
                  value={density}
                  onChange={(e) => {
                    setDensity(e.target.value);
                    localStorage.setItem('pulse-density', e.target.value);
                  }}
                >
                  <option value="auto">Tự động</option>
                  <option value="compact">Gọn</option>
                  <option value="roomy">Thoáng</option>
                </select>
              </label>
            </div>
            <div className="m3-menu-divider" />
            <Link role="menuitem" className="m3-menu-item m3-ripple" to="/settings?tab=account">
              <Icon name="account" />
              Tài khoản quản trị
            </Link>
            <a role="menuitem" className="m3-menu-item m3-ripple" href="/">
              <Icon name="home" />
              Trang chủ công khai
            </a>
            <button
              role="menuitem"
              type="button"
              className="m3-menu-item m3-ripple"
              onClick={onLogout}
            >
              <Icon name="logout" />
              Đăng xuất
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
export function Shell() {
  const location = useLocation(),
    navigate = useNavigate(),
    reduce = useReducedMotion();
  const username = useAuth((s) => s.username),
    setUser = useAuth((s) => s.setUser);
  const collapsed = useUI((s) => s.collapsed),
    toggleSidebar = useUI((s) => s.toggleSidebar),
    notify = useUI((s) => s.notify);
  const [scrolled, setScrolled] = useState(false);
  const [preferred, setPreferred] = useState('');
  const status = useResource<Status>('/status', 15000);
  const ready = !status.error && !!status.data?.bot.ready;
  const tab = new URLSearchParams(location.search).get('tab');
  const current =
    navigation.find((n) => n.path === `${location.pathname}?tab=${tab}`) ||
    navigation.find((n) => n.path === location.pathname) ||
    navigation[0];
  const [launcher, setLauncher] = useState<'' | 'more' | 'search'>('');
  const { theme, setTheme } = useUI();
  const dark =
    theme === 'dark' || (theme === 'auto' && matchMedia('(prefers-color-scheme: dark)').matches);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        if (!document.querySelector('[role=dialog]')) setLauncher((v) => (v ? '' : 'search'));
      }
    };
    document.addEventListener('keydown', key);
    return () => document.removeEventListener('keydown', key);
  }, []);
  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 4);
    onScroll();
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => window.removeEventListener('scroll', onScroll);
  }, []);
  useEffect(() => {
    window.scrollTo({ top: 0 });
  }, [location.pathname, tab]);
  async function logout() {
    try {
      await api('/logout', { method: 'POST' });
      setUser(null);
      navigate('/login', { replace: true });
    } catch (e) {
      notify(errorMessage(e), true);
    }
  }
  const indicator = reduce
    ? { duration: 0 }
    : { type: 'spring' as const, stiffness: 430, damping: 38 };
  return (
    <div className={`app-frame ${collapsed ? 'sidebar-collapsed' : ''}`}>
      <a className="m3-skip" href="#content">
        Bỏ qua điều hướng
      </a>
      <aside className="sidebar" id="sidebar">
        <div className="sidebar-top">
          <Brand />
        </div>
        <nav aria-label="Điều hướng chính" className="nav-list">
          {navigation.map((n) => {
            const active = current === n;
            return (
              <Link
                key={n.path}
                to={n.path}
                aria-label={n.label}
                aria-current={active ? 'page' : undefined}
                title={n.label}
                className={`nav-link m3-ripple ${active ? 'active' : ''}`}
              >
                <span className="nav-icon">
                  {active && (
                    <motion.span
                      className="active-nav-surface"
                      layoutId="active-navigation"
                      transition={indicator}
                    />
                  )}
                  <Icon name={n.icon} size={18} />
                </span>
                <span className="nav-label">{n.label}</span>
                <span className="nav-short" aria-hidden="true">
                  {n.short}
                </span>
              </Link>
            );
          })}
        </nav>
        <div className="sidebar-bottom">
          <Link className="row" to="/settings?tab=account" title="Tài khoản">
            <span className="avatar">{username?.[0]?.toUpperCase()}</span>
            <span className="nav-label">{username}</span>
          </Link>
        </div>
      </aside>
      <div className="shell-main">
        <header className={`topbar ${scrolled ? 'scrolled' : ''}`}>
          <button
            className="icon-btn sidebar-collapse"
            onClick={toggleSidebar}
            aria-label={collapsed ? 'Mở rộng sidebar' : 'Thu gọn sidebar'}
          >
            <PanelLeft size={18} />
          </button>
          <div className="topbar-brand">
            <Brand />
          </div>
          <div className="topbar-title">
            <span>Discord</span>
            <Icon name="chevron" size={16} />
            <strong>Quản trị</strong>
          </div>
          <div className="top-tools">
            <button
              className="quick"
              onClick={() => setLauncher('search')}
              aria-label="Tìm kiếm nhanh"
            >
              <Search size={17} />
              <span>Tìm kiếm…</span>
              <kbd>Ctrl K</kbd>
            </button>
            <span className={`status-chip ${ready ? 'ok' : ''}`}>
              <i className="dot" />
              <span>{ready ? 'Trực tuyến' : status.error ? 'Mất kết nối' : 'Chờ bot'}</span>
            </span>
            <div className="topbar-theme">
              <button
                className="icon-btn"
                aria-label="Đổi giao diện"
                onClick={() => setTheme(dark ? 'white' : 'dark')}
              >
                {dark ? <Sun size={18} /> : <Moon size={18} />}
              </button>
            </div>
            <AccountMenu username={username} ready={ready} onLogout={logout} />
          </div>
        </header>
        <main className="content" id="content" tabIndex={-1}>
          {status.error && location.pathname !== '/dashboard' && (
            <div className="notice error" role="alert">
              Không cập nhật được trạng thái: {status.error}
            </div>
          )}
          <motion.div
            key={location.pathname}
            initial={{ opacity: 0, y: reduce ? 0 : 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: reduce ? 0 : 0.2, ease: [0.2, 0, 0, 1] }}
          >
            <Outlet context={{ ...status, preferred, setPreferred }} />
          </motion.div>
        </main>
      </div>
      <nav className="bottom-nav" aria-label="Điều hướng nhanh">
        {navigation.slice(0, 4).map((n) => {
          const active = current === n;
          return (
            <Link
              aria-current={active ? 'page' : undefined}
              key={n.path}
              to={n.path}
              aria-label={n.label}
              className={`bottom-nav-item ${active ? 'active' : ''}`}
            >
              <span className="nav-icon m3-ripple">
                {active && (
                  <motion.span
                    className="active-nav-surface"
                    layoutId="active-bottom-navigation"
                    transition={indicator}
                  />
                )}
                <Icon name={n.icon} size={24} />
              </span>
              <span className="bottom-nav-label">{n.short}</span>
            </Link>
          );
        })}
        <button
          className={`bottom-nav-item ${navigation.indexOf(current) > 3 ? 'active' : ''}`}
          onClick={() => setLauncher('more')}
        >
          <span className="nav-icon">
            <Ellipsis />
          </span>
          <span className="bottom-nav-label">Thêm</span>
        </button>
      </nav>
      {launcher && <Launcher more={launcher === 'more'} close={() => setLauncher('')} />}
      {status.data?.music.connected &&
        !status.error &&
        location.pathname !== '/settings' &&
        (location.pathname !== '/music' || tab) && (
          <MiniPlayer preferred={preferred} sessions={status.data.music.sessions || []} />
        )}
    </div>
  );
}
