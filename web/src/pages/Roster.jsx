import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Plus,
  Trash2,
  Calendar,
  ChevronLeft,
  ChevronRight,
  UserPlus,
  X,
} from 'lucide-react';
import { api } from '../api.js';
import {
  formatDateShort,
  todayStr,
  addDays,
  startOfMonthStr,
  endOfMonthStr,
  DAY_SHORT,
  parseDateStr,
  toDateStr,
} from '../utils.js';
import {
  Avatar,
  EmptyState,
  ErrorBanner,
  Modal,
  Notice,
  PageLoader,
  Spinner,
  useToast,
} from '../components/ui.jsx';

const WEEKDAYS = [1, 2, 3, 4, 5, 6, 0]; // Mon-Sun

export default function RosterPage() {
  const toast = useToast();
  const [shifts, setShifts] = useState([]);
  const [employees, setEmployees] = useState([]);
  const [roster, setRoster] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [viewMonth, setViewMonth] = useState(() => {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-01`;
  });
  const [modal, setModal] = useState(null); // { employeeId, shiftId, dayOfWeek, effectiveDate, effectiveFrom, effectiveTo }
  const [form, setForm] = useState({
    employeeId: '',
    shiftId: '',
    dayOfWeek: null,
    effectiveDate: '',
    effectiveFrom: '',
    effectiveTo: '',
  });
  const [formError, setFormError] = useState('');
  const [saving, setSaving] = useState(false);

  const loadShifts = useCallback(async () => {
    try {
      const data = await api.shifts();
      setShifts(data);
    } catch (err) {
      // ignore
    }
  }, []);

  const loadEmployees = useCallback(async () => {
    try {
      const result = await api.employees();
      setEmployees(result.employees.filter(e => e.active));
    } catch (err) {
      // ignore
    }
  }, []);

  const loadRoster = useCallback(async () => {
    const from = startOfMonthStr(viewMonth);
    const to = endOfMonthStr(viewMonth);
    try {
      const data = await api.roster({ from, to });
      setRoster(data);
    } catch (err) {
      setError(err.message);
    }
  }, [viewMonth]);

  useEffect(() => {
    loadShifts();
    loadEmployees();
  }, [loadShifts, loadEmployees]);

  useEffect(() => {
    loadRoster();
  }, [loadRoster]);

  const prevMonth = () => {
    const d = parseDateStr(viewMonth);
    if (d) setViewMonth(toDateStr(new Date(d.getFullYear(), d.getMonth() - 1, 1)));
  };
  const nextMonth = () => {
    const d = parseDateStr(viewMonth);
    if (d) setViewMonth(toDateStr(new Date(d.getFullYear(), d.getMonth() + 1, 1)));
  };

  const getRosterForDay = (employeeId, dateStr) => {
    return roster.find(r =>
      r.employee_shift.employee_id === employeeId &&
      ((r.employee_shift.effective_date === dateStr) ||
       (r.employee_shift.day_of_week !== null &&
        r.employee_shift.effective_date === null &&
        parseDateStr(dateStr) &&
        parseDateStr(dateStr).getDay() === r.employee_shift.day_of_week &&
        dateStr >= r.employee_shift.effective_from &&
        (r.employee_shift.effective_to === null || dateStr <= r.employee_shift.effective_to))
      )
    );
  };

  const openAssign = (employee, dateStr) => {
    const existing = getRosterForDay(employee.id, dateStr);
    const d = parseDateStr(dateStr);
    const dayOfWeek = d ? d.getDay() : null;
    setForm({
      employeeId: employee.id,
      shiftId: existing?.employee_shift.shift_id || '',
      dayOfWeek: existing?.employee_shift.day_of_week ?? dayOfWeek,
      effectiveDate: existing?.employee_shift.effective_date || '',
      effectiveFrom: existing?.employee_shift.effective_from || dateStr,
      effectiveTo: existing?.employee_shift.effective_to || '',
    });
    setFormError('');
    setModal({ employee, date: dateStr, existing });
  };

  const closeModal = () => setModal(null);

  const handleSubmit = async (e) => {
    e.preventDefault();
    setFormError('');
    if (!form.shiftId) {
      setFormError('Choose a shift.');
      return;
    }
    if (!form.effectiveFrom) {
      setFormError('Enter a start date.');
      return;
    }
    setSaving(true);
    try {
      const payload = {
        employee_id: form.employeeId,
        shift_id: Number(form.shiftId),
        day_of_week: form.dayOfWeek !== null && form.dayOfWeek !== '' ? Number(form.dayOfWeek) : null,
        effective_date: form.effectiveDate || null,
        effective_from: form.effectiveFrom,
        effective_to: form.effectiveTo || null,
      };
      if (modal.existing) {
        // Delete old and create new (simpler than update)
        await api.deleteEmployeeShift(modal.existing.employee_shift.id);
      }
      await api.createEmployeeShift(form.employeeId, payload);
      toast.success('Roster assignment saved.');
      closeModal();
      loadRoster();
    } catch (err) {
      setFormError(err.message);
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async (entry) => {
    if (!window.confirm(`Remove this shift assignment for ${entry.employee_name}?`)) return;
    try {
      await api.deleteEmployeeShift(entry.employee_shift.employee_id, entry.employee_shift.id);
      toast.success('Assignment removed.');
      loadRoster();
    } catch (err) {
      toast.error(err.message);
    }
  };

  const monthLabel = viewMonth ? parseDateStr(viewMonth).toLocaleDateString('en-GB', { month: 'long', year: 'numeric' }) : '';

  const calendarDays = useMemo(() => {
    if (!viewMonth) return [];
    const start = parseDateStr(startOfMonthStr(viewMonth));
    const end = parseDateStr(endOfMonthStr(viewMonth));
    if (!start || !end) return [];
    const days = [];
    const firstDay = start.getDay(); // 0=Sun
    const offset = (firstDay + 6) % 7; // Monday first
    const calendarStart = addDays(toDateStr(start), -offset);
    let current = calendarStart;
    while (current <= toDateStr(end) || parseDateStr(current).getDay() !== 1) {
      days.push(current);
      current = addDays(current, 1);
      if (days.length > 42) break; // max 6 weeks
    }
    return days;
  }, [viewMonth]);

  if (loading) return <PageLoader label="Loading roster…" />;
  if (error) return <ErrorBanner message={error} onRetry={loadRoster} />;

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">Schedule</div>
          <h1>Roster</h1>
          <p className="page-sub">Assign shifts to employees by day or specific dates. Click a cell to assign or change.</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn btn-primary" onClick={loadRoster}>
            <Calendar size={16} /> Refresh
          </button>
        </div>
      </header>

      <div className="roster-header">
        <button type="button" className="btn btn-secondary" onClick={prevMonth}><ChevronLeft size={18} /></button>
        <h2>{monthLabel}</h2>
        <button type="button" className="btn btn-secondary" onClick={nextMonth}><ChevronRight size={18} /></button>
      </div>

      {employees.length === 0 ? (
        <EmptyState icon={UserPlus} title="No employees" text="Add employees first to build a roster." />
      ) : shifts.length === 0 ? (
        <EmptyState icon={Calendar} title="No shifts" text="Create shifts on the Shifts page before building a roster." />
      ) : (
        <div className="roster-table-wrapper">
          <table className="roster-table" role="grid">
            <thead>
              <tr>
                <th className="sticky-col">Employee</th>
                {WEEKDAYS.map((d) => (
                  <th key={d} className="day-header">
                    {DAY_SHORT[d]}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {employees.map((emp) => (
                <tr key={emp.id}>
                  <td className="sticky-col employee-cell">
                    <Avatar name={emp.name} size="sm" />
                    <span>{emp.name}</span>
                  </td>
                  {calendarDays.map((dateStr, idx) => {
                    const isCurrentMonth = dateStr.startsWith(viewMonth.slice(0, 7));
                    const entry = getRosterForDay(emp.id, dateStr);
                    const isWeekend = idx % 7 === 5 || idx % 7 === 6;
                    return (
                      <td
                        key={dateStr}
                        className={`roster-cell ${!isCurrentMonth ? 'other-month' : ''} ${isWeekend ? 'weekend' : ''} ${entry ? 'has-shift' : ''}`}
                        onClick={() => openAssign(emp, dateStr)}
                      >
                        <div className="cell-date">{parseDateStr(dateStr).getDate()}</div>
                        {entry && (
                          <div
                            className="cell-shift"
                            style={{ background: entry.shift.color }}
                            onClick={(e) => { e.stopPropagation(); handleDelete(entry); }}
                          >
                            {entry.shift.name}
                          </div>
                        )}
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {modal && (
        <Modal
          title={modal.existing ? 'Edit assignment' : 'Assign shift'}
          subtitle={modal.employee ? `${modal.employee.name} · ${formatDateShort(modal.date)}` : ''}
          onClose={closeModal}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={closeModal} disabled={saving}>Cancel</button>
              {modal.existing && (
                <button type="button" className="btn btn-danger-soft" onClick={() => handleDelete(modal.existing)} disabled={saving}>
                  <Trash2 size={16} /> Remove
                </button>
              )}
              <button type="submit" form="roster-form" className="btn btn-primary" disabled={saving}>
                {saving ? <Spinner size={16} /> : <Save size={16} />}
                {saving ? 'Saving…' : modal.existing ? 'Update' : 'Assign'}
              </button>
            </>
          }
        >
          {formError && <Notice tone="error">{formError}</Notice>}
          <form id="roster-form" onSubmit={handleSubmit} className="form-grid">
            <label className="field">
              <span>Employee</span>
              <select value={form.employeeId} onChange={(e) => setForm({ ...form, employeeId: e.target.value })} disabled>
                {employees.map((e) => <option key={e.id} value={e.id}>{e.name}</option>)}
              </select>
            </label>
            <label className="field">
              <span>Shift</span>
              <select value={form.shiftId} onChange={(e) => setForm({ ...form, shiftId: e.target.value })} required>
                <option value="">Choose a shift</option>
                {shifts.map((s) => <option key={s.id} value={s.id}>{s.name} ({s.start_time}–{s.end_time})</option>)}
              </select>
            </label>
            <label className="field">
              <span>Repeat weekly on</span>
              <select value={form.dayOfWeek ?? ''} onChange={(e) => setForm({ ...form, dayOfWeek: e.target.value ? Number(e.target.value) : null })}>
                <option value="">Specific date only</option>
                {WEEKDAYS.map((d) => (
                  <option key={d} value={d}>{DAY_SHORT[d]}</option>
                ))}
              </select>
              <small>Leave as "Specific date only" for one-off assignments.</small>
            </label>
            <label className="field">
              <span>Start date</span>
              <input type="date" value={form.effectiveFrom} onChange={(e) => setForm({ ...form, effectiveFrom: e.target.value })} required />
            </label>
            <label className="field">
              <span>End date <em>optional</em></span>
              <input type="date" value={form.effectiveTo} onChange={(e) => setForm({ ...form, effectiveTo: e.target.value })} />
              <small>Leave empty for indefinite.</small>
            </label>
            <label className="field">
              <span>Specific date <em>optional</em></span>
              <input type="date" value={form.effectiveDate} onChange={(e) => setForm({ ...form, effectiveDate: e.target.value })} />
              <small>Overrides the weekly pattern for this exact date.</small>
            </label>
          </form>
        </Modal>
      )}
    </div>
  );
}