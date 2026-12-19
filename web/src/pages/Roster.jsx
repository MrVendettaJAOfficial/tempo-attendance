import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Plus,
  Trash2,
  Calendar,
  ChevronLeft,
  ChevronRight,
  UserPlus,
  Save,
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
  const [bulkForm, setBulkForm] = useState({
    employeeIds: [],
    shiftIds: [],
    daysOfWeek: [],
    effectiveFrom: '',
    effectiveTo: '',
    effectiveDate: '',
  });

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
    } finally {
      setLoading(false);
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
      r.employeeShift.employeeId === employeeId &&
      ((r.employeeShift.effectiveDate === dateStr) ||
       (r.employeeShift.dayOfWeek !== null &&
        r.employeeShift.effectiveDate === null &&
        parseDateStr(dateStr) &&
        parseDateStr(dateStr).getDay() === r.employeeShift.dayOfWeek &&
        dateStr >= r.employeeShift.effectiveFrom &&
        (r.employeeShift.effectiveTo === null || dateStr <= r.employeeShift.effectiveTo))
      )
    );
  };

  const openAssign = (employee, dateStr) => {
    const existing = employee ? getRosterForDay(employee.id, dateStr) : null;
    const d = parseDateStr(dateStr);
    const dayOfWeek = d ? d.getDay() : null;
    setForm({
      employeeId: employee ? employee.id : '',
      shiftId: existing?.employeeShift.shiftId || '',
      dayOfWeek: existing?.employeeShift.dayOfWeek ?? dayOfWeek,
      effectiveDate: existing?.employeeShift.effectiveDate || '',
      effectiveFrom: existing?.employeeShift.effectiveFrom || dateStr,
      effectiveTo: existing?.employeeShift.effectiveTo || '',
    });
    setFormError('');
    setModal({ employee, date: dateStr, existing });
  };

  const openBulk = (dateStr) => {
    setBulkForm({
      employeeIds: [],
      shiftIds: [],
      daysOfWeek: [],
      effectiveFrom: dateStr,
      effectiveTo: '',
      effectiveDate: '',
    });
    setFormError('');
    setModal({ bulk: true, date: dateStr });
  };

  const closeModal = () => setModal(null);

  const toggleBulk = (key, value) => {
    setBulkForm((current) => {
      const list = current[key];
      return {
        ...current,
        [key]: list.includes(value) ? list.filter((item) => item !== value) : [...list, value],
      };
    });
  };

  const handleBulkSubmit = async (e) => {
    e.preventDefault();
    setFormError('');
    if (bulkForm.employeeIds.length === 0) {
      setFormError('Select at least one employee.');
      return;
    }
    if (bulkForm.shiftIds.length === 0) {
      setFormError('Select at least one shift.');
      return;
    }
    if (bulkForm.daysOfWeek.length === 0 && !bulkForm.effectiveDate) {
      setFormError('Choose at least one weekday or a specific date.');
      return;
    }
    if (!bulkForm.effectiveFrom) {
      setFormError('Enter a start date.');
      return;
    }
    if (bulkForm.effectiveTo && bulkForm.effectiveTo < bulkForm.effectiveFrom) {
      setFormError('End date cannot be earlier than the start date.');
      return;
    }
    if (
      bulkForm.effectiveDate &&
      (bulkForm.effectiveDate < bulkForm.effectiveFrom ||
        (bulkForm.effectiveTo && bulkForm.effectiveDate > bulkForm.effectiveTo))
    ) {
      setFormError('Specific date must be within the start and end date.');
      return;
    }
    setSaving(true);
    try {
      const result = await api.bulkAssignShifts({
        employeeIds: bulkForm.employeeIds,
        shiftIds: bulkForm.shiftIds,
        daysOfWeek: bulkForm.daysOfWeek,
        effectiveFrom: bulkForm.effectiveFrom,
        effectiveTo: bulkForm.effectiveTo || null,
        effectiveDate: bulkForm.effectiveDate || null,
      });
      toast.success(result.message);
      closeModal();
      loadRoster();
    } catch (err) {
      setFormError(err.message);
    } finally {
      setSaving(false);
    }
  };

  const handleSubmit = async (e) => {
    e.preventDefault();
    setFormError('');
    if (!form.employeeId) {
      setFormError('Choose an employee.');
      return;
    }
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
        employeeId: Number(form.employeeId),
        shiftId: Number(form.shiftId),
        dayOfWeek: form.dayOfWeek !== null && form.dayOfWeek !== '' ? Number(form.dayOfWeek) : null,
        effectiveDate: form.effectiveDate || null,
        effectiveFrom: form.effectiveFrom,
        effectiveTo: form.effectiveTo || null,
      };
      if (modal.existing) {
        // Delete old and create new (simpler than update)
        await api.deleteEmployeeShift(modal.existing.employeeShift.employeeId, modal.existing.employeeShift.id);
      }
      await api.createEmployeeShift(payload.employeeId, payload);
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
    if (!window.confirm(`Remove this shift assignment for ${entry.employeeName}?`)) return;
    try {
      await api.deleteEmployeeShift(entry.employeeShift.employeeId, entry.employeeShift.id);
      toast.success('Assignment removed.');
      if (modal && !modal.bulk && modal.existing?.employeeShift.id === entry.employeeShift.id) closeModal();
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

  const weeks = useMemo(() => {
    const out = [];
    for (let i = 0; i < calendarDays.length; i += 7) out.push(calendarDays.slice(i, i + 7));
    return out;
  }, [calendarDays]);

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
          <button type="button" className="btn btn-secondary" onClick={loadRoster}>
            <Calendar size={16} /> Refresh
          </button>
          <button type="button" className="btn btn-primary" onClick={() => openBulk(todayStr())}>
            <Plus size={16} /> Assign shift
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
            {weeks.map((week) => (
              <tbody key={week[0]}>
                <tr>
                  <th className="sticky-col">
                    {formatDateShort(week[0])} – {formatDateShort(week[6])}
                  </th>
                  {week.map((dateStr) => (
                    <th key={dateStr}>{parseDateStr(dateStr).getDate()}</th>
                  ))}
                </tr>
                {employees.map((emp) => (
                  <tr key={emp.id}>
                    <td className="sticky-col employee-cell">
                      <Avatar name={emp.name} size="sm" />
                      <span>{emp.name}</span>
                    </td>
                    {week.map((dateStr) => {
                      const isCurrentMonth = dateStr.startsWith(viewMonth.slice(0, 7));
                      const entry = getRosterForDay(emp.id, dateStr);
                      const dayOfWeek = parseDateStr(dateStr).getDay();
                      const isWeekend = dayOfWeek === 0 || dayOfWeek === 6;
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
            ))}
          </table>
        </div>
      )}

      {modal && modal.bulk && (
        <Modal
          title="Assign shifts"
          subtitle="Select one or more employees, shifts, and weekdays or a specific date."
          onClose={closeModal}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={closeModal} disabled={saving}>Cancel</button>
              <button type="submit" form="roster-bulk-form" className="btn btn-primary" disabled={saving}>
                {saving ? <Spinner size={16} /> : <Save size={16} />}
                {saving ? 'Saving…' : 'Assign'}
              </button>
            </>
          }
        >
          {formError && <Notice tone="error">{formError}</Notice>}
          <form id="roster-bulk-form" onSubmit={handleBulkSubmit} className="form-grid">
            <div className="field field-full">
              <span>Employees <em>{bulkForm.employeeIds.length} selected</em></span>
              <div className="bulk-checklist">
                {employees.map((e) => (
                  <label key={e.id} className="bulk-check">
                    <input
                      type="checkbox"
                      checked={bulkForm.employeeIds.includes(e.id)}
                      onChange={() => toggleBulk('employeeIds', e.id)}
                    />
                    <span>{e.name}</span>
                  </label>
                ))}
              </div>
              <div className="bulk-checklist-actions">
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => setBulkForm((current) => ({ ...current, employeeIds: employees.map((e) => e.id) }))}
                >
                  Select all
                </button>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => setBulkForm((current) => ({ ...current, employeeIds: [] }))}
                >
                  Clear
                </button>
              </div>
            </div>
            <div className="field field-full">
              <span>Shifts <em>{bulkForm.shiftIds.length} selected</em></span>
              <div className="bulk-checklist">
                {shifts.map((s) => (
                  <label key={s.id} className="bulk-check">
                    <input
                      type="checkbox"
                      checked={bulkForm.shiftIds.includes(s.id)}
                      onChange={() => toggleBulk('shiftIds', s.id)}
                    />
                    <span>{s.name} ({s.startTime}–{s.endTime})</span>
                  </label>
                ))}
              </div>
            </div>
            <div className="field field-full">
              <span>Repeat weekly on <em>optional</em></span>
              <div className="bulk-days">
                {WEEKDAYS.map((d) => {
                  const active = bulkForm.daysOfWeek.includes(d);
                  return (
                    <button
                      key={d}
                      type="button"
                      className={`btn btn-sm ${active ? 'btn-primary' : 'btn-secondary'}`}
                      onClick={() => toggleBulk('daysOfWeek', d)}
                      aria-pressed={active}
                    >
                      {DAY_SHORT[d]}
                    </button>
                  );
                })}
              </div>
              <small>Choose weekdays, a specific date below, or both.</small>
            </div>
            <label className="field">
              <span>Start date</span>
              <input
                type="date"
                value={bulkForm.effectiveFrom}
                onChange={(e) => setBulkForm({ ...bulkForm, effectiveFrom: e.target.value })}
                required
              />
            </label>
            <label className="field">
              <span>End date <em>optional</em></span>
              <input
                type="date"
                value={bulkForm.effectiveTo}
                onChange={(e) => setBulkForm({ ...bulkForm, effectiveTo: e.target.value })}
              />
              <small>Leave empty for indefinite.</small>
            </label>
            <label className="field">
              <span>Specific date <em>optional</em></span>
              <input
                type="date"
                value={bulkForm.effectiveDate}
                onChange={(e) => setBulkForm({ ...bulkForm, effectiveDate: e.target.value })}
              />
              <small>Overrides the weekly pattern for this exact date.</small>
            </label>
          </form>
        </Modal>
      )}

      {modal && !modal.bulk && (
        <Modal
          title={modal.existing ? 'Edit assignment' : 'Assign shift'}
          subtitle={modal.employee ? `${modal.employee.name} · ${formatDateShort(modal.date)}` : 'Choose an employee, shift and dates.'}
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
              <select value={form.employeeId} onChange={(e) => setForm({ ...form, employeeId: e.target.value })} required>
                <option value="">Choose an employee</option>
                {employees.map((e) => <option key={e.id} value={e.id}>{e.name}</option>)}
              </select>
            </label>
            <label className="field">
              <span>Shift</span>
              <select value={form.shiftId} onChange={(e) => setForm({ ...form, shiftId: e.target.value })} required>
                <option value="">Choose a shift</option>
                {shifts.map((s) => <option key={s.id} value={s.id}>{s.name} ({s.startTime}–{s.endTime})</option>)}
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