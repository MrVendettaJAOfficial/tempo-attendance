import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  CalendarDays,
  CheckCircle2,
  ChevronRight,
  Clock,
  Pencil,
  Plus,
  Search,
  Timer,
  Trash2,
  UserPlus,
} from 'lucide-react';
import { api } from '../api.js';
import ExportButtons from '../components/ExportButtons.jsx';
import {
  addDays,
  formatDateLong,
  formatDateShort,
  formatDuration,
  formatTime,
  inclusiveDays,
  parseLocalDateTime,
  startOfMonthStr,
  startOfWeekStr,
  statusMeta,
  toDateStr,
  toDateTimeInput,
  todayStr,
} from '../utils.js';
import {
  Avatar,
  EmptyState,
  ErrorBanner,
  Modal,
  Notice,
  PageLoader,
  Spinner,
  StatusBadge,
  useToast,
} from '../components/ui.jsx';

const pad = (value) => String(value).padStart(2, '0');

const STATUS_OPTIONS = [
  { value: 'all', label: 'All statuses' },
  { value: 'present', label: 'Present' },
  { value: 'late', label: 'Late arrival' },
  { value: 'early', label: 'Early leave' },
  { value: 'absent', label: 'Absent' },
  { value: 'incomplete', label: 'Incomplete' },
  { value: 'pending', label: 'Not yet in' },
];

export default function AttendancePage() {
  const toast = useToast();
  const today = todayStr();

  const [from, setFrom] = useState(addDays(today, -6));
  const [to, setTo] = useState(today);
  const [pin, setPin] = useState('');
  const [status, setStatus] = useState('all');
  const [search, setSearch] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');

  const [data, setData] = useState(null);
  const [employees, setEmployees] = useState([]);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState('');

  const [detail, setDetail] = useState(null);
  const [punchModal, setPunchModal] = useState(null);
  const [punchError, setPunchError] = useState('');
  const [savingPunch, setSavingPunch] = useState(false);
  const [editModal, setEditModal] = useState(null);
  const [editError, setEditError] = useState('');
  const [savingEdit, setSavingEdit] = useState(false);

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedSearch(search.trim()), 250);
    return () => window.clearTimeout(timer);
  }, [search]);

  const loadEmployees = useCallback(async () => {
    try {
      const result = await api.employees();
      setEmployees(result.employees || []);
    } catch {
      // The attendance list can still work without the employee dropdown data.
    }
  }, []);

  useEffect(() => {
    loadEmployees();
  }, [loadEmployees]);

  const loadAttendance = useCallback(
    async (silent = false) => {
      if (!from || !to) return;
      if (from > to) {
        setError('The start date must be before the end date.');
        return;
      }
      if (inclusiveDays(from, to) > 31) {
        setError('Choose a period of 31 days or less for the attendance list. Use Reports for longer periods.');
        return;
      }
      setError('');
      if (silent) setRefreshing(true);
      else setLoading(true);
      try {
        const result = await api.attendance({
          from,
          to,
          pin: pin || undefined,
          status: status === 'all' ? undefined : status,
          search: debouncedSearch || undefined,
        });
        setData(result);
        setDetail((previous) => {
          if (!previous) return previous;
          return result.records.find((item) => item.date === previous.date && item.pin === previous.pin) || null;
        });
      } catch (err) {
        setError(err.message);
      } finally {
        setLoading(false);
        setRefreshing(false);
      }
    },
    [from, to, pin, status, debouncedSearch]
  );

  useEffect(() => {
    loadAttendance();
  }, [loadAttendance]);

  const activeEmployees = useMemo(() => employees.filter((employee) => employee.active), [employees]);

  const applyPreset = (name) => {
    if (name === 'today') {
      setFrom(today);
      setTo(today);
    } else if (name === 'week') {
      setFrom(startOfWeekStr(today));
      setTo(today);
    } else if (name === 'last7') {
      setFrom(addDays(today, -6));
      setTo(today);
    } else if (name === 'month') {
      setFrom(startOfMonthStr(today));
      setTo(today);
    }
  };

  const openAddPunch = ({ pin: prefillPin = '', date = '' } = {}) => {
    const targetDate = date || today;
    const now = new Date();
    const time = date && date !== today ? '09:00' : `${pad(now.getHours())}:${pad(now.getMinutes())}`;
    setPunchError('');
    setPunchModal({ pin: prefillPin, dateTime: `${targetDate}T${time}`, note: '' });
  };

  const submitPunch = async (event) => {
    event.preventDefault();
    if (!punchModal?.pin) {
      setPunchError('Choose an employee for this punch.');
      return;
    }
    if (!punchModal?.dateTime) {
      setPunchError('Enter the date and time of the punch.');
      return;
    }
    setSavingPunch(true);
    setPunchError('');
    try {
      const result = await api.addManualPunch({
        pin: punchModal.pin,
        punchTime: punchModal.dateTime,
        note: punchModal.note,
      });
      toast.success(result.message);
      setPunchModal(null);
      await loadAttendance(true);
      loadEmployees();
    } catch (err) {
      setPunchError(err.message);
    } finally {
      setSavingPunch(false);
    }
  };

  const openEditPunch = (punch, record) => {
    setEditError('');
    setEditModal({
      id: punch.id,
      name: record.name,
      source: punch.source,
      dateTime: punch.dateTime.slice(0, 16),
      note: punch.note || '',
    });
  };

  const submitEditPunch = async (event) => {
    event.preventDefault();
    if (!editModal?.dateTime) {
      setEditError('Enter the date and time of the punch.');
      return;
    }
    setSavingEdit(true);
    setEditError('');
    try {
      const result = await api.updateAttendance(editModal.id, {
        punchTime: editModal.dateTime,
        note: editModal.note,
      });
      toast.success(result.message);
      setEditModal(null);
      await loadAttendance(true);
    } catch (err) {
      setEditError(err.message);
    } finally {
      setSavingEdit(false);
    }
  };

  const removePunch = async (punch) => {
    const isDevice = punch.source !== 'manual';
    const label = `${formatTime(punch.time)}${isDevice ? ' terminal punch' : ' manual punch'}`;
    const message = isDevice
      ? `Remove the ${label}? Terminal punches are normally kept as a record. The action is saved to the log.`
      : `Remove the ${label}? This cannot be undone. The action is saved to the log.`;
    if (!window.confirm(message)) return;
    try {
      const result = await api.deleteAttendance(punch.id);
      toast.success(result.message);
      await loadAttendance(true);
      loadEmployees();
    } catch (err) {
      toast.error(err.message);
    }
  };

  const exportParams = {
    from,
    to,
    pin: pin || undefined,
    status: status === 'all' ? undefined : status,
    search: debouncedSearch || undefined,
  };

  const totals = data?.totals || {
    presentDays: 0,
    lateDays: 0,
    absentDays: 0,
    workedMinutes: 0,
  };
  const records = data?.records || [];
  const presetRanges = {
    today: { from: today, to: today },
    week: { from: startOfWeekStr(today), to: today },
    last7: { from: addDays(today, -6), to: today },
    month: { from: startOfMonthStr(today), to: today },
  };

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">Daily records</div>
          <h1>Attendance</h1>
          <p className="page-sub">See daily check-ins, check-outs and working hours. Open a row to view every punch.</p>
        </div>
        <div className="page-actions">
          <ExportButtons kind="attendance" params={exportParams} disabled={!records.length} />
          <button type="button" className="btn btn-primary" onClick={() => openAddPunch()}>
            <Plus size={17} />
            Add punch
          </button>
        </div>
      </header>

      <section className="card filter-card" aria-label="Attendance filters">
        <div className="filter-row">
          <label className="search-field">
            <Search size={16} />
            <span className="sr-only">Search employees</span>
            <input
              type="search"
              placeholder="Search name, PIN or department"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
            />
          </label>

          <label className="compact-field">
            <span>From</span>
            <input type="date" value={from} max={to || today} onChange={(event) => setFrom(event.target.value)} />
          </label>

          <label className="compact-field">
            <span>To</span>
            <input type="date" value={to} min={from} onChange={(event) => setTo(event.target.value)} />
          </label>

          <label className="compact-field">
            <span>Employee</span>
            <select value={pin} onChange={(event) => setPin(event.target.value)}>
              <option value="">All employees</option>
              {employees.map((employee) => (
                <option key={employee.pin} value={employee.pin}>
                  {employee.name}
                  {employee.active ? '' : ' (inactive)'}
                </option>
              ))}
            </select>
          </label>

          <label className="compact-field">
            <span>Status</span>
            <select value={status} onChange={(event) => setStatus(event.target.value)}>
              {STATUS_OPTIONS.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
          </label>
        </div>

        <div className="filter-foot">
          <div className="chip-row">
            <span className="chip-label">Quick range</span>
            {[
              ['today', 'Today'],
              ['week', 'This week'],
              ['last7', 'Last 7 days'],
              ['month', 'This month'],
            ].map(([key, label]) => (
              <button
                key={key}
                type="button"
                className={`chip ${from === presetRanges[key].from && to === presetRanges[key].to ? 'active' : ''}`}
                onClick={() => applyPreset(key)}
              >
                {label}
              </button>
            ))}
          </div>
          <span className="result-count">{loading && !data ? 'Loading…' : `${records.length} ${records.length === 1 ? 'record' : 'records'}`}</span>
        </div>
      </section>

      {error ? <ErrorBanner message={error} onRetry={() => loadAttendance()} /> : null}

      <section className="mini-stats" aria-label="Summary for the selected period">
        <div className="card mini-stat">
          <span className="mini-icon green">
            <CheckCircle2 size={18} />
          </span>
          <div>
            <span>Days present</span>
            <strong>{totals.presentDays}</strong>
          </div>
        </div>
        <div className="card mini-stat">
          <span className="mini-icon amber">
            <Timer size={18} />
          </span>
          <div>
            <span>Late arrivals</span>
            <strong>{totals.lateDays}</strong>
          </div>
        </div>
        <div className="card mini-stat">
          <span className="mini-icon red">
            <CalendarDays size={18} />
          </span>
          <div>
            <span>Absent days</span>
            <strong>{totals.absentDays}</strong>
          </div>
        </div>
        <div className="card mini-stat">
          <span className="mini-icon blue">
            <Clock size={18} />
          </span>
          <div>
            <span>Hours worked</span>
            <strong>{formatDuration(totals.workedMinutes)}</strong>
          </div>
        </div>
      </section>

      <section className="card table-card">
        {loading && !data ? (
          <PageLoader label="Loading attendance…" />
        ) : records.length === 0 && !error ? (
          <EmptyState
            icon={CalendarDays}
            title="No attendance records for these filters"
            text="Try a wider date range, clear the search, or add a manual punch when an employee forgot to scan."
          >
            <button type="button" className="btn btn-primary btn-sm" onClick={() => openAddPunch()}>
              <Plus size={15} />
              Add punch
            </button>
          </EmptyState>
        ) : (
          <div className={`table-wrap attendance-table ${refreshing ? 'is-refreshing' : ''}`}>
            <div className="table-head" aria-hidden="true">
              <span>Date</span>
              <span>Employee</span>
              <span>Check in</span>
              <span>Check out</span>
              <span>Hours</span>
              <span>Status</span>
              <span />
            </div>
            {records.map((record) => (
              <button
                type="button"
                className="table-row"
                key={`${record.date}-${record.pin}`}
                onClick={() => setDetail(record)}
              >
                <span className="cell-date" data-label="Date">
                  <strong>{formatDateShort(record.date)}</strong>
                </span>
                <span className="cell-employee" data-label="Employee">
                  <Avatar name={record.name} size="sm" />
                  <span className="emp-text">
                    <strong>{record.name}</strong>
                    <small>{record.department || `PIN ${record.pin}`}</small>
                  </span>
                </span>
                <span data-label="Check in">
                  <strong className={record.checkIn ? '' : 'muted-value'}>{formatTime(record.checkIn)}</strong>
                </span>
                <span data-label="Check out">
                  <strong className={record.checkOut ? '' : 'muted-value'}>{formatTime(record.checkOut)}</strong>
                </span>
                <span data-label="Hours">
                  <strong className={record.workedMinutes > 0 ? '' : 'muted-value'}>
                    {record.workedMinutes > 0 ? formatDuration(record.workedMinutes) : '—'}
                  </strong>
                </span>
                <span className="cell-status" data-label="Status">
                  <StatusBadge status={record.status} />
                </span>
                <ChevronRight size={17} className="row-chevron" aria-hidden="true" />
              </button>
            ))}
          </div>
        )}
      </section>

      {detail ? (
        <Modal
          title={detail.name}
          subtitle={`${formatDateLong(detail.date)} · PIN ${detail.pin}`}
          onClose={() => setDetail(null)}
          footer={
            <>
              {detail.status === 'absent' || detail.status === 'pending' || detail.status === 'off' ? (
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => {
                    const record = detail;
                    setDetail(null);
                    openAddPunch({ pin: record.pin, date: record.date });
                  }}
                >
                  <Plus size={16} />
                  Add a punch for this day
                </button>
              ) : (
                <span className="modal-foot-note">
                  {detail.department || 'No department'} {detail.role ? `· ${detail.role}` : ''}
                </span>
              )}
              <button type="button" className="btn btn-primary" onClick={() => setDetail(null)}>
                Close
              </button>
            </>
          }
        >
          <div className="detail-grid">
            <div className="detail-tile">
              <span>Check in</span>
              <strong>{formatTime(detail.checkIn)}</strong>
            </div>
            <div className="detail-tile">
              <span>Check out</span>
              <strong>{formatTime(detail.checkOut)}</strong>
            </div>
            <div className="detail-tile">
              <span>Hours worked</span>
              <strong>{detail.workedMinutes > 0 ? formatDuration(detail.workedMinutes) : '—'}</strong>
            </div>
            <div className="detail-tile">
              <span>Status</span>
              <div>
                <StatusBadge status={detail.status} />
              </div>
            </div>
          </div>

          {detail.ruleType === 'multiple' ? (
            <div className="session-box">
              <div className="detail-section-title">
                <h3>Work sessions</h3>
                <span>{detail.sessions.length} {detail.sessions.length === 1 ? 'session' : 'sessions'}</span>
              </div>
              <div className="session-list">
                {detail.sessions.map((session, index) => (
                  <div className="session-item" key={index}>
                    <strong>
                      {formatTime(session.start)} – {session.end ? formatTime(session.end) : 'open'}
                    </strong>
                    <span>{session.end ? formatDuration(session.minutes) : 'No check-out yet'}</span>
                  </div>
                ))}
              </div>
            </div>
          ) : null}

          {detail.isLate || detail.isEarlyLeave || detail.isIncomplete || detail.overtimeMinutes > 0 ? (
            <div className="flag-row">
              {detail.isLate ? <span className="badge badge-amber">Late arrival</span> : null}
              {detail.isEarlyLeave ? <span className="badge badge-orange">Left before work end</span> : null}
              {detail.isIncomplete && detail.status !== 'incomplete' ? (
                <span className="badge badge-violet">Only one punch</span>
              ) : null}
              {detail.overtimeMinutes > 0 ? (
                <span className="badge badge-green">Overtime {formatDuration(detail.overtimeMinutes)}</span>
              ) : null}
            </div>
          ) : null}

          <div className="detail-section-title">
            <h3>Punch timeline</h3>
            <span>{detail.punches.length} {detail.punches.length === 1 ? 'punch' : 'punches'}</span>
          </div>

          {detail.punches.length === 0 ? (
            <Notice tone="info">
              <span>No punches were recorded on this day.</span>
            </Notice>
          ) : (
            <div className="punch-list">
              {detail.punches.map((punch) => (
                <div className={`punch-item ${punch.source === 'manual' ? 'is-manual' : ''}`} key={punch.id}>
                  <span className="punch-marker" />
                  <div className="punch-copy">
                    <strong>{formatTime(punch.time)}</strong>
                    <span>
                      {punch.source === 'manual' ? 'Manual entry' : `${punch.verifyMode || 'Terminal'} on the device`}
                      {punch.note ? ` · ${punch.note}` : ''}
                    </span>
                  </div>
                  <span className="punch-actions">
                    <button
                      type="button"
                      className="icon-btn"
                      onClick={() => openEditPunch(punch, detail)}
                      aria-label={`Edit punch at ${formatTime(punch.time)}`}
                      title="Edit punch"
                    >
                      <Pencil size={15} />
                    </button>
                    <button
                      type="button"
                      className="icon-btn danger"
                      onClick={() => removePunch(punch)}
                      aria-label={`Remove punch at ${formatTime(punch.time)}`}
                      title="Remove punch"
                    >
                      <Trash2 size={16} />
                    </button>
                  </span>
                </div>
              ))}
            </div>
          )}
        </Modal>
      ) : null}

      {punchModal ? (
        <Modal
          title="Add a manual punch"
          subtitle="Use this when an employee forgot to scan or the terminal was offline."
          onClose={() => (savingPunch ? null : setPunchModal(null))}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={() => setPunchModal(null)} disabled={savingPunch}>
                Cancel
              </button>
              <button type="submit" form="manual-punch-form" className="btn btn-primary" disabled={savingPunch || activeEmployees.length === 0}>
                {savingPunch ? <Spinner size={16} /> : <Plus size={16} />}
                {savingPunch ? 'Saving…' : 'Add punch'}
              </button>
            </>
          }
        >
          {punchError ? <Notice tone="error">{punchError}</Notice> : null}
          {activeEmployees.length === 0 ? (
            <Notice tone="info">
              <span>Add an active employee on the Employees page before adding a manual punch.</span>
            </Notice>
          ) : null}
          <form id="manual-punch-form" className="form-grid" onSubmit={submitPunch}>
            <label className="field field-full">
              <span>Employee</span>
              <select
                value={punchModal.pin}
                onChange={(event) => setPunchModal((current) => ({ ...current, pin: event.target.value }))}
                required
              >
                <option value="">Choose an employee</option>
                {activeEmployees.map((employee) => (
                  <option key={employee.pin} value={employee.pin}>
                    {employee.name} · PIN {employee.pin}
                  </option>
                ))}
              </select>
            </label>
            <label className="field field-full">
              <span>Date and time</span>
              <input
                type="datetime-local"
                value={punchModal.dateTime}
                max={toDateTimeInput(new Date())}
                onChange={(event) => setPunchModal((current) => ({ ...current, dateTime: event.target.value }))}
                required
              />
              <small>The punch is saved in this PC&apos;s local time. Future punches are not allowed.</small>
            </label>
            <label className="field field-full">
              <span>
                Note <em>optional</em>
              </span>
              <input
                type="text"
                maxLength={200}
                placeholder="For example: forgot to scan at lunch"
                value={punchModal.note}
                onChange={(event) => setPunchModal((current) => ({ ...current, note: event.target.value }))}
              />
            </label>
          </form>
          <div className="manual-hint">
            <UserPlus size={15} />
            <span>As admin you can edit or remove any punch. Every change is saved to the Logs page.</span>
          </div>
        </Modal>
      ) : null}

      {editModal ? (
        <Modal
          title="Edit punch"
          subtitle={`${editModal.name} · ${editModal.source === 'manual' ? 'manual entry' : 'terminal punch'}`}
          onClose={() => (savingEdit ? null : setEditModal(null))}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={() => setEditModal(null)} disabled={savingEdit}>
                Cancel
              </button>
              <button type="submit" form="edit-punch-form" className="btn btn-primary" disabled={savingEdit}>
                {savingEdit ? <Spinner size={16} /> : <Pencil size={15} />}
                {savingEdit ? 'Saving…' : 'Save punch'}
              </button>
            </>
          }
        >
          {editError ? <Notice tone="error">{editError}</Notice> : null}
          <form id="edit-punch-form" className="form-grid" onSubmit={submitEditPunch}>
            <label className="field field-full">
              <span>Date and time</span>
              <input
                type="datetime-local"
                value={editModal.dateTime}
                max={toDateTimeInput(new Date())}
                onChange={(event) => setEditModal((current) => ({ ...current, dateTime: event.target.value }))}
                required
              />
              <small>The change is saved to the Logs page with the old and new time.</small>
            </label>
            <label className="field field-full">
              <span>
                Note <em>optional</em>
              </span>
              <input
                type="text"
                maxLength={200}
                value={editModal.note}
                onChange={(event) => setEditModal((current) => ({ ...current, note: event.target.value }))}
              />
            </label>
          </form>
        </Modal>
      ) : null}
    </div>
  );
}
