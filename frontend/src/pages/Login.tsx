import { useState, type FormEvent } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { motion, useReducedMotion } from 'motion/react';
import { Button, Input, ThemePicker, Icon } from '../components/UI';
import { Eye, EyeOff } from 'lucide-react';
import { save, errorMessage } from '../services/api';
import { useAuth } from '../stores/ui';
export function Login() {
  const [visible, setVisible] = useState(false);
  const [username, setUsername] = useState(''),
    [password, setPassword] = useState(''),
    [error, setError] = useState(''),
    [busy, setBusy] = useState(false);
  const setUser = useAuth((s) => s.setUser),
    navigate = useNavigate(),
    reduce = useReducedMotion();
  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError('');
    try {
      const data = await save<{ username: string }>('/login', { username, password }, 'POST');
      setUser(data.username);
      navigate('/dashboard', { replace: true });
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <main className="login-page">
      <header className="login-bar">
        <Link reloadDocument to="/" className="login-home-link m3-ripple">
          <Icon name="back" size={20} />
          Về trang chủ
        </Link>
        <div className="login-theme">
          <ThemePicker compact />
        </div>
      </header>
      <div className="login-layout">
        <motion.form
          className="login-form"
          onSubmit={submit}
          initial={{ opacity: 0, y: reduce ? 0 : 16 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: reduce ? 0.01 : 0.4, ease: [0.2, 0, 0, 1] }}
        >
          <img src="/assets/favicon.svg" width="42" height="42" alt="Discord Control" />
          <h1>Chào mừng trở lại</h1>
          <p className="description">Đăng nhập để quản lý hệ thống Discord của bạn.</p>
          {error && (
            <div className="notice error" role="alert">
              <Icon name="error" />
              <span>{error}</span>
            </div>
          )}
          <Input
            label="Tên đăng nhập"
            name="username"
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            autoComplete="username"
            placeholder="Nhập tên đăng nhập"
            required
            autoFocus
          />
          <Input
            label="Mật khẩu"
            name="password"
            type={visible ? 'text' : 'password'}
            rightElement={
              <button
                className="icon-btn reveal"
                type="button"
                aria-label={visible ? 'Ẩn mật khẩu' : 'Hiện mật khẩu'}
                onClick={() => setVisible(!visible)}
              >
                {visible ? <EyeOff size={18} /> : <Eye size={18} />}
              </button>
            }
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoComplete="current-password"
            placeholder="Nhập mật khẩu"
            required
          />
          <Button fullWidth loading={busy} type="submit">
            Đăng nhập <Icon name="arrow" size={18} />
          </Button>
          <p className="login-hint">
            <Icon name="shield" size={16} /> Phiên đăng nhập được bảo vệ trên thiết bị này.
          </p>
        </motion.form>
      </div>
    </main>
  );
}
