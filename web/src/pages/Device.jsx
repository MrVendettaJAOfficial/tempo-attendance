import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  AlertCircle,
  Check,
  Cpu,
  Database,
  Download,
  HardDriveDownload,
  Info,
  KeyRound,
  RefreshCw,
  RotateCcw,
  Save,
  ShieldCheck,
  Smartphone,
  Wifi,
} from 'lucide-react';
import { api } from '../api.js';
import {
  DAY_SHORT,
  formatDateTime,
  formatTime,
  timeAgo,
} from '../utils.js';
import {
  ErrorBanner,
  Notice,
  PageLoader,
  Spinner,
  Toggle,
  useToast,
} from '../components/ui.jsx';

const WORKDAY_ORDER = [1, 2, 3, 4, 5, 6, 0];
const SYNC_INTERVALS = [1, 2, 5, 10, 15, 30, 60];

function draftFromSettings(settings) {
  return {
    deviceIp: settings.deviceIp || '',
    devicePort: String(settings.devicePort ?? 4370),
    commKey: String(settings.commKey ?? 0),
    timeoutSeconds: String(settings.timeoutSeconds ?? 10),
    autoSync: Boolean(settings.autoSync),
    syncIntervalMinutes: String(settings.syncIntervalMinutes ?? 5),
    workdayStart: settings.workdayStart || '09:00',
    lateAfter: settings.lateAfter || '09:15',
    workdayEnd: settings.workdayEnd || '18:00',
    workdays: [...(settings.workdays || [1, 2, 3, 4, 5])].sort((a, b) => a - b),
    requiredHours: String((settings.requiredMinutes ?? 480) / 60),
    hourlyRate: String(settings.hourlyRate ?? 0),
    overtimeRate: String(settings.overtimeRate ?? 0),
    currency: settings.currency || 'USD',
    backupEnabled: Boolean(settings.backupEnabled),
    backupInterval: settings.backupInterval || 'daily',
    backupKeep: String(settings.backupKeep ?? 14),
  };
}

function payloadFromDraft(draft) {
  const numbers = {
    devicePort: Number(draft.devicePort),
    commKey: Number(draft.commKey),
    timeoutSeconds: Number(draft.timeoutSeconds),
    syncIntervalMinutes: Number(draft.syncIntervalMinutes),
    requiredMinutes: Math.round(Number(draft.requiredHours) * 60),
    hourlyRate: Number(draft.hourlyRate),
    overtimeRate: Number(draft.overtimeRate),
    backupKeep: Math.round(Number(draft.backupKeep)),
  };
  if (Object.values(numbers).some((value) => !Number.isFinite(value))) {
    throw new Error('Enter valid numbers for the port, comm key, timeout, rates, duty hours and backup settings.');
  }
  return {
    deviceIp: draft.deviceIp.trim(),
    devicePort: numbers.devicePort,
    commKey: numbers.commKey,
    timeoutSeconds: numbers.timeoutSeconds,
    autoSync: draft.autoSync,
    syncIntervalMinutes: numbers.syncIntervalMinutes,
    workdayStart: draft.workdayStart,
    lateAfter: draft.lateAfter,
    workdayEnd: draft.workdayEnd,
    workdays: draft.workdays,
    requiredMinutes: numbers.requiredMinutes,
    hourlyRate: numbers.hourlyRate,
    overtimeRate: numbers.overtimeRate,
    currency: draft.currency.trim().toUpperCase(),
    backupEnabled: draft.backupEnabled,
    backupInterval: draft.backupInterval,
    backupKeep: numbers.backupKeep,
  };
}

function workdaysText(workdays) {
  const sorted = [...workdays].sort((a, b) => a - b);
  if (sorted.length === 7) return 'Every day';
  if (sorted.length === 5 && [1, 2, 3, 4, 5].every((day) => sorted.includes(day))) return 'Mon–Fri';
  if (sorted.join(',') === '0,6') return 'Sat–Sun';
  if (sorted.length === 0) return 'No working days';
  return sorted.map((day) => DAY_SHORT[day]).join(', ');
}

export default function DevicePage() {
  const toast = useToast();
  const [settings, setSettings] = useState(null);
  const [health, setHealth] = useState(null);
  const [draft, setDraft] = useState(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [saveError, setSaveError] = useState('');
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [testResult, setTestResult] = useState(null);
  const [backups, setBackups] = useState(null);
  const [backupBusy, setBackupBusy] = useState('');
  const [pwForm, setPwForm] = useState({ current: '', code: '', next: '', confirm: '' });
  const [pwBusy, setPwBusy] = useState(false);
  const [pwError, setPwError] = useState('');

  const loadBackups = useCallback(async () => {
    try {
      setBackups(await api.backups());
    } catch {
      // The settings page still works when the backup list fails.
    }
  }, []);

  const load = useCallback(async () => {
    try {
      setError('');
      const [settingsResult, healthResult] = await Promise.all([api.settings(), api.health()]);
      setSettings(settingsResult);
      setHealth(healthResult);
      setDraft(draftFromSettings(settingsResult));
      loadBackups();
    } catch (err) {
      setError(err.message);
    } finally {
      setLoading(false);
    }
  }, [loadBackups]);

  useEffect(() => {
    load();
  }, [load]);

  const savedDraft = useMemo(() => (settings ? draftFromSettings(settings) : null), [settings]);
  const dirty = Boolean(draft && savedDraft && JSON.stringify(draft) !== JSON.stringify(savedDraft));

  const refreshSettings = async () => {
    try {
      const fresh = await api.settings();
      setSettings(fresh);
    } catch {
      // Keep the settings already shown when a refresh fails.
    }
  };

  const persistDraft = async ({ announce = false } = {}) => {
    setSaveError('');
    let payload;
    try {
      payload = payloadFromDraft(draft);
    } catch (err) {
      setSaveError(err.message);
      if (announce) toast.error(err.message);
      return false;
    }

    setSaving(true);
    try {
      const saved = await api.updateSettings(payload);
      setSettings(saved);
      setDraft(draftFromSettings(saved));
      if (announce) toast.success('Device and schedule settings saved.');
      return true;
    } catch (err) {
      setSaveError(err.message);
      if (announce) toast.error(err.message);
      return false;
    } finally {
      setSaving(false);
    }
  };

  const handleSave = async (event) => {
    event?.preventDefault();
    await persistDraft({ announce: true });
  };

  const handleTest = async () => {
    if (testing || saving || syncing) return;
    setTestResult(null);
    const saved = await persistDraft();
    if (!saved) return;
    setTesting(true);
    try {
      const result = await api.testDevice();
      const info = result.info;
      const details = [
        info.serial ? `Serial ${info.serial}` : null,
        `${info.users} users on the terminal`,
        `${info.records} attendance records on the terminal`,
      ]
        .filter(Boolean)
        .join(' · ');
      setTestResult({ tone: 'success', message: `${result.message} ${details}.` });
      await refreshSettings();
    } catch (err) {
      setTestResult({ tone: 'error', message: err.message });
    } finally {
      setTesting(false);
    }
  };

  const handleSync = async () => {
    if (syncing || saving || testing) return;
    setTestResult(null);
    const saved = await persistDraft();
    if (!saved) return;
    setSyncing(true);
    try {
      const result = await api.syncDevice();
      toast.success(result.message);
      setTestResult({ tone: 'success', message: result.message });
      await load();
    } catch (err) {
      toast.error(err.message);
      setTestResult({ tone: 'error', message: err.message });
      await load();
    } finally {
      setSyncing(false);
    }
  };

  const updateDraft = (key) => (event) => {
    const value = event.target.type === 'checkbox' ? event.target.checked : event.target.value;
    setDraft((current) => ({ ...current, [key]: value }));
  };

  const handleBackupNow = async () => {
    if (backupBusy) return;
    setBackupBusy('run');
    try {
      const result = await api.runBackup();
      toast.success(result.message);
      if (result.backups) setBackups(result.backups);
      else loadBackups();
      refreshSettings();
    } catch (err) {
      toast.error(err.message);
    } finally {
      setBackupBusy('');
    }
  };

  const handleRestore = async (name) => {
    if (backupBusy) return;
    const ok = window.confirm(
      `Restore the database from ${name}? All current data after this backup will be replaced. The app will ask you to log in again.`
    );
    if (!ok) return;
    setBackupBusy(name);
    try {
      const result = await api.restoreBackup(name);
      toast.success(result.message);
      window.setTimeout(() => window.location.assign('/'), 800);
    } catch (err) {
      toast.error(err.message);
      setBackupBusy('');
    }
  };

  const downloadBackup = (name) => {
    window.location.assign(`/api/backups/download/${encodeURIComponent(name)}`);
  };

  const submitPassword = async (event) => {
    event.preventDefault();
    setPwError('');
    if (pwForm.next.length < 8) {
      setPwError('Use a new password with at least 8 characters.');
      return;
    }
    if (pwForm.next !== pwForm.confirm) {
      setPwError('The two new passwords do not match.');
      return;
    }
    setPwBusy(true);
    try {
      const result = await api.changePassword(pwForm.current, pwForm.code, pwForm.next);
      toast.success(result.message);
      window.setTimeout(() => window.location.assign('/'), 800);
    } catch (err) {
      setPwError(err.message);
      setPwBusy(false);
    }
  };

  const toggleWorkday = (day) => {
    setDraft((current) => {
      const exists = current.workdays.includes(day);
      const workdays = exists
        ? current.workdays.filter((value) => value !== day)
        : [...current.workdays, day].sort((a, b) => a - b);
      return { ...current, workdays };
    });
  };

  if (loading && !settings) return <PageLoader label="Loading device settings…" />;
  if (!settings || !draft) {
    return (
      <div className="page">
        <ErrorBanner message={error || 'Device settings could not load.'} onRetry={load} />
      </div>
    );
  }

  const configured = Boolean(settings.deviceIp);
  const info = settings.deviceInfo;
  const status =
    !configured
      ? { tone: 'idle', label: 'Not set up' }
      : settings.lastSyncStatus === 'error'
        ? { tone: 'warn', label: 'Sync needs attention' }
        : settings.lastSuccessAt
          ? { tone: 'ok', label: 'Last sync OK' }
          : { tone: 'idle', label: 'Not synced yet' };

  const schedulePreview = `${workdaysText(draft.workdays)} · ${formatTime(draft.workdayStart)} – ${formatTime(draft.workdayEnd)} · Late after ${formatTime(draft.lateAfter)}`;
  const busy = saving || testing || syncing;
  const access = health?.access;

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">Settings</div>
          <h1>Device &amp; schedule</h1>
          <p className="page-sub">Connect your ZKTeco terminal, choose when to sync, and set the hours used for late and absence checks.</p>
        </div>
        <div className="page-actions">
          <button
            type="button"
            className="btn btn-secondary"
            onClick={handleSave}
            disabled={busy || !dirty}
          >
            {saving ? <Spinner size={16} /> : <Save size={16} />}
            {saving ? 'Saving…' : dirty ? 'Save changes' : 'Saved'}
          </button>
          <button type="button" className="btn btn-primary" onClick={handleSync} disabled={busy}>
            {syncing ? <Spinner size={16} /> : <RefreshCw size={16} />}
            {syncing ? 'Syncing…' : 'Sync now'}
          </button>
        </div>
      </header>

      {error ? <ErrorBanner message={error} onRetry={load} /> : null}

      <section className={`device-hero tone-${status.tone}`}>
        <div className="device-hero-main">
          <span className="device-hero-icon">
            <Cpu size={26} />
          </span>
          <div>
            <span className="hero-kicker">ZKTeco terminal</span>
            <h2>{info?.deviceName || 'Your attendance terminal'}</h2>
            <p>{configured ? `${settings.deviceIp}:${settings.devicePort}` : 'Add the terminal IP address below to get started.'}</p>
          </div>
        </div>
        <div className="device-hero-status">
          <span className={`status-chip status-${status.tone}`}>
            <span className="dot" />
            {status.label}
          </span>
          <span className="hero-last">
            Last successful sync: {settings.lastSuccessAt ? formatDateTime(settings.lastSuccessAt) : 'Never'}
          </span>
        </div>
      </section>

      {settings.lastSyncStatus === 'error' && settings.lastSyncMessage ? (
        <div className="device-error-banner" role="alert">
          <AlertCircle size={18} />
          <div>
            <strong>Last sync did not finish</strong>
            <span>
              {settings.lastSyncMessage}
              {settings.lastSyncAt ? ` (${timeAgo(settings.lastSyncAt)})` : ''}
            </span>
          </div>
        </div>
      ) : null}

      {info ? (
        <section className="device-facts" aria-label="Terminal details">
          <div className="card device-fact">
            <span>Serial number</span>
            <strong>{info.serial || '—'}</strong>
          </div>
          <div className="card device-fact">
            <span>Firmware</span>
            <strong>{info.firmware || '—'}</strong>
          </div>
          <div className="card device-fact">
            <span>Users on terminal</span>
            <strong>{info.users}{info.userCapacity ? ` / ${info.userCapacity}` : ''}</strong>
          </div>
          <div className="card device-fact">
            <span>Records on terminal</span>
            <strong>{info.records}{info.recordCapacity ? ` / ${info.recordCapacity}` : ''}</strong>
          </div>
        </section>
      ) : null}

      {saveError ? <Notice tone="error">{saveError}</Notice> : null}

      <form id="device-settings-form" onSubmit={handleSave} className="settings-stack">
        <section className="card settings-card">
          <div className="section-head">
            <div>
              <span className="section-kicker">Connection</span>
              <h2>Terminal network details</h2>
              <p className="section-sub">
                Find the terminal IP address on the device under Comm. → Ethernet. The default port is 4370 and the default comm key is 0.
              </p>
            </div>
            <span className="section-icon">
              <Wifi size={20} />
            </span>
          </div>

          <div className="device-fields">
            <label className="field">
              <span>Terminal IP address</span>
              <input
                type="text"
                inputMode="decimal"
                value={draft.deviceIp}
                onChange={updateDraft('deviceIp')}
                placeholder="192.168.1.201"
                autoComplete="off"
                spellCheck="false"
              />
              <small>Use the address shown on the terminal, not this PC&apos;s address.</small>
            </label>
            <label className="field">
              <span>Port</span>
              <input
                type="number"
                min="1"
                max="65535"
                value={draft.devicePort}
                onChange={updateDraft('devicePort')}
                required
              />
              <small>Usually 4370.</small>
            </label>
            <label className="field">
              <span>Comm key</span>
              <input
                type="number"
                min="0"
                max="999999"
                value={draft.commKey}
                onChange={updateDraft('commKey')}
                required
              />
              <small>0 if none is set.</small>
            </label>
            <label className="field">
              <span>Timeout (seconds)</span>
              <input
                type="number"
                min="1"
                max="60"
                value={draft.timeoutSeconds}
                onChange={updateDraft('timeoutSeconds')}
                required
              />
              <small>1 to 60 seconds.</small>
            </label>
          </div>

          <div className="test-row">
            <button type="button" className="btn btn-secondary" onClick={handleTest} disabled={busy}>
              {testing ? <Spinner size={16} /> : <Wifi size={16} />}
              {testing ? 'Testing…' : 'Test connection'}
            </button>
            <span className="test-hint">Saves these settings, connects to the terminal and reads its serial number. It does not download attendance.</span>
          </div>

          {testResult ? (
            <Notice tone={testResult.tone === 'success' ? 'success' : 'error'}>
              <span>{testResult.message}</span>
            </Notice>
          ) : null}

          <div className="callout">
            <Info size={17} />
            <span>
              Sync only reads from the terminal. It never deletes users or attendance logs from the device. If you use the terminal in
              another time zone, set the correct clock on the terminal first.
            </span>
          </div>
        </section>

        <section className="card settings-card">
          <div className="section-head">
            <div>
              <span className="section-kicker">Working hours</span>
              <h2>Schedule &amp; punctuality rules</h2>
              <p className="section-sub">
                The first punch of a working day is the check-in. The last punch is the check-out. These times decide who is late, who
                leaves early and who is absent.
              </p>
            </div>
          </div>

          <div className="schedule-fields">
            <label className="field">
              <span>Work start</span>
              <input type="time" value={draft.workdayStart} onChange={updateDraft('workdayStart')} required />
            </label>
            <label className="field">
              <span>Late after</span>
              <input type="time" value={draft.lateAfter} onChange={updateDraft('lateAfter')} required />
              <small>Check-ins after this time are late.</small>
            </label>
            <label className="field">
              <span>Work end</span>
              <input type="time" value={draft.workdayEnd} onChange={updateDraft('workdayEnd')} required />
              <small>Check-outs before this time are early leave.</small>
            </label>
            <label className="field">
              <span>Duty hours per day</span>
              <input
                type="number"
                min="0.5"
                max="24"
                step="0.25"
                value={draft.requiredHours}
                onChange={updateDraft('requiredHours')}
                required
              />
              <small>Default hours before overtime starts. Each employee can have own duty hours.</small>
            </label>
          </div>

          <div className="workdays-row">
            <div>
              <span className="field-label">Working days</span>
              <small>Rest days are not counted as absent. Work on a rest day counts as overtime.</small>
            </div>
            <div className="day-toggles" role="group" aria-label="Working days">
              {WORKDAY_ORDER.map((day) => {
                const selected = draft.workdays.includes(day);
                return (
                  <button
                    key={day}
                    type="button"
                    className={`day-toggle ${selected ? 'is-selected' : ''}`}
                    aria-pressed={selected}
                    onClick={() => toggleWorkday(day)}
                  >
                    {selected ? <Check size={14} /> : null}
                    {DAY_SHORT[day]}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="schedule-preview">
            <span className="schedule-preview-label">Current rule</span>
            <strong>{schedulePreview}</strong>
          </div>

          <div className="auto-sync-row">
            <div className="auto-sync-copy">
              <strong>Sync automatically in the background</strong>
              <span>Tempo checks the terminal while the server is running. Keep this PC awake and the terminal on the same network.</span>
            </div>
            <div className="auto-sync-controls">
              {draft.autoSync ? (
                <label className="compact-field">
                  <span>Every</span>
                  <select value={draft.syncIntervalMinutes} onChange={updateDraft('syncIntervalMinutes')}>
                    {[...new Set([...SYNC_INTERVALS, Number(draft.syncIntervalMinutes) || 5])]
                      .sort((a, b) => a - b)
                      .map((minutes) => (
                        <option key={minutes} value={String(minutes)}>
                          {minutes === 1 ? '1 minute' : `${minutes} minutes`}
                        </option>
                      ))}
                  </select>
                </label>
              ) : null}
              <Toggle
                checked={draft.autoSync}
                onChange={(value) => setDraft((current) => ({ ...current, autoSync: value }))}
                label="Sync automatically in the background"
              />
            </div>
          </div>

          <div className="settings-save-row">
            <span className="save-hint">{dirty ? 'You have unsaved changes.' : 'All settings are saved.'}</span>
            <button type="submit" className="btn btn-primary" disabled={busy || !dirty}>
              {saving ? <Spinner size={16} /> : <Save size={16} />}
              {saving ? 'Saving…' : 'Save settings'}
            </button>
          </div>
        </section>
      </form>

      <form className="settings-stack" onSubmit={handleSave}>
        <section className="card settings-card">
          <div className="section-head">
            <div>
              <span className="section-kicker">Salary</span>
              <h2>Payroll rates</h2>
              <p className="section-sub">
                These default rates are used for the monthly salary on the Payroll page. You can set a different rate for any employee
                on the Employees page.
              </p>
            </div>
          </div>
          <div className="schedule-fields">
            <label className="field">
              <span>Currency</span>
              <input
                type="text"
                value={draft.currency}
                onChange={updateDraft('currency')}
                maxLength={8}
                placeholder="USD"
                required
              />
              <small>Short name, for example USD, BDT or INR.</small>
            </label>
            <label className="field">
              <span>Hourly rate</span>
              <input
                type="number"
                min="0"
                step="0.01"
                value={draft.hourlyRate}
                onChange={updateDraft('hourlyRate')}
                required
              />
              <small>Pay for each regular worked hour.</small>
            </label>
            <label className="field">
              <span>Overtime rate per hour</span>
              <input
                type="number"
                min="0"
                step="0.01"
                value={draft.overtimeRate}
                onChange={updateDraft('overtimeRate')}
                required
              />
              <small>Pay for each overtime hour. You can change it at any time.</small>
            </label>
          </div>
          <div className="settings-save-row">
            <span className="save-hint">{dirty ? 'You have unsaved changes.' : 'All settings are saved.'}</span>
            <button type="submit" className="btn btn-primary" disabled={busy || !dirty}>
              {saving ? <Spinner size={16} /> : <Save size={16} />}
              {saving ? 'Saving…' : 'Save settings'}
            </button>
          </div>
        </section>
      </form>

      <section className="card settings-card">
        <div className="section-head">
          <div>
            <span className="section-kicker">Safety</span>
            <h2>Automatic backup &amp; restore</h2>
            <p className="section-sub">
              Tempo saves a full copy of the local database in the backups folder. Turn it on and choose hourly or daily. You can also
              run a backup now and download a copy to another drive.
            </p>
          </div>
          <span className="section-icon">
            <HardDriveDownload size={20} />
          </span>
        </div>

        <div className="schedule-fields">
          <label className="field">
            <span>Backup schedule</span>
            <select value={draft.backupInterval} onChange={updateDraft('backupInterval')}>
              <option value="hourly">Every hour</option>
              <option value="daily">Every day</option>
            </select>
            <small>Runs while Tempo is open.</small>
          </label>
          <label className="field">
            <span>Backups to keep</span>
            <input
              type="number"
              min="1"
              max="200"
              value={draft.backupKeep}
              onChange={updateDraft('backupKeep')}
              required
            />
            <small>Older backups are removed after this number.</small>
          </label>
          <div className="field toggle-field">
            <div>
              <span>Automatic backup</span>
              <small>Save a backup on the schedule above.</small>
            </div>
            <Toggle
              checked={draft.backupEnabled}
              onChange={(value) => setDraft((current) => ({ ...current, backupEnabled: value }))}
              label="Automatic backup"
            />
          </div>
        </div>

        <div className="settings-save-row">
          <span className="save-hint">
            {backups?.lastBackupAt
              ? `Last backup: ${formatDateTime(backups.lastBackupAt)}${backups.lastBackupMessage ? ` — ${backups.lastBackupMessage}` : ''}`
              : 'No backup has run yet.'}
            {dirty ? ' Save the settings first so the backup schedule starts.' : ''}
          </span>
          <button type="submit" form="device-settings-form" className="btn btn-primary" disabled={busy || !dirty}>
            {saving ? <Spinner size={16} /> : <Save size={16} />}
            {saving ? 'Saving…' : 'Save backup settings'}
          </button>
        </div>

        <div className="test-row">
          <button type="button" className="btn btn-secondary" onClick={handleBackupNow} disabled={Boolean(backupBusy)}>
            {backupBusy === 'run' ? <Spinner size={16} /> : <HardDriveDownload size={16} />}
            {backupBusy === 'run' ? 'Backing up…' : 'Back up now'}
          </button>
          <span className="test-hint">Creates one backup file right now, even when the schedule is off.</span>
        </div>

        {backups?.files?.length ? (
          <div className="backup-list">
            {backups.files.map((file) => (
              <div className="backup-item" key={file.name}>
                <div className="backup-copy">
                  <strong>{file.name}</strong>
                  <span>
                    {formatDateTime(file.modifiedAt)} · {(file.size / 1024).toFixed(0)} KB
                  </span>
                </div>
                <button type="button" className="btn btn-secondary btn-sm" onClick={() => downloadBackup(file.name)}>
                  <Download size={14} />
                  Download
                </button>
                <button
                  type="button"
                  className="btn btn-danger-soft btn-sm"
                  onClick={() => handleRestore(file.name)}
                  disabled={Boolean(backupBusy)}
                >
                  {backupBusy === file.name ? <Spinner size={14} /> : <RotateCcw size={14} />}
                  Restore
                </button>
              </div>
            ))}
          </div>
        ) : (
          <p className="small-note">No backup files yet. Press “Back up now” to create the first one.</p>
        )}
      </section>

      <section className="card settings-card">
        <div className="section-head">
          <div>
            <span className="section-kicker">Admin</span>
            <h2>Change admin password</h2>
            <p className="section-sub">
              The 2FA secret stays the same. You need a current 6-digit code from your authenticator app to change the password.
            </p>
          </div>
          <span className="section-icon">
            <KeyRound size={20} />
          </span>
        </div>
        {pwError ? <Notice tone="error">{pwError}</Notice> : null}
        <form className="form-grid" onSubmit={submitPassword}>
          <label className="field">
            <span>Current password</span>
            <input
              type="password"
              value={pwForm.current}
              onChange={(event) => setPwForm((current) => ({ ...current, current: event.target.value }))}
              autoComplete="current-password"
              required
            />
          </label>
          <label className="field">
            <span>2FA code</span>
            <input
              type="text"
              inputMode="numeric"
              value={pwForm.code}
              onChange={(event) => setPwForm((current) => ({ ...current, code: event.target.value.replace(/\D/g, '').slice(0, 6) }))}
              placeholder="6-digit code"
              required
            />
          </label>
          <label className="field">
            <span>New password</span>
            <input
              type="password"
              value={pwForm.next}
              onChange={(event) => setPwForm((current) => ({ ...current, next: event.target.value }))}
              autoComplete="new-password"
              minLength={8}
              required
            />
          </label>
          <label className="field">
            <span>Repeat new password</span>
            <input
              type="password"
              value={pwForm.confirm}
              onChange={(event) => setPwForm((current) => ({ ...current, confirm: event.target.value }))}
              autoComplete="new-password"
              minLength={8}
              required
            />
          </label>
          <div className="field field-full">
            <button type="submit" className="btn btn-primary" disabled={pwBusy}>
              {pwBusy ? <Spinner size={16} /> : <KeyRound size={16} />}
              {pwBusy ? 'Changing…' : 'Change password'}
            </button>
          </div>
        </form>
      </section>

      <section className="card local-info-card">
        <div className="section-head">
          <div>
            <span className="section-kicker">Your data</span>
            <h2>Local storage &amp; phone access</h2>
          </div>
          <span className="section-icon">
            <Database size={20} />
          </span>
        </div>

        <div className="local-grid">
          <div className="info-block">
            <span className="info-icon">
              <Database size={19} />
            </span>
            <div>
              <strong>Saved only on this PC</strong>
              <p>Employees, punches, settings and sync history live in one SQLite database file. Nothing is sent to a cloud service.</p>
              {access ? <code className="path-code">{access.dataDir}/tempo.db</code> : null}
              <p className="small-note">
                To back up, stop Tempo, copy this file to a safe place, then start Tempo again.
              </p>
            </div>
          </div>

          <div className="info-block">
            <span className="info-icon">
              <Smartphone size={19} />
            </span>
            <div>
              <strong>Use Tempo on your phone</strong>
              {access?.lanEnabled ? (
                <>
                  <p>Open one of these addresses in the phone browser while the phone is on the same Wi-Fi as this PC:</p>
                  <div className="url-list">
                    {access.urls.map((url) => (
                      <code key={url}>{url}</code>
                    ))}
                  </div>
                  <p className="small-note">Keep this PC awake and the Tempo server running while you use the phone.</p>
                </>
              ) : (
                <>
                  <p>
                    Phone access is off. Start Tempo on this PC with one of these commands, then open this PC&apos;s Wi-Fi address and port on
                    the phone.
                  </p>
                  <div className="url-list">
                    <code>Tempo-Attendance.exe --lan</code>
                    <code>npm run start:lan</code>
                    <code>./target/release/tempo-server --lan</code>
                  </div>
                  <p className="small-note">Phones must be on the same Wi-Fi. Keep Tempo running while you use the phone.</p>
                </>
              )}
            </div>
          </div>
        </div>

        <div className="backup-note">
          <ShieldCheck size={17} />
          <span>
            Keep the terminal and this PC on the same network. Data stays available when the internet is down because Tempo works only
            on your local network.
          </span>
        </div>
      </section>
    </div>
  );
}
