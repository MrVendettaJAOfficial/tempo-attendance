import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Building2,
  ChevronRight,
  Pencil,
  Plus,
  Search,
  Trash2,
  UserPlus,
  Users,
} from 'lucide-react';
import { api } from '../api.js';
import {
  formatDateShort,
  formatDateTime,
  formatTime,
  statusMeta,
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
  SyncButton,
  Toggle,
  useToast,
} from '../components/ui.jsx';

function EmployeeModal({ employee, departments, onClose, onSaved }) {
  const toast = useToast();
  const isEdit = Boolean(employee);
  const [form, setForm] = useState({
    pin: employee?.pin || '',
    name: employee?.name || '',
    department: employee?.department || '',
    role: employee?.role || '',
    active: employee?.active ?? true,
    ruleType: employee?.ruleType || 'single',
    requiredHours: employee?.requiredMinutes ? String(employee.requiredMinutes / 60) : '',
    hourlyRate: employee?.hourlyRate ?? '',
    overtimeRate: employee?.overtimeRate ?? '',
  });
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);
  const [removing, setRemoving] = useState(false);
  const busy = saving || removing;

  const update = (key) => (event) => {
    const value = event.target.type === 'checkbox' ? event.target.checked : event.target.value;
    setForm((current) => ({ ...current, [key]: value }));
  };

  const submit = async (event) => {
    event.preventDefault();
    setSaving(true);
    setError('');
    try {
      const parseOptional = (value) => (String(value).trim() === '' ? null : Number(value));
      if (form.requiredHours !== '' && (!Number.isFinite(Number(form.requiredHours)) || Number(form.requiredHours) <= 0)) {
        throw new Error('Enter valid duty hours, for example 8 or 8.5.');
      }
      for (const [label, value] of [['hourly rate', form.hourlyRate], ['overtime rate', form.overtimeRate]]) {
        if (value !== '' && (!Number.isFinite(Number(value)) || Number(value) < 0)) {
          throw new Error(`Enter a valid ${label}, or leave it empty to use the default.`);
        }
      }
      const payload = {
        pin: form.pin.trim(),
        name: form.name.trim(),
        department: form.department.trim(),
        role: form.role.trim(),
        active: form.active,
        ruleType: form.ruleType,
        requiredMinutes: form.requiredHours === '' ? null : Math.round(Number(form.requiredHours) * 60),
        hourlyRate: parseOptional(form.hourlyRate),
        overtimeRate: parseOptional(form.overtimeRate),
      };
      const result = isEdit
        ? await api.updateEmployee(employee.id, payload)
        : await api.createEmployee(payload);
      toast.success(result.message);
      onSaved();
    } catch (err) {
      setError(err.message);
    } finally {
      setSaving(false);
    }
  };

  const remove = async () => {
    const hasHistory = (employee.totalPunches || 0) > 0;
    const message = hasHistory
      ? `Remove ${employee.name}? They have attendance history, so the record will be kept and marked inactive.`
      : `Remove ${employee.name}? This cannot be undone.`;
    if (!window.confirm(message)) return;
    setRemoving(true);
    setError('');
    try {
      const result = await api.deleteEmployee(employee.id);
      toast.success(result.message);
      onSaved();
    } catch (err) {
      setError(err.message);
      setRemoving(false);
    }
  };

  return (
    <Modal
      title={isEdit ? 'Edit employee' : 'Add employee'}
      subtitle={
        isEdit
          ? 'The PIN must match the user ID enrolled on the terminal.'
          : 'Use the same PIN as the user ID on the ZKTeco terminal.'
      }
      onClose={() => (busy ? null : onClose())}
      footer={
        <>
          {isEdit ? (
            <button type="button" className="btn btn-danger-soft" onClick={remove} disabled={busy}>
              {removing ? <Spinner size={16} /> : <Trash2 size={16} />}
              {removing ? 'Removing…' : 'Remove'}
            </button>
          ) : null}
          <span className="foot-spacer" />
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button type="submit" form="employee-form" className="btn btn-primary" disabled={busy}>
            {saving ? <Spinner size={16} /> : isEdit ? <Pencil size={15} /> : <Plus size={16} />}
            {saving ? 'Saving…' : isEdit ? 'Save changes' : 'Add employee'}
          </button>
        </>
      }
    >
      {error ? <Notice tone="error">{error}</Notice> : null}
      <form id="employee-form" className="form-grid" onSubmit={submit}>
        <label className="field">
          <span>PIN / user ID</span>
          <input
            type="text"
            value={form.pin}
            onChange={update('pin')}
            placeholder="e.g. 1001"
            maxLength={32}
            autoComplete="off"
            required
          />
          <small>Letters, numbers, dots, dashes and underscores only.</small>
        </label>
        <label className="field">
          <span>Full name</span>
          <input
            type="text"
            value={form.name}
            onChange={update('name')}
            placeholder="e.g. Amina Yusuf"
            maxLength={100}
            autoComplete="off"
            required
          />
        </label>
        <label className="field">
          <span>
            Department <em>optional</em>
          </span>
          <input
            type="text"
            list="department-suggestions"
            value={form.department}
            onChange={update('department')}
            placeholder="e.g. Finance"
            maxLength={80}
          />
          <datalist id="department-suggestions">
            {departments.map((department) => (
              <option key={department} value={department} />
            ))}
          </datalist>
        </label>
        <label className="field">
          <span>
            Role or title <em>optional</em>
          </span>
          <input
            type="text"
            value={form.role}
            onChange={update('role')}
            placeholder="e.g. Accounts officer"
            maxLength={80}
          />
        </label>
        <label className="field field-full">
          <span>Attendance rule</span>
          <select value={form.ruleType} onChange={update('ruleType')}>
            <option value="single">Single session — first punch is In, last punch is Out</option>
            <option value="multiple">Multiple sessions — punches pair as In/Out, In/Out…</option>
          </select>
          <small>
            Use multiple sessions for split shifts. Example: 10:00–15:00 and 22:00–01:00. A session that ends after midnight can pair with
            the next morning.
          </small>
        </label>
        <label className="field">
          <span>
            Duty hours <em>optional</em>
          </span>
          <input
            type="number"
            min="0.5"
            max="24"
            step="0.25"
            value={form.requiredHours}
            onChange={update('requiredHours')}
            placeholder="Use global default"
          />
          <small>Hours before overtime starts. Empty uses the Device page default.</small>
        </label>
        <label className="field">
          <span>
            Hourly rate <em>optional</em>
          </span>
          <input
            type="number"
            min="0"
            step="0.01"
            value={form.hourlyRate}
            onChange={update('hourlyRate')}
            placeholder="Use global default"
          />
          <small>Empty uses the Device page rate.</small>
        </label>
        <label className="field">
          <span>
            Overtime rate per hour <em>optional</em>
          </span>
          <input
            type="number"
            min="0"
            step="0.01"
            value={form.overtimeRate}
            onChange={update('overtimeRate')}
            placeholder="Use global default"
          />
          <small>Empty uses the Device page rate.</small>
        </label>
        {isEdit ? (
          <div className="field field-full toggle-field">
            <div>
              <span>Active employee</span>
              <small>Inactive employees are hidden from the dashboard and new attendance records.</small>
            </div>
            <Toggle
              checked={form.active}
              onChange={(value) => setForm((current) => ({ ...current, active: value }))}
              label="Active employee"
            />
          </div>
        ) : null}
      </form>
      <div className="manual-hint">
        <Users size={15} />
        <span>When you sync the terminal, existing names and departments are kept. New terminal users are added automatically.</span>
      </div>
    </Modal>
  );
}

export default function EmployeesPage() {
  const toast = useToast();
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [search, setSearch] = useState('');
  const [tab, setTab] = useState('active');
  const [modal, setModal] = useState(null);

  const load = useCallback(async () => {
    try {
      setError('');
      const result = await api.employees();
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

  const employees = data?.employees || [];
  const activeCount = employees.filter((employee) => employee.active).length;
  const inactiveCount = employees.length - activeCount;
  const departments = useMemo(
    () => [...new Set(employees.map((employee) => employee.department).filter(Boolean))].sort((a, b) => a.localeCompare(b)),
    [employees]
  );

  const filtered = useMemo(() => {
    const needle = search.trim().toLowerCase();
    return employees
      .filter((employee) => (tab === 'active' ? employee.active : !employee.active))
      .filter((employee) => {
        if (!needle) return true;
        return [employee.name, employee.pin, employee.department, employee.role]
          .join(' ')
          .toLowerCase()
          .includes(needle);
      });
  }, [employees, search, tab]);

  const handleSynced = (result) => {
    if (result?.logsAdded || result?.usersAdded) {
      load();
    } else {
      load();
    }
  };

  const handleSaved = () => {
    setModal(null);
    load();
  };

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">People</div>
          <h1>Employees</h1>
          <p className="page-sub">Keep names, departments and PINs in order. PINs connect each person to their terminal punches.</p>
        </div>
        <div className="page-actions">
          <SyncButton label="Sync from device" onSynced={handleSynced} />
          <button type="button" className="btn btn-primary" onClick={() => setModal({ mode: 'add', employee: null })}>
            <UserPlus size={17} />
            Add employee
          </button>
        </div>
      </header>

      {error ? <ErrorBanner message={error} onRetry={load} /> : null}

      <section className="card toolbar-card">
        <label className="search-field toolbar-search">
          <Search size={16} />
          <span className="sr-only">Search employees</span>
          <input
            type="search"
            placeholder="Search by name, PIN, department or role"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
        </label>
        <div className="segmented" role="tablist" aria-label="Employee status">
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'active'}
            className={tab === 'active' ? 'active' : ''}
            onClick={() => setTab('active')}
          >
            Active <span className="seg-count">{activeCount}</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'inactive'}
            className={tab === 'inactive' ? 'active' : ''}
            onClick={() => setTab('inactive')}
          >
            Inactive <span className="seg-count">{inactiveCount}</span>
          </button>
        </div>
      </section>

      <section className="card table-card">
        {loading && !data ? (
          <PageLoader label="Loading employees…" />
        ) : filtered.length === 0 ? (
          employees.length === 0 ? (
            <EmptyState
              icon={Building2}
              title="No employees yet"
              text="Sync your ZKTeco terminal to import enrolled users, or add an employee by hand. You can also track people without the terminal."
            >
              <button type="button" className="btn btn-primary btn-sm" onClick={() => setModal({ mode: 'add', employee: null })}>
                <UserPlus size={15} />
                Add employee
              </button>
              <SyncButton label="Sync from device" onSynced={handleSynced} className="btn-secondary btn-sm" />
            </EmptyState>
          ) : (
            <EmptyState
              icon={Users}
              title={search ? 'No employees match your search' : tab === 'active' ? 'No active employees' : 'No inactive employees'}
              text={
                search
                  ? 'Try a different name, PIN or department.'
                  : tab === 'active'
                    ? 'Add an employee or reactivate an old record from the Inactive tab.'
                    : 'Employees moved to inactive will appear here. Their history is kept.'
              }
            >
              {search ? (
                <button type="button" className="btn btn-secondary btn-sm" onClick={() => setSearch('')}>
                  Clear search
                </button>
              ) : null}
            </EmptyState>
          )
        ) : (
          <div className="table-wrap employees-table">
            <div className="table-head" aria-hidden="true">
              <span>Employee</span>
              <span>Department</span>
              <span>PIN</span>
              <span>Today</span>
              <span>Last seen</span>
              <span>Punches</span>
              <span />
            </div>
            {filtered.map((employee) => (
              <button
                type="button"
                className="table-row"
                key={employee.id}
                onClick={() => setModal({ mode: 'edit', employee })}
              >
                <span className="cell-employee" data-label="Employee">
                  <Avatar name={employee.name} size="sm" />
                  <span className="emp-text">
                    <strong>{employee.name}</strong>
                    <small>
                      {employee.role || (employee.active ? 'Active employee' : 'Inactive employee')} ·{' '}
                      {employee.ruleType === 'multiple' ? 'Multiple sessions' : 'Single session'}
                    </small>
                  </span>
                </span>
                <span data-label="Department">
                  <strong className={employee.department ? '' : 'muted-value'}>{employee.department || '—'}</strong>
                </span>
                <span data-label="PIN">
                  <span className="pin-chip">{employee.pin}</span>
                </span>
                <span className="cell-status" data-label="Today">
                  <StatusBadge status={employee.todayStatus} />
                </span>
                <span data-label="Last seen">
                  <strong className={employee.lastSeen ? '' : 'muted-value'}>
                    {employee.lastSeen ? formatDateShort(employee.lastSeen.slice(0, 10)) : 'Never'}
                  </strong>
                  {employee.lastSeen ? <small className="cell-sub">{formatTime(employee.lastSeen)}</small> : null}
                </span>
                <span data-label="Punches">
                  <strong>{employee.totalPunches}</strong>
                </span>
                <ChevronRight size={17} className="row-chevron" aria-hidden="true" />
              </button>
            ))}
          </div>
        )}
      </section>

      {modal ? (
        <EmployeeModal
          key={modal.employee?.id ?? 'new'}
          employee={modal.employee}
          departments={departments}
          onClose={() => setModal(null)}
          onSaved={handleSaved}
        />
      ) : null}
    </div>
  );
}
