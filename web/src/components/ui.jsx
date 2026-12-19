import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
} from 'react';
import {
  AlertCircle,
  CheckCircle2,
  Info,
  Inbox,
  Loader2,
  RefreshCw,
  X,
} from 'lucide-react';
import { api } from '../api.js';
import { avatarTone, initials, statusMeta } from '../utils.js';

/* -------------------------------------------------------------------------- */
/* Toasts                                                                     */
/* -------------------------------------------------------------------------- */

const ToastContext = createContext(null);

export function useToast() {
  return useContext(ToastContext) || { success: () => {}, error: () => {}, info: () => {} };
}

export function ToastProvider({ children }) {
  const [toasts, setToasts] = useState([]);

  const remove = useCallback((id) => {
    setToasts((items) => items.filter((item) => item.id !== id));
  }, []);

  const push = useCallback(
    (message, tone) => {
      const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      setToasts((items) => [...items.slice(-2), { id, message, tone }]);
      window.setTimeout(() => remove(id), tone === 'error' ? 6500 : 3800);
    },
    [remove]
  );

  const value = useMemo(
    () => ({
      success: (message) => push(message, 'success'),
      error: (message) => push(message, 'error'),
      info: (message) => push(message, 'info'),
    }),
    [push]
  );

  return (
    <ToastContext.Provider value={value}>
      {children}
      <div className="toast-stack" aria-live="polite" role="status">
        {toasts.map((toast) => {
          const Icon = toast.tone === 'error' ? AlertCircle : toast.tone === 'info' ? Info : CheckCircle2;
          return (
            <div key={toast.id} className={`toast toast-${toast.tone}`}>
              <Icon size={18} />
              <span>{toast.message}</span>
              <button type="button" className="toast-close" onClick={() => remove(toast.id)} aria-label="Dismiss">
                <X size={15} />
              </button>
            </div>
          );
        })}
      </div>
    </ToastContext.Provider>
  );
}

/* -------------------------------------------------------------------------- */
/* Small display pieces                                                       */
/* -------------------------------------------------------------------------- */

export function Avatar({ name, size = 'md' }) {
  return (
    <span className={`avatar avatar-${size} tone-${avatarTone(name || '')}`} aria-hidden="true">
      {initials(name)}
    </span>
  );
}

export function StatusBadge({ status }) {
  const meta = statusMeta(status);
  return <span className={`badge badge-${meta.tone}`}>{meta.label}</span>;
}

export function Spinner({ size = 18 }) {
  return <Loader2 size={size} className="spin" aria-hidden="true" />;
}

export function PageLoader({ label = 'Loading…' }) {
  return (
    <div className="page-loader" role="status">
      <Spinner size={24} />
      <span>{label}</span>
    </div>
  );
}

export function EmptyState({ icon: Icon = Inbox, title, text, children }) {
  return (
    <div className="empty-state">
      <span className="empty-icon">
        <Icon size={24} />
      </span>
      <h3>{title}</h3>
      {text ? <p>{text}</p> : null}
      {children ? <div className="empty-actions">{children}</div> : null}
    </div>
  );
}

export function ErrorBanner({ message, onRetry }) {
  return (
    <div className="alert alert-error" role="alert">
      <AlertCircle size={18} />
      <div className="alert-body">
        <strong>Something needs attention</strong>
        <span>{message}</span>
      </div>
      {onRetry ? (
        <button type="button" className="btn btn-secondary btn-sm" onClick={onRetry}>
          Try again
        </button>
      ) : null}
    </div>
  );
}

export function Notice({ tone = 'info', children }) {
  const Icon = tone === 'success' ? CheckCircle2 : tone === 'error' ? AlertCircle : Info;
  return (
    <div className={`alert alert-${tone}`} role={tone === 'error' ? 'alert' : undefined}>
      <Icon size={18} />
      <div className="alert-body">{children}</div>
    </div>
  );
}

export function Toggle({ checked, onChange, label, disabled = false }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className={`toggle ${checked ? 'is-on' : ''}`}
      onClick={() => onChange(!checked)}
    >
      <span className="toggle-knob" />
    </button>
  );
}

/* -------------------------------------------------------------------------- */
/* Modal                                                                      */
/* -------------------------------------------------------------------------- */

export function Modal({ title, subtitle, onClose, children, footer, size = 'md' }) {
  useEffect(() => {
    const onKeyDown = (event) => {
      if (event.key === 'Escape') onClose?.();
    };
    document.addEventListener('keydown', onKeyDown);
    const previous = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    return () => {
      document.removeEventListener('keydown', onKeyDown);
      document.body.style.overflow = previous;
    };
  }, [onClose]);

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose?.();
      }}
    >
      <section className={`modal modal-${size}`} role="dialog" aria-modal="true" aria-label={title}>
        <header className="modal-head">
          <div>
            <h2>{title}</h2>
            {subtitle ? <p>{subtitle}</p> : null}
          </div>
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Close">
            <X size={19} />
          </button>
        </header>
        <div className="modal-body">{children}</div>
        {footer ? <footer className="modal-foot">{footer}</footer> : null}
      </section>
    </div>
  );
}

/* -------------------------------------------------------------------------- */
/* Shared sync button                                                         */
/* -------------------------------------------------------------------------- */

export function SyncButton({ onSynced, label = 'Sync now', className = '', iconOnly = false }) {
  const [busy, setBusy] = useState(false);
  const toast = useToast();

  const handleSync = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const result = await api.syncDevice();
      toast.success(result.message);
      onSynced?.(result, null);
    } catch (error) {
      toast.error(error.message);
      onSynced?.(null, error);
    } finally {
      setBusy(false);
    }
  };

  return (
    <button
      type="button"
      className={`btn btn-primary ${className}`}
      onClick={handleSync}
      disabled={busy}
      aria-label={busy ? 'Syncing device' : label}
    >
      {busy ? <Spinner size={16} /> : <RefreshCw size={16} />}
      {iconOnly ? null : <span>{busy ? 'Syncing…' : label}</span>}
    </button>
  );
}
