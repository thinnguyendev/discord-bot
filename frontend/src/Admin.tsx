import { lazy, Suspense } from 'react';
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import { MotionConfig } from 'motion/react';
import i18next from 'i18next';
import { initReactI18next } from 'react-i18next';
import '@fontsource/be-vietnam-pro/500.css';
import '@fontsource/be-vietnam-pro/700.css';
import '@fontsource-variable/jetbrains-mono';
import './styles/main.scss';
import './styles/pulse.scss';
import { Toasts } from './components/UI';
import { addRipple } from './components/M3';
import { api } from './services/api';
import { useAuth } from './stores/ui';
const Shell = lazy(() => import('./components/Shell').then((m) => ({ default: m.Shell })));
const Login = lazy(() => import('./pages/Login').then((m) => ({ default: m.Login })));
const Dashboard = lazy(() => import('./pages/Dashboard').then((m) => ({ default: m.Dashboard })));
const Guilds = lazy(() => import('./pages/Guilds').then((m) => ({ default: m.Guilds })));
const Music = lazy(() => import('./pages/Music').then((m) => ({ default: m.Music })));
const Logs = lazy(() => import('./pages/Logs').then((m) => ({ default: m.Logs })));
const Settings = lazy(() => import('./pages/Settings').then((m) => ({ default: m.Settings })));
void i18next.use(initReactI18next).init({
  lng: 'vi',
  fallbackLng: 'vi',
  resources: {
    vi: {
      translation: {
        common: { close: 'Đóng', cancel: 'Hủy', save: 'Lưu', loading: 'Đang tải…' },
      },
    },
  },
  interpolation: { escapeValue: false },
});
function Protected() {
  const username = useAuth((s) => s.username);
  return username ? <Shell /> : <Navigate to="/login" replace />;
}
function Application() {
  const username = useAuth((s) => s.username);
  return (
    <MotionConfig reducedMotion="user">
      <BrowserRouter>
        <Suspense
          fallback={
            <div className="boot" role="status">
              Đang tải…
            </div>
          }
        >
          <Routes>
            <Route
              path="/login"
              element={username ? <Navigate to="/dashboard" replace /> : <Login />}
            />
            <Route element={<Protected />}>
              <Route path="/dashboard" element={<Dashboard />} />
              <Route path="/guilds" element={<Guilds />} />
              <Route path="/music" element={<Music />} />
              <Route path="/logs" element={<Logs />} />
              <Route path="/settings" element={<Settings />} />
            </Route>
            <Route path="*" element={<Navigate to="/dashboard" replace />} />
          </Routes>
        </Suspense>
        <Toasts />
      </BrowserRouter>
    </MotionConfig>
  );
}
document.addEventListener('pointerdown', addRipple, { passive: true });
window.addEventListener('session-expired', () => useAuth.getState().setUser(null));
export async function loadAdmin() {
  if (location.pathname !== '/login') {
    try {
      const user = await api<{ username: string }>('/me');
      useAuth.getState().setUser(user.username);
    } catch {
      useAuth.getState().setUser(null);
    }
  }
  return { default: Application };
}
