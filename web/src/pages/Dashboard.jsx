import { useCallback, useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import {
  ArrowRight,
  BarChart3,
  Clock,
  Cpu,
  Database,
  LogIn,
  RefreshCw,
  Timer,
  UserPlus,
  Users,
  Zap,
} from 'lucide-react';
import { api } from '../api.js';
import {
  DAY_SHORT,
  formatDateLong,
  formatDateShort,
  formatPercent,
  formatTime,
  greetingForNow,
  timeAgo,
} from '../utils.js';
import {
  Avatar,
  EmptyState,
  ErrorBanner,
  PageLoader,
  StatusBadge,
  SyncButton,
} from '../components/ui.jsx';

function ActivityBadge({ log }) {
  if (log.activityType === 'out') return <span className="badge badge-slate">Checked out</span>;
  if (log.isLate) return <span className="badge badge-amber">Late in</span>;
  return <span className="badge badge-green">On time</span>;
}

function activityLabel(log) {
  if (log.activityType === 'in') return log.isLate ? 'checked in late' : 'checked in';
  if (log.activityType === 'out') return 'checked out';
  return 'recorded a punch';
}

export default function Dashboard() {
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');

  const load = useCallback(async () => {
    try {
      setError('');
      const result = await api.dashboard();
      setData(result);
    } catch (err) {
      setError(err.message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  if (loading && !data) return <PageLoader label="Opening your dashboard…" />;
  if (!data) {
    return (
      <div className="page">
        <ErrorBanner message={error || 'The dashboard could not load.'} onRetry={load} />
      </div>
    );
  }

  const { stats, week, recent, notIn, notInCount, device } = data;
  const waiting = stats.pending + stats.absent;
  const maxBar = Math.max(stats.employeeCount, ...week.days.map((day) => day.checkedIn), 1);
  const ringRadius = 50;
  const ringCircumference = 2 * Math.PI * ringRadius;
  const ringPercent = stats.isWorkday ? Math.min(100, Math.max(0, stats.attendanceRate)) : 0;
  const ringOffset = ringCircumference * (1 - ringPercent / 100);

  const deviceChip = !device.configured
    ? { label: 'Not set up', tone: 'idle' }
    : data.lastSyncStatus === 'error'
      ? { label: 'Needs attention', tone: 'warn' }
      : data.lastSuccessAt
        ? { label: 'Synced', tone: 'ok' }
        : { label: 'Ready to sync', tone: 'idle' };

  const recentHasOlder = recent.some((item) => item.date !== data.date);

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">{formatDateLong(data.date)}</div>
          <h1>{greetingForNow()}</h1>
          <p className="page-sub">Here is how your team is checking in today. Everything is saved on this PC.</p>
        </div>
        <div className="page-actions">
          <SyncButton label="Sync terminal" onSynced={load} />
        </div>
      </header>

      {error ? <ErrorBanner message={error} onRetry={load} /> : null}

      {stats.employeeCount === 0 ? (
        <section className="card setup-card">
          <div className="setup-copy">
            <span className="section-kicker">Set up in three steps</span>
            <h2>Connect your ZKTeco terminal and start tracking</h2>
            <p>
              Add the terminal IP address, sync the users and punches, then set your working hours. The app
              keeps every record in a local database.
            </p>
            <Link to="/device" className="btn btn-primary">
              <Cpu size={16} />
              Open device setup
              <ArrowRight size={15} />
            </Link>
          </div>
          <ol className="setup-steps">
            <li>
              <span className="setup-num">1</span>
              <div>
                <strong>Connect</strong>
                <span>Enter the terminal IP and test the link.</span>
              </div>
            </li>
            <li>
              <span className="setup-num">2</span>
              <div>
                <strong>Sync</strong>
                <span>Import terminal users and attendance punches.</span>
              </div>
            </li>
            <li>
              <span className="setup-num">3</span>
              <div>
                <strong>Review</strong>
                <span>Set work hours and see late arrivals and absences.</span>
              </div>
            </li>
          </ol>
        </section>
      ) : null}

      <section className="stats-grid" aria-label="Today's numbers">
        <article className="card stat-card green">
          <div className="stat-top">
            <span className="stat-label">Checked in</span>
            <span className="stat-icon">
              <LogIn size={19} />
            </span>
          </div>
          <div className="stat-value">
            {stats.checkedIn}
            <small> / {stats.employeeCount}</small>
          </div>
          <div className="stat-meta">
            {stats.isWorkday ? `${formatPercent(stats.attendanceRate)} of the active team` : 'Rest day today'}
          </div>
        </article>

        <article className="card stat-card amber">
          <div className="stat-top">
            <span className="stat-label">Late arrivals</span>
            <span className="stat-icon">
              <Timer size={19} />
            </span>
          </div>
          <div className="stat-value">{stats.late}</div>
          <div className="stat-meta">
            {stats.checkedIn === 0 ? 'No check-ins yet' : stats.late === 0 ? 'Everyone on time so far' : `After ${formatTime(stats.lateAfter)}`}
          </div>
        </article>

        <article className={`card stat-card ${stats.absent > 0 ? 'red' : 'slate'}`}>
          <div className="stat-top">
            <span className="stat-label">{stats.pending > 0 ? 'Awaiting check-in' : 'Not checked in'}</span>
            <span className="stat-icon">
              <Users size={19} />
            </span>
          </div>
          <div className="stat-value">{waiting}</div>
          <div className="stat-meta">
            {!stats.isWorkday
              ? 'Today is a rest day'
              : stats.pending > 0
                ? `${stats.pending} still to arrive${stats.absent > 0 ? ` · ${stats.absent} absent` : ''}`
                : stats.absent > 0
                  ? `${stats.absent} absent with no punch`
                  : 'Everyone has a punch today'}
          </div>
        </article>

        <article className="card stat-card dark">
          <div className="stat-top">
            <span className="stat-label">On-time rate</span>
            <span className="stat-icon">
              <Zap size={19} />
            </span>
          </div>
          <div className="stat-value">{formatPercent(stats.onTimeRate)}</div>
          <div className="stat-meta">
            {stats.checkedIn > 0 ? `${stats.onTime} of ${stats.checkedIn} checked in on time` : 'Waiting for the first punch'}
          </div>
        </article>
      </section>

      <div className="dash-grid">
        <section className="card chart-card">
          <div className="section-head">
            <div>
              <span className="section-kicker">Weekly overview</span>
              <h2>This week&apos;s check-ins</h2>
            </div>
            <div className="chart-legend">
              <span>
                <i className="legend-dot ontime" /> On time
              </span>
              <span>
                <i className="legend-dot late" /> Late
              </span>
            </div>
          </div>

          {stats.employeeCount === 0 ? (
            <EmptyState
              icon={BarChart3}
              title="No team data yet"
              text="Once employees or terminal users are added, their weekly check-ins will appear here."
            >
              <Link to="/employees" className="btn btn-secondary btn-sm">
                <UserPlus size={15} />
                Add employees
              </Link>
            </EmptyState>
          ) : (
            <div className="bar-chart" role="img" aria-label="Check-ins for each day of this week">
              {week.days.map((day) => {
                const height = day.checkedIn > 0 ? Math.max(5, (day.checkedIn / maxBar) * 100) : 0;
                return (
                  <div
                    key={day.date}
                    className={`bar-col ${day.isToday ? 'is-today' : ''} ${day.isWorkday ? '' : 'is-off'} ${day.isFuture ? 'is-future' : ''}`}
                    title={`${DAY_SHORT[day.weekday]} ${day.date.slice(8, 10)}: ${day.checkedIn} checked in, ${day.late} late, ${day.onTime} on time`}
                  >
                    <div className="bar-value">{day.isFuture ? '' : day.checkedIn > 0 ? day.checkedIn : ''}</div>
                    <div className="bar-track">
                      {!day.isFuture && day.checkedIn > 0 ? (
                        <div className="bar-stack" style={{ height: `${height}%` }}>
                          {day.late > 0 ? <span className="bar-seg late" style={{ flex: day.late }} /> : null}
                          {day.onTime > 0 ? <span className="bar-seg ontime" style={{ flex: day.onTime }} /> : null}
                        </div>
                      ) : null}
                      {!day.isFuture && day.checkedIn === 0 ? <span className="bar-empty" /> : null}
                    </div>
                    <div className="bar-day">
                      <strong>{DAY_SHORT[day.weekday]}</strong>
                      <span>{Number(day.date.slice(8, 10))}</span>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
          <div className="chart-foot">
            <span>
              <CalendarDaysMini /> Week of {formatDateShort(week.start)} to {formatDateShort(week.end)}
            </span>
            <span>{stats.employeeCount} active {stats.employeeCount === 1 ? 'employee' : 'employees'}</span>
          </div>
        </section>

        <section className="card snapshot-card">
          <div className="section-head">
            <div>
              <span className="section-kicker">Today</span>
              <h2>Team snapshot</h2>
            </div>
          </div>

          <div className="snapshot-ring">
            <svg viewBox="0 0 120 120" aria-hidden="true">
              <circle className="ring-bg" cx="60" cy="60" r={ringRadius} />
              <circle
                className={`ring-fg ${stats.isWorkday ? '' : 'is-off'}`}
                cx="60"
                cy="60"
                r={ringRadius}
                strokeDasharray={ringCircumference}
                strokeDashoffset={stats.isWorkday ? ringOffset : ringCircumference}
              />
            </svg>
            <div className="ring-center">
              <strong>{stats.isWorkday ? formatPercent(stats.attendanceRate) : 'Off'}</strong>
              <span>{stats.isWorkday ? 'checked in' : 'rest day'}</span>
            </div>
          </div>

          <div className="snapshot-legend">
            {stats.isWorkday ? (
              <>
                <div className="legend-row">
                  <span>
                    <i className="legend-dot ontime" /> On time
                  </span>
                  <strong>{stats.onTime}</strong>
                </div>
                <div className="legend-row">
                  <span>
                    <i className="legend-dot late" /> Late
                  </span>
                  <strong>{stats.late}</strong>
                </div>
                <div className="legend-row">
                  <span>
                    <i className="legend-dot idle" /> {stats.pending > 0 ? 'Still to arrive' : 'Awaiting check-in'}
                  </span>
                  <strong>{stats.pending}</strong>
                </div>
                <div className="legend-row">
                  <span>
                    <i className="legend-dot absent" /> Absent
                  </span>
                  <strong>{stats.absent}</strong>
                </div>
              </>
            ) : (
              <div className="legend-row">
                <span>
                  <i className="legend-dot idle" /> Rest day · {stats.checkedIn} checked in
                </span>
                <strong>{stats.checkedIn}</strong>
              </div>
            )}
          </div>

          <div className="snapshot-foot">
            <Clock size={14} />
            <span>
              Work hours {formatTime(stats.workdayStart)} – {formatTime(stats.workdayEnd)}
            </span>
          </div>
        </section>
      </div>

      <div className="dash-grid lower">
        <section className="card recent-card">
          <div className="section-head">
            <div>
              <span className="section-kicker">Latest punches</span>
              <h2>{recentHasOlder ? 'Recent activity' : "Today's activity"}</h2>
            </div>
            <Link to="/attendance" className="text-link">
              View attendance <ArrowRight size={14} />
            </Link>
          </div>

          {recent.length === 0 ? (
            <EmptyState
              icon={Clock}
              title="No punches yet"
              text="Connect your ZKTeco terminal and run a sync. New check-ins will show up here."
            >
              <Link to="/device" className="btn btn-secondary btn-sm">
                <Cpu size={15} />
                Open device setup
              </Link>
            </EmptyState>
          ) : (
            <div className="activity-list">
              {recent.map((log) => (
                <div className="activity-item" key={log.id}>
                  <Avatar name={log.name} />
                  <div className="activity-main">
                    <div className="activity-title">
                      <strong>{log.name}</strong>
                      <ActivityBadge log={log} />
                    </div>
                    <span className="activity-sub">
                      {log.department || `PIN ${log.pin}`} · {activityLabel(log)}
                      {log.source === 'manual' ? ' · Manual entry' : ` · ${log.verifyMode}`}
                    </span>
                  </div>
                  <div className="activity-time">
                    <time>{log.date === data.date ? formatTime(log.time) : `${formatDateShort(log.date)}, ${formatTime(log.time)}`}</time>
                    <span>{timeAgo(log.punchTime)}</span>
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>

        <div className="side-stack">
          <section className="device-mini">
            <div className="device-mini-top">
              <span className="device-icon">
                <Cpu size={20} />
              </span>
              <span className={`status-chip status-${deviceChip.tone}`}>
                <span className="dot" />
                {deviceChip.label}
              </span>
            </div>
            <h2>ZKTeco terminal</h2>
            <p className="device-address">
              {device.configured ? `${device.ip}:${device.port}` : 'No terminal address saved yet'}
            </p>

            <dl className="device-meta">
              <div>
                <dt>Last synced</dt>
                <dd>{data.lastSuccessAt ? timeAgo(data.lastSuccessAt) : 'Never'}</dd>
              </div>
              <div>
                <dt>Not checked out</dt>
                <dd>{stats.notCheckedOut}</dd>
              </div>
            </dl>

            {data.lastSyncStatus === 'error' && data.lastSyncMessage ? (
              <p className="device-error">{data.lastSyncMessage}</p>
            ) : null}

            <div className="device-actions">
              <SyncButton className="btn-lime" label="Sync now" onSynced={load} />
              <Link to="/device" className="btn btn-ghost-light">
                Device settings
              </Link>
            </div>
          </section>

          <section className="card notin-card">
            <div className="section-head">
              <div>
                <span className="section-kicker">Follow up</span>
                <h2>{!stats.isWorkday ? 'Rest day' : notInCount === 0 ? 'Everyone is in' : 'Not checked in yet'}</h2>
              </div>
              {stats.isWorkday ? <span className="count-pill">{notInCount}</span> : null}
            </div>

            {notIn.length === 0 ? (
              <p className="muted-copy">
                {!stats.isWorkday
                  ? 'There is no attendance to track on a rest day. Punches still count as overtime.'
                  : 'Everyone on the active team has at least one punch today.'}
              </p>
            ) : (
              <div className="notin-list">
                {notIn.map((person) => (
                  <div className="notin-item" key={person.pin}>
                    <Avatar name={person.name} size="sm" />
                    <div>
                      <strong>{person.name}</strong>
                      <span>{person.department || `PIN ${person.pin}`}</span>
                    </div>
                    <StatusBadge status={person.status} />
                  </div>
                ))}
              </div>
            )}

            {notInCount > notIn.length ? (
              <Link to="/attendance" className="text-link notin-link">
                See all in Attendance <ArrowRight size={14} />
              </Link>
            ) : null}
          </section>
        </div>
      </div>
    </div>
  );
}

function CalendarDaysMini() {
  return <Clock size={14} />;
}
