import { Component, lazy, Suspense, type ErrorInfo, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import '@fontsource/be-vietnam-pro/400.css';
import '@fontsource/be-vietnam-pro/600.css';
import '@fontsource/be-vietnam-pro/800.css';
import { Home } from './pages/Home';

// The public page needs neither the admin router nor its authenticated API resources.
const Admin = lazy(() => import('./Admin').then((module) => module.loadAdmin()));

class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error('UI render error', error.message, info.componentStack);
  }
  render() {
    return this.state.failed ? (
      <div className="boot">
        <div>
          <h2>Không thể hiển thị giao diện</h2>
          <p>Vui lòng tải lại trang để khôi phục.</p>
          <button className="btn btn-secondary" onClick={() => location.reload()}>
            Tải lại
          </button>
        </div>
      </div>
    ) : (
      this.props.children
    );
  }
}

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary>
    <Suspense
      fallback={
        <div className="boot" role="status">
          Đang tải…
        </div>
      }
    >
      {location.pathname === '/' ? <Home /> : <Admin />}
    </Suspense>
  </ErrorBoundary>,
);
