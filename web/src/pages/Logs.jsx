import { useCallback, useEffect, useState } from 'react';
import { RefreshCw, ScrollText, Search } from 'lucide-react';
import { api } from '../api.js';
import { formatDateTime } from '../utils.js';
import { EmptyState, ErrorBanner, PageLoader, Spinner, useToast } from '../components/ui.jsx';

const PAGE_SIZE = 100;

const ACTIONS = [
  { value: '', label: 'All actions' },
  { value: 'login', label: 'Admin login' },
  { value: 'login_failed', label: 'Failed login' },
  { value: 'setup_admin', label: 'Admin setup' },
  { value: 'change_password', label: 'Password change' },
  { value: 'create_employee', label: 'Add employee' },
  { value: 'update_employee', label: 'Edit employee' },
  { value: 'deactivate_employee', label: 'Deactivate employee' },
  { value: 'delete_employee', label: 'Delete employee' },
  { value: 'add_punch', label: 'Add punch' },
  { value: 'edit_punch', label: 'Edit punch' },
  { value: 'delete_punch', label: 'Delete punch' },
  { value: 'update_settings', label: 'Settings change' },
  { value: 'device_sync', label: 'Device sync' },
  { value: 'backup', label: 'Backup' },
  { value: 'restore_backup', label: 'Restore backup' },
];

const LABELS = Object.fromEntries(ACTIONS.filter((a) => a.value).map((a) => [a.value, a.label]));

function actionLabel(action) {
  return LABELS[action] || action.replace(/_/g, ' ');
}

export default function LogsPage() {
  const toast = useToast();
  const [logs, setLogs] = useState([]);
  const [total, setTotal] = useState(0);
  const [action, setAction] = useState('');
  const [search, setSearch] = useState('');
  const [debounced, setDebounced] = useState('');
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(search.trim()), 250);
    return () => window.clearTimeout(timer);
  }, [search]);

  const load = useCallback(
    async (offset = 0, append = false) => {
      if (append) setLoadingMore(true);
      else setLoading(true);
      setError('');
      try {
        const result = await api.logs({
          limit: PAGE_SIZE,
          offset,
          search: debounced || undefined,
          action: action || undefined,
        });
        setTotal(result.total || 0);
        setLogs((current) => (append ? [...current, ...(result.logs || [])] : result.logs || []));
      } catch (err) {
        setError(err.message);
      } finally {
        setLoading(false);
        setLoadingMore(false);
      }
    },
    [action, debounced]
  );

  useEffect(() => {
    load(0, false);
  }, [load]);

  const refresh = async () => {
    await load(0, false);
    toast.info('Log list refreshed.');
  };

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">Activity record</div>
          <h1>Logs</h1>
          <p className="page-sub">See who changed what and when: logins, edits to punches, employees, settings and backups.</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn btn-secondary" onClick={refresh} disabled={loading}>
            <RefreshCw size={16} />
            Refresh
          </button>
        </div>
      </header>

      <section className="card filter-card" aria-label="Log filters">
        <div className="filter-row">
          <label className="search-field">
            <Search size={16} />
            <span className="sr-only">Search logs</span>
            <input
              type="search"
              placeholder="Search detail, PIN, action"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
            />
          </label>
          <label className="compact-field">
            <span>Action</span>
            <select value={action} onChange={(event) => setAction(event.target.value)}>
              {ACTIONS.map((item) => (
                <option key={item.value} value={item.value}>
                  {item.label}
                </option>
              ))}
            </select>
          </label>
        </div>
        <div className="filter-foot">
          <span className="chip-label">Newest entries are first.</span>
          <span className="result-count">{total} entries</span>
        </div>
      </section>

      {error ? <ErrorBanner message={error} onRetry={() => load(0, false)} /> : null}

      <section className="card table-card">
        {loading && logs.length === 0 ? (
          <PageLoader label="Loading logs…" />
        ) : logs.length === 0 && !error ? (
          <EmptyState
            icon={ScrollText}
            title="No log entries yet"
            text="Changes to attendance, employees, settings and logins will appear here."
          />
        ) : (
          <div className="table-wrap logs-table">
            <div className="table-head" aria-hidden="true">
              <span>Time</span>
              <span>Action</span>
              <span>By</span>
              <span>Details</span>
            </div>
            {logs.map((entry) => (
              <div className="table-row log-row" key={entry.id}>
                <span data-label="Time">
                  <strong>{formatDateTime(entry.at)}</strong>
                </span>
                <span data-label="Action">
                  <span className="badge badge-slate">{actionLabel(entry.action)}</span>
                </span>
                <span data-label="By">
                  <strong>{entry.actor}</strong>
                  {entry.entity ? <small className="cell-sub">{entry.entity} {entry.entityId}</small> : null}
                </span>
                <span data-label="Details" className="log-details">
                  {entry.details || '—'}
                </span>
              </div>
            ))}
            {logs.length < total ? (
              <div className="load-more-row">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => load(logs.length, true)}
                  disabled={loadingMore}
                >
                  {loadingMore ? <Spinner size={16} /> : null}
                  {loadingMore ? 'Loading…' : `Load more (${total - logs.length} left)`}
                </button>
              </div>
            ) : null}
          </div>
        )}
      </section>
    </div>
  );
}
