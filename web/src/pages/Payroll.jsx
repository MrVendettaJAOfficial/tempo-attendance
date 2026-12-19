import { useCallback, useEffect, useState } from 'react';
import { Clock, Timer, Users, Wallet } from 'lucide-react';
import { api } from '../api.js';
import { formatDuration, todayStr } from '../utils.js';
import { Avatar, EmptyState, ErrorBanner, PageLoader, useToast } from '../components/ui.jsx';
import ExportButtons from '../components/ExportButtons.jsx';

function money(value, currency) {
  const amount = Number(value) || 0;
  return `${amount.toFixed(2)} ${currency || ''}`.trim();
}

export default function PayrollPage() {
  const toast = useToast();
  const today = todayStr();
  const [month, setMonth] = useState(today.slice(0, 7));
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');

  const load = useCallback(async () => {
    if (!month) return;
    setError('');
    setLoading(true);
    try {
      const result = await api.payroll({ month });
      setData(result);
    } catch (err) {
      setError(err.message);
    } finally {
      setLoading(false);
    }
  }, [month]);

  useEffect(() => {
    load();
  }, [load]);

  const rows = data?.rows || [];
  const totals = data?.totals || { workedMinutes: 0, overtimeMinutes: 0, totalPay: 0, employees: 0 };
  const currency = data?.currency || '';

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">Monthly salary</div>
          <h1>Payroll</h1>
          <p className="page-sub">
            The software totals each employee&apos;s regular hours and overtime for the month, then calculates the salary with your rates.
          </p>
        </div>
        <div className="page-actions">
          <ExportButtons kind="payroll" params={{ month }} disabled={!rows.length || loading} />
        </div>
      </header>

      <section className="card filter-card" aria-label="Payroll filters">
        <div className="filter-row">
          <label className="compact-field">
            <span>Month</span>
            <input type="month" value={month} onChange={(event) => setMonth(event.target.value)} />
          </label>
        </div>
        <div className="filter-foot">
          <span className="chip-label">Rates are set on the Device page and per employee on the Employees page.</span>
          <span className="result-count">
            {data ? `${data.from} to ${data.to}` : ''}
          </span>
        </div>
      </section>

      {error ? <ErrorBanner message={error} onRetry={load} /> : null}

      <section className="stats-grid" aria-label="Payroll totals">
        <article className="card stat-card dark">
          <div className="stat-top">
            <span className="stat-label">Total salary</span>
            <span className="stat-icon">
              <Wallet size={19} />
            </span>
          </div>
          <div className="stat-value stat-value-text">{money(totals.totalPay, currency)}</div>
          <div className="stat-meta">{totals.employees} employees</div>
        </article>
        <article className="card stat-card green">
          <div className="stat-top">
            <span className="stat-label">Hours worked</span>
            <span className="stat-icon">
              <Clock size={19} />
            </span>
          </div>
          <div className="stat-value stat-value-text">{formatDuration(totals.workedMinutes)}</div>
          <div className="stat-meta">Regular {formatDuration(totals.regularMinutes)}</div>
        </article>
        <article className="card stat-card amber">
          <div className="stat-top">
            <span className="stat-label">Overtime</span>
            <span className="stat-icon">
              <Timer size={19} />
            </span>
          </div>
          <div className="stat-value stat-value-text">{formatDuration(totals.overtimeMinutes)}</div>
          <div className="stat-meta">Paid at each overtime rate</div>
        </article>
        <article className="card stat-card blue">
          <div className="stat-top">
            <span className="stat-label">Employees</span>
            <span className="stat-icon">
              <Users size={19} />
            </span>
          </div>
          <div className="stat-value">{totals.employees}</div>
          <div className="stat-meta">Active employees in this month</div>
        </article>
      </section>

      <section className="card table-card">
        {loading && !data ? (
          <PageLoader label="Calculating payroll…" />
        ) : rows.length === 0 && !error ? (
          <EmptyState
            icon={Wallet}
            title="No payroll data for this month"
            text="Add employees and attendance, then set the hourly rate and overtime rate."
          />
        ) : (
          <div className={`table-wrap payroll-table ${loading ? 'is-refreshing' : ''}`}>
            <div className="table-head" aria-hidden="true">
              <span>Employee</span>
              <span>Present</span>
              <span>Worked</span>
              <span>Overtime</span>
              <span>Hourly rate</span>
              <span>Overtime rate</span>
              <span>Total salary</span>
            </div>
            {rows.map((row) => (
              <div className="table-row report-row" key={row.pin}>
                <span className="cell-employee" data-label="Employee">
                  <Avatar name={row.name} size="sm" />
                  <span className="emp-text">
                    <strong>{row.name}</strong>
                    <small>
                      {row.department || `PIN ${row.pin}`} · {row.ruleType === 'multiple' ? 'Multiple sessions' : 'Single session'}
                    </small>
                  </span>
                </span>
                <span data-label="Present">
                  <strong>{row.presentDays}</strong>
                  {row.lateDays > 0 ? <small className="cell-sub">{row.lateDays} late</small> : null}
                </span>
                <span data-label="Worked">
                  <strong>{formatDuration(row.workedMinutes)}</strong>
                  <small className="cell-sub">regular {formatDuration(row.regularMinutes)}</small>
                </span>
                <span data-label="Overtime">
                  <strong className={row.overtimeMinutes > 0 ? 'text-green' : 'muted-value'}>
                    {row.overtimeMinutes > 0 ? formatDuration(row.overtimeMinutes) : '—'}
                  </strong>
                </span>
                <span data-label="Hourly rate">
                  <strong>{money(row.hourlyRate, currency)}</strong>
                </span>
                <span data-label="Overtime rate">
                  <strong>{money(row.overtimeRate, currency)}</strong>
                </span>
                <span data-label="Total salary">
                  <strong className="salary-value">{money(row.totalPay, currency)}</strong>
                  <small className="cell-sub">
                    base {money(row.regularPay, currency)} + OT {money(row.overtimePay, currency)}
                  </small>
                </span>
              </div>
            ))}
          </div>
        )}
      </section>

      <p className="table-note">
        <span>
          Regular hours are all worked hours minus overtime. Overtime is time past each employee&apos;s duty hours. Work on a rest day is
          all overtime. Salary = regular hours × hourly rate + overtime hours × overtime rate. You can change every rate at any time.
        </span>
      </p>
    </div>
  );
}
