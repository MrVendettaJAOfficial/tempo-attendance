import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Plus,
  Pencil,
  Trash2,
  Calendar,
  CheckCircle2,
  XCircle,
  Clock,
  UserPlus,
  RotateCcw,
  Save,
  AlertCircle,
  Check,
  X,
} from 'lucide-react';
import { api } from '../api.js';
import {
  formatDateShort,
  todayStr,
  addDays,
  inclusiveDays,
  parseDateStr,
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

const STATUS_OPTIONS = [
  { value: '', label: 'All statuses' },
  { value: 'pending', label: 'Pending' },
  { value: 'approved', label: 'Approved' },
  { value: 'rejected', label: 'Rejected' },
];

export default function LeavePage() {
  const toast = useToast();
  const [leaveTypes, setLeaveTypes] = useState([]);
  const [employees, setEmployees] = useState([]);
  const [requests, setRequests] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [statusFilter, setStatusFilter] = useState('');
  const [employeeFilter, setEmployeeFilter] = useState('');
  const [fromFilter, setFromFilter] = useState(addDays(todayStr(), -30));
  const [toFilter, setToFilter] = useState(todayStr());

  // Modals
  const [typeModal, setTypeModal] = useState(null); // { type: LeaveType|null, mode: 'create'|'edit' }
  const [requestModal, setRequestModal] = useState(null); // { request: LeaveRequest|null, mode: 'create'|'view' }
  const [typeForm, setTypeForm] = useState({ name: '', color: '#8b5cf6', requiresApproval: true, paid: true, maxDaysPerYear: '' });
  const [requestForm, setRequestForm] = useState({ employeeId: '', leaveTypeId: '', fromDate: '', toDate: '', reason: '' });
  const [typeFormError, setTypeFormError] = useState('');
  const [requestFormError, setRequestFormError] = useState('');
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    try {
      setError('');
      const [types, emps, reqs] = await Promise.all([
        api.leaveTypes(),
        api.employees(),
        api.listLeaveRequests({ status: statusFilter || undefined, employee_id: employeeFilter ? Number(employeeFilter) : undefined, from: fromFilter, to: toFilter }),
      ]);
      setLeaveTypes(types);
      setEmployees(emps.employees || []);
      setRequests(reqs);
    } catch (err) {
      setError(err.message);
    } finally {
      setLoading(false);
    }
  }, [statusFilter, employeeFilter, fromFilter, toFilter]);

  useEffect(() => {
    load();
  }, [load]);

  // Leave Type Modal
  const openTypeCreate = () => {
    setTypeForm({ name: '', color: '#8b5cf6', requiresApproval: true, paid: true, maxDaysPerYear: '' });
    setTypeFormError('');
    setTypeModal({ type: null, mode: 'create' });
  };

  const openTypeEdit = (lt) => {
    setTypeForm({
      name: lt.name,
      color: lt.color,
      requiresApproval: lt.requires_approval,
      paid: lt.paid,
      maxDaysPerYear: lt.max_days_per_year || '',
    });
    setTypeFormError('');
    setTypeModal({ type: lt, mode: 'edit' });
  };

  const closeTypeModal = () => setTypeModal(null);

  const handleTypeSubmit = async (e) => {
    e.preventDefault();
    setTypeFormError('');
    if (!typeForm.name.trim()) {
      setTypeFormError('Enter a leave type name.');
      return;
    }
    setSaving(true);
    try {
      const payload = {
        name: typeForm.name.trim(),
        color: typeForm.color,
        requires_approval: typeForm.requiresApproval,
        paid: typeForm.paid,
        max_days_per_year: typeForm.maxDaysPerYear ? Number(typeForm.maxDaysPerYear) : null,
      };
      if (typeModal.mode === 'create') {
        await api.createLeaveType(payload);
        toast.success('Leave type created.');
      } else {
        await api.updateLeaveType(typeModal.type.id, payload);
        toast.success('Leave type updated.');
      }
      closeTypeModal();
      load();
    } catch (err) {
      setTypeFormError(err.message);
    } finally {
      setSaving(false);
    }
  };

  const handleTypeDelete = async (lt) => {
    if (!window.confirm(`Delete leave type "${lt.name}"? This will also affect existing leave requests.`)) return;
    try {
      await api.deleteLeaveType(lt.id);
      toast.success('Leave type deleted.');
      load();
    } catch (err) {
      toast.error(err.message);
    }
  };

  // Leave Request Modal
  const openRequestCreate = (prefill = {}) => {
    const today = todayStr();
    setRequestForm({
      employeeId: prefill.employeeId || '',
      leaveTypeId: prefill.leaveTypeId || '',
      fromDate: prefill.fromDate || today,
      toDate: prefill.toDate || today,
      reason: prefill.reason || '',
    });
    setRequestFormError('');
    setRequestModal({ request: null, mode: 'create' });
  };

  const openRequestView = (req) => {
    setRequestModal({ request: req, mode: 'view' });
  };

  const closeRequestModal = () => setRequestModal(null);

  const handleRequestSubmit = async (e) => {
    e.preventDefault();
    setRequestFormError('');
    if (!requestForm.employeeId || !requestForm.leaveTypeId || !requestForm.fromDate || !requestForm.toDate) {
      setRequestFormError('Fill in all required fields.');
      return;
    }
    if (requestForm.fromDate > requestForm.toDate) {
      setRequestFormError('Start date must be before end date.');
      return;
    }
    setSaving(true);
    try {
      const payload = {
        employee_id: Number(requestForm.employeeId),
        leave_type_id: Number(requestForm.leaveTypeId),
        from_date: requestForm.fromDate,
        to_date: requestForm.toDate,
        reason: requestForm.reason,
      };
      await api.createLeaveRequest(payload);
      toast.success('Leave request submitted.');
      closeRequestModal();
      load();
    } catch (err) {
      setRequestFormError(err.message);
    } finally {
      setSaving(false);
    }
  };

  const handleApprove = async (request, status) => {
    if (!window.confirm(`Are you sure you want to ${status} this leave request?`)) return;
    try {
      await api.approveLeaveRequest(request.id, { status });
      toast.success(`Leave request ${status}.`);
      load();
    } catch (err) {
      toast.error(err.message);
    }
  };

  const handleRequestDelete = async (req) => {
    if (!window.confirm('Delete this leave request?')) return;
    try {
      await api.deleteLeaveRequest(req.id);
      toast.success('Leave request deleted.');
      load();
    } catch (err) {
      toast.error(err.message);
    }
  };

  const pendingCount = requests.filter(r => r.status === 'pending').length;
  const approvedCount = requests.filter(r => r.status === 'approved').length;
  const rejectedCount = requests.filter(r => r.status === 'rejected').length;

  if (loading) return <PageLoader label="Loading leave management…" />;
  if (error) return <ErrorBanner message={error} onRetry={load} />;

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">Management</div>
          <h1>Leave &amp; Holiday</h1>
          <p className="page-sub">Manage leave types, review requests, and configure holidays.</p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn btn-primary" onClick={openTypeCreate}>
            <Plus size={16} /> Add leave type
          </button>
          <button type="button" className="btn btn-secondary" onClick={() => openRequestCreate({})}>
            <UserPlus size={16} /> New request
          </button>
        </div>
      </header>

      {/* Leave Types */}
      <section className="card settings-card">
        <div className="section-head">
          <div>
            <span className="section-kicker">Leave Types</span>
            <h2>Types of leave</h2>
            <p className="section-sub">Define leave categories. Each type can have approval requirements and paid/unpaid status.</p>
          </div>
          <button type="button" className="btn btn-primary" onClick={openTypeCreate}>
            <Plus size={16} /> Add type
          </button>
        </div>

        {leaveTypes.length === 0 ? (
          <EmptyState icon={Calendar} title="No leave types" text="Create your first leave type to get started.">
            <button type="button" className="btn btn-primary" onClick={openTypeCreate}>
              <Plus size={16} /> Add leave type
            </button>
          </EmptyState>
        ) : (
          <div className="shifts-grid">
            {leaveTypes.map((lt) => (
              <div key={lt.id} className="shift-card" style={{ borderLeftColor: lt.color }}>
                <div className="shift-header">
                  <div>
                    <strong>{lt.name}</strong>
                    <span className="shift-times">
                      <span className={`badge ${lt.paid ? 'badge-green' : 'badge-amber'}`}>
                        {lt.paid ? 'Paid' : 'Unpaid'}
                      </span>
                      <span className={`badge ${lt.requires_approval ? 'badge-info' : 'badge-slate'}`}>
                        {lt.requires_approval ? 'Needs approval' : 'Auto-approved'}
                      </span>
                      {lt.max_days_per_year && <span className="badge badge-slate">Max {lt.max_days_per_year}/year</span>}
                    </span>
                  </div>
                  <div className="shift-color-dot" style={{ background: lt.color }} />
                </div>
                <div className="shift-actions">
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => openTypeEdit(lt)}>
                    <Pencil size={14} /> Edit
                  </button>
                  <button type="button" className="btn btn-danger-soft btn-sm" onClick={() => handleTypeDelete(lt)}>
                    <Trash2 size={14} /> Delete
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* Leave Requests */}
      <section className="card settings-card">
        <div className="section-head">
          <div>
            <span className="section-kicker">Requests</span>
            <h2>Leave requests</h2>
            <p className="section-sub">Review and approve/reject leave requests from employees.</p>
          </div>
          <button type="button" className="btn btn-secondary" onClick={() => openRequestCreate({})}>
            <UserPlus size={16} /> New request
          </button>
        </div>

        <div className="filter-row">
          <label className="compact-field">
            <span>Status</span>
            <select value={statusFilter} onChange={(e) => setStatusFilter(e.target.value)}>
              {STATUS_OPTIONS.map((opt) => <option key={opt.value} value={opt.value}>{opt.label}</option>)}
            </select>
          </label>
          <label className="compact-field compact-field-wide">
            <span>Employee</span>
            <select value={employeeFilter} onChange={(e) => setEmployeeFilter(e.target.value)}>
              <option value="">All employees</option>
              {employees.filter(e => e.active).map((e) => <option key={e.id} value={e.id}>{e.name}</option>)}
            </select>
          </label>
          <label className="compact-field">
            <span>From</span>
            <input type="date" value={fromFilter} onChange={(e) => setFromFilter(e.target.value)} />
          </label>
          <label className="compact-field">
            <span>To</span>
            <input type="date" value={toFilter} onChange={(e) => setToFilter(e.target.value)} />
          </label>
        </div>

        <div className="stats-grid" style={{ marginBottom: '16px', gridTemplateColumns: 'repeat(3, 1fr)' }}>
          <article className="card stat-card amber">
            <div className="stat-top">
              <span className="stat-label">Pending</span>
              <span className="stat-icon"><Clock size={19} /></span>
            </div>
            <div className="stat-value">{pendingCount}</div>
          </article>
          <article className="card stat-card green">
            <div className="stat-top">
              <span className="stat-label">Approved</span>
              <span className="stat-icon"><CheckCircle2 size={19} /></span>
            </div>
            <div className="stat-value">{approvedCount}</div>
          </article>
          <article className="card stat-card red">
            <div className="stat-top">
              <span className="stat-label">Rejected</span>
              <span className="stat-icon"><XCircle size={19} /></span>
            </div>
            <div className="stat-value">{rejectedCount}</div>
          </article>
        </div>

        {requests.length === 0 ? (
          <EmptyState icon={Calendar} title="No leave requests" text="Leave requests will appear here." />
        ) : (
          <div className="table-wrapper">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Employee</th>
                  <th>Type</th>
                  <th>Period</th>
                  <th>Days</th>
                  <th>Reason</th>
                  <th>Status</th>
                  <th>Actions</th>
                </tr>
              </thead>
              <tbody>
                {requests.map((req) => (
                  <tr key={req.id}>
                    <td>
                      <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                        <Avatar name={req.employee_name} size="sm" />
                        <span>{req.employee_name}</span>
                      </div>
                    </td>
                    <td>
                      <span className="badge" style={{ background: req.leave_type_color + '20', color: req.leave_type_color }}>
                        {req.leave_type_name}
                      </span>
                    </td>
                    <td>
                      {formatDateShort(req.from_date)} – {formatDateShort(req.to_date)}
                    </td>
                    <td>{inclusiveDays(req.from_date, req.to_date)}</td>
                    <td style={{ maxWidth: '200px', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                      {req.reason || '—'}
                    </td>
                    <td><StatusBadge status={req.status} /></td>
                    <td>
                      <div style={{ display: 'flex', gap: '6px' }}>
                        {req.status === 'pending' && (
                          <>
                            <button type="button" className="btn btn-success btn-sm" onClick={() => handleApprove(req, 'approved')} title="Approve">
                              <Check size={14} />
                            </button>
                            <button type="button" className="btn btn-danger-soft btn-sm" onClick={() => handleApprove(req, 'rejected')} title="Reject">
                              <X size={14} />
                            </button>
                          </>
                        )}
                        <button type="button" className="btn btn-secondary btn-sm" onClick={() => openRequestView(req)} title="View">
                          <Pencil size={14} />
                        </button>
                        <button type="button" className="btn btn-danger-soft btn-sm" onClick={() => handleRequestDelete(req)} title="Delete">
                          <Trash2 size={14} />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Leave Type Modal */}
      {typeModal && (
        <Modal
          title={typeModal.mode === 'create' ? 'Add leave type' : 'Edit leave type'}
          subtitle="Define a new category of leave for employees."
          onClose={closeTypeModal}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={closeTypeModal} disabled={saving}>Cancel</button>
              <button type="submit" form="leave-type-form" className="btn btn-primary" disabled={saving}>
                {saving ? <Spinner size={16} /> : <Save size={16} />}
                {saving ? 'Saving…' : typeModal.mode === 'create' ? 'Add type' : 'Save changes'}
              </button>
            </>
          }
        >
          {typeFormError && <Notice tone="error">{typeFormError}</Notice>}
          <form id="leave-type-form" onSubmit={handleTypeSubmit} className="form-grid">
            <label className="field">
              <span>Name</span>
              <input
                type="text"
                value={typeForm.name}
                onChange={(e) => setTypeForm({ ...typeForm, name: e.target.value })}
                placeholder="e.g. Annual Leave, Sick Leave"
                maxLength={50}
                required
                autoFocus
              />
            </label>
            <label className="field">
              <span>Color</span>
              <input type="color" value={typeForm.color} onChange={(e) => setTypeForm({ ...typeForm, color: e.target.value })} />
            </label>
            <label className="field toggle-field">
              <div>
                <span>Requires approval</span>
                <small>Managers must approve requests for this type.</small>
              </div>
              <input type="checkbox" checked={typeForm.requiresApproval} onChange={(e) => setTypeForm({ ...typeForm, requiresApproval: e.target.checked })} />
            </label>
            <label className="field toggle-field">
              <div>
                <span>Paid leave</span>
                <small>Counts as paid time off.</small>
              </div>
              <input type="checkbox" checked={typeForm.paid} onChange={(e) => setTypeForm({ ...typeForm, paid: e.target.checked })} />
            </label>
            <label className="field">
              <span>Max days per year <em>optional</em></span>
              <input
                type="number"
                min="1"
                max="365"
                value={typeForm.maxDaysPerYear}
                onChange={(e) => setTypeForm({ ...typeForm, maxDaysPerYear: e.target.value })}
                placeholder="e.g. 21"
              />
              <small>Leave empty for unlimited.</small>
            </label>
          </form>
        </Modal>
      )}

      {/* Leave Request Modal */}
      {requestModal && (
        <Modal
          title={requestModal.mode === 'create' ? 'New leave request' : 'View leave request'}
          subtitle={requestModal.request ? `${requestModal.request.employee_name} · ${formatDateShort(requestModal.request.from_date)} – ${formatDateShort(requestModal.request.to_date)}` : ''}
          onClose={closeRequestModal}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={closeRequestModal} disabled={saving}>Cancel</button>
              {requestModal.mode === 'create' && (
                <button type="submit" form="leave-request-form" className="btn btn-primary" disabled={saving}>
                  {saving ? <Spinner size={16} /> : <Save size={16} />}
                  {saving ? 'Submitting…' : 'Submit request'}
                </button>
              )}
            </>
          }
        >
          {requestFormError && <Notice tone="error">{requestFormError}</Notice>}
          {requestModal.mode === 'view' && requestModal.request && (
            <div className="form-grid" style={{ marginBottom: '16px' }}>
              <label className="field"><span>Status</span><StatusBadge status={requestModal.request.status} /></label>
              <label className="field"><span>Employee</span><input type="text" value={requestModal.request.employee_name} readOnly /></label>
              <label className="field"><span>Type</span><input type="text" value={requestModal.request.leave_type_name} readOnly /></label>
              <label className="field"><span>Period</span><input type="text" value={`${formatDateShort(requestModal.request.from_date)} – ${formatDateShort(requestModal.request.to_date)}`} readOnly /></label>
              <label className="field"><span>Days</span><input type="text" value={String(inclusiveDays(requestModal.request.from_date, requestModal.request.to_date))} readOnly /></label>
              <label className="field field-full"><span>Reason</span><textarea readOnly rows={3}>{requestModal.request.reason}</textarea></label>
              {requestModal.request.approver && (
                <label className="field field-full"><span>Approved by</span><input type="text" value={`${requestModal.request.approver} at ${requestModal.request.approved_at ? formatDateShort(requestModal.request.approved_at) : ''}`} readOnly /></label>
              )}
            </div>
          )}
          {requestModal.mode === 'create' && (
            <form id="leave-request-form" onSubmit={handleRequestSubmit} className="form-grid">
              <label className="field">
                <span>Employee</span>
                <select value={requestForm.employeeId} onChange={(e) => setRequestForm({ ...requestForm, employeeId: e.target.value })} required>
                  <option value="">Choose employee</option>
                  {employees.filter(e => e.active).map((e) => <option key={e.id} value={e.id}>{e.name}</option>)}
                </select>
              </label>
              <label className="field">
                <span>Leave type</span>
                <select value={requestForm.leaveTypeId} onChange={(e) => setRequestForm({ ...requestForm, leaveTypeId: e.target.value })} required>
                  <option value="">Choose type</option>
                  {leaveTypes.map((lt) => <option key={lt.id} value={lt.id}>{lt.name}</option>)}
                </select>
              </label>
              <label className="field">
                <span>From date</span>
                <input type="date" value={requestForm.fromDate} onChange={(e) => setRequestForm({ ...requestForm, fromDate: e.target.value })} required />
              </label>
              <label className="field">
                <span>To date</span>
                <input type="date" value={requestForm.toDate} onChange={(e) => setRequestForm({ ...requestForm, toDate: e.target.value })} required />
              </label>
              <label className="field field-full">
                <span>Reason <em>optional</em></span>
                <textarea value={requestForm.reason} onChange={(e) => setRequestForm({ ...requestForm, reason: e.target.value })} rows={3} placeholder="Reason for leave..." maxLength={500} />
              </label>
            </form>
          )}
        </Modal>
      )}
    </div>
  );
}