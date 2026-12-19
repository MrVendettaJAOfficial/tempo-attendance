import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  CalendarRange,
  CheckCircle2,
  Clock,
  Info,
  Timer,
  Users,
} from 'lucide-react';
import { api } from '../api.js';
import ExportButtons from '../components/ExportButtons.jsx';
import {
  addDays,
  endOfMonthStr,
  formatDateShort,
  formatDuration,
  formatPercent,
  inclusiveDays,
  monthShift,
  splitDateRange,
  startOfMonthStr,
  startOfWeekStr,
  statusMeta,
  todayStr,
} from '../utils.js';
import {
  Avatar,
  EmptyState,
  ErrorBanner,
  PageLoader,
  Spinner,
  useToast,
} from '../components/ui.jsx';

export default function ReportsPage() {
  const toast = useToast();
  const today = todayStr();

  const [from, setFrom] = useState(startOfMonthStr(today));
  const [to, setTo] = useState(today);
  const [pin, setPin] = useState('');
  const [employees, setEmployees] = useState([]);
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');

  useEffect(() => {
    api
      .employees()
      .then((result) => setEmployees(result.employees || []))
      .catch(() => undefined);
  }, []);

  const load = useCallback(async () => {
    if (!from || !to) return;
    if (from > to) {
      setError('The start date must be before the end date.');
      return;
    }
    if (inclusiveDays(from, to) > 366) {
      setError('Choose a report period of one year or less.');
      return;
    }
    setError('');
    setLoading(true);
    try {
      const result = await api.reportSummary({ from, to, pin: pin || undefined });
      setData(result);
    } catch (err) {
      setError(err.message);
    } finally {
      setLoading(false);
    }
  }, [from, to, pin]);

  useEffect(() => {
    load();
  }, [load]);

  const lastMonth = useMemo(() => monthShift(today, -1), [today]);
  const presets = useMemo(
    () => ({
      month: { from: startOfMonthStr(today), to: today, label: 'This month' },
      lastMonth: { from: lastMonth.from, to: endOfMonthStr(lastMonth.from), label: 'Last month' },
      last30: { from: addDays(today, -29), to: today, label: 'Last 30 days' },
      week: { from: startOfWeekStr(today), to: today, label: 'This week' },
    }),
    [today, lastMonth]
  );

  const exportParams = { from, to, pin: pin || undefined };

  const rows = data?.rows || [];
  const totals = data?.totals || {
    attendanceRate: 0,
    workedMinutes: 0,
    overtimeMinutes: 0,
    lateDays: 0,
    earlyLeaveDays: 0,
    absentDays: 0,
    incompleteDays: 0,
  };

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">Insights</div>
          <h1>Reports</h1>
          <p className="page-sub">Compare attendance, hours and punctuality over any period. Export the summary or every daily record.</p>
        </div>
        <div className="page-actions export-actions">
          <div className="export-row">
            <span className="chip-label">Summary</span>
            <ExportButtons kind="report" params={exportParams} disabled={!rows.length || loading} />
          </div>
          <div className="export-row">
            <span className="chip-label">Daily detail</span>
            <ExportButtons kind="attendance" params={exportParams} disabled={!rows.length || loading} />
          </div>
        </div>
      </header>

      <section className="card filter-card" aria-label="Report filters">
        <div className="filter-row reports-filter-row">
          <label className="compact-field">
            <span>From</span>
            <input type="date" value={from} max={to || today} onChange={(event) => setFrom(event.target.value)} />
          </label>
          <label className="compact-field">
            <span>To</span>
            <input type="date" value={to} min={from} onChange={(event) => setTo(event.target.value)} />
          </label>
          <label className="compact-field compact-field-wide">
            <span>Employee</span>
            <select value={pin} onChange={(event) => setPin(event.target.value)}>
              <option value="">All active employees</option>
              {employees.map((employee) => (
                <option key={employee.pin} value={employee.pin}>
                  {employee.name}
                  {employee.active ? '' : ' (inactive)'}
                </option>
              ))}
            </select>
          </label>
        </div>
        <div className="filter-foot">
          <div className="chip-row">
            <span className="chip-label">Quick range</span>
            {Object.entries(presets).map(([key, preset]) => (
              <button
                key={key}
                type="button"
                className={`chip ${from === preset.from && to === preset.to ? 'active' : ''}`}
                onClick={() => {
                  setFrom(preset.from);
                  setTo(preset.to);
                }}
              >
                {preset.label}
              </button>
            ))}
          </div>
          <span className="result-count">
            {data ? `${data.workdays} working ${data.workdays === 1 ? 'day' : 'days'} so far` : ''}
          </span>
        </div>
      </section>

      {error ? <ErrorBanner message={error} onRetry={load} /> : null}

      <section className="stats-grid" aria-label="Report totals">
        <article className="card stat-card dark">
          <div className="stat-top">
            <span className="stat-label">Attendance rate</span>
            <span className="stat-icon">
              <CheckCircle2 size={19} />
            </span>
          </div>
          <div className="stat-value">{formatPercent(totals.attendanceRate)}</div>
          <div className="stat-meta">
            {totals.presentDays} present of {totals.scheduledDays} scheduled days
          </div>
        </article>

        <article className="card stat-card green">
          <div className="stat-top">
            <span className="stat-label">Hours worked</span>
            <span className="stat-icon">
              <Clock size={19} />
            </span>
          </div>
          <div className="stat-value stat-value-text">{formatDuration(totals.workedMinutes)}</div>
          <div className="stat-meta">Overtime {formatDuration(totals.overtimeMinutes)}</div>
        </article>

        <article className="card stat-card amber">
          <div className="stat-top">
            <span className="stat-label">Late arrivals</span>
            <span className="stat-icon">
              <Timer size={19} />
            </span>
          </div>
          <div className="stat-value">{totals.lateDays}</div>
          <div className="stat-meta">{totals.earlyLeaveDays} early {totals.earlyLeaveDays === 1 ? 'leave' : 'leaves'}</div>
        </article>

        <article className="card stat-card red">
          <div className="stat-top">
            <span className="stat-label">Absent days</span>
            <span className="stat-icon">
              <CalendarRange size={19} />
            </span>
          </div>
          <div className="stat-value">{totals.absentDays}</div>
          <div className="stat-meta">{totals.incompleteDays} incomplete {totals.incompleteDays === 1 ? 'day' : 'days'}</div>
        </article>
      </section>

      <section className="card table-card">
        {loading && !data ? (
          <PageLoader label="Building the report…" />
        ) : rows.length === 0 && !error ? (
          <EmptyState
            icon={Users}
            title="No employees to report on"
            text="Add an employee or sync terminal users. The report will then show attendance for the selected period."
          />
        ) : (
          <div className={`table-wrap report-table ${loading ? 'is-refreshing' : ''}`}>
            <div className="table-head" aria-hidden="true">
              <span>Employee</span>
              <span>Present</span>
              <span>Late</span>
              <span>Early</span>
              <span>Absent</span>
              <span>Hours</span>
              <span>Overtime</span>
              <span>Attendance</span>
            </div>
            {rows.map((row) => (
              <div className="table-row report-row" key={row.pin}>
                <span className="cell-employee" data-label="Employee">
                  <Avatar name={row.name} size="sm" />
                  <span className="emp-text">
                    <strong>{row.name}</strong>
                    <small>
                      {row.department || `PIN ${row.pin}`}
                      {row.active ? '' : ' · Inactive'}
                    </small>
                  </span>
                </span>
                <span data-label="Present">
                  <strong>{row.presentDays}</strong>
                </span>
                <span data-label="Late">
                  <strong className={row.lateDays > 0 ? 'text-amber' : ''}>{row.lateDays}</strong>
                </span>
                <span data-label="Early leave">
                  <strong className={row.earlyLeaveDays > 0 ? 'text-orange' : ''}>{row.earlyLeaveDays}</strong>
                </span>
                <span data-label="Absent">
                  <strong className={row.absentDays > 0 ? 'text-red' : ''}>{row.absentDays}</strong>
                </span>
                <span data-label="Hours">
                  <strong>{formatDuration(row.workedMinutes)}</strong>
                  <small className="cell-sub">avg {formatDuration(row.avgMinutes)}/day</small>
                </span>
                <span data-label="Overtime">
                  <strong className={row.overtimeMinutes > 0 ? 'text-green' : 'muted-value'}>
                    {row.overtimeMinutes > 0 ? formatDuration(row.overtimeMinutes) : '—'}
                  </strong>
                </span>
                <span className="cell-rate" data-label="Attendance">
                  <span className="rate-line">
                    <span className="rate-track">
                      <span
                        className={`rate-fill ${row.attendanceRate < 80 ? 'low' : ''}`}
                        style={{ width: `${Math.min(100, Math.max(0, row.attendanceRate))}%` }}
                      />
                    </span>
                    <strong>{formatPercent(row.attendanceRate)}</strong>
                  </span>
                  {row.incompleteDays > 0 ? (
                    <small className="cell-sub">{row.incompleteDays} incomplete {row.incompleteDays === 1 ? 'day' : 'days'}</small>
                  ) : null}
                </span>
              </div>
            ))}
          </div>
        )}
      </section>

      <p className="table-note">
        <Info size={15} />
        <span>
          Period {formatDateShort(from)} to {formatDateShort(to)}. Absent days count working days with no punch after the late
          cutoff. Rest days and future days are left out. Present days include late, early leave and incomplete days.
        </span>
      </p>
    </div>
  );
}
