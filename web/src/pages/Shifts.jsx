import { useCallback, useEffect, useState } from 'react';
import {
  Plus,
  Pencil,
  Trash2,
  Moon,
  Sun,
  RotateCcw,
  Save,
  X,
} from 'lucide-react';
import { api } from '../api.js';
import {
  ErrorBanner,
  Modal,
  Notice,
  PageLoader,
  Spinner,
  useToast,
} from '../components/ui.jsx';

const DEFAULT_COLORS = [
  '#3b82f6', '#10b981', '#f59e0b', '#ef4444',
  '#8b5cf6', '#ec4899', '#06b6d4', '#84cc16',
];

export default function ShiftsPage() {
  const toast = useToast();
  const [shifts, setShifts] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [modal, setModal] = useState(null); // { shift: Shift|null, mode: 'create'|'edit' }
  const [form, setForm] = useState({
    name: '',
    startTime: '09:00',
    endTime: '18:00',
    crossesMidnight: false,
    color: '#3b82f6',
  });
  const [formError, setFormError] = useState('');
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    try {
      setError('');
      const data = await api.shifts();
      setShifts(data);
    } catch (err) {
      setError(err.message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const openCreate = () => {
    setForm({ name: '', startTime: '09:00', endTime: '18:00', crossesMidnight: false, color: '#3b82f6' });
    setFormError('');
    setModal({ shift: null, mode: 'create' });
  };

  const openEdit = (shift) => {
    setForm({
      name: shift.name,
      startTime: shift.start_time,
      endTime: shift.end_time,
      crossesMidnight: shift.crosses_midnight,
      color: shift.color,
    });
    setFormError('');
    setModal({ shift, mode: 'edit' });
  };

  const closeModal = () => setModal(null);

  const handleSubmit = async (e) => {
    e.preventDefault();
    setFormError('');
    if (!form.name.trim()) {
      setFormError('Enter a shift name.');
      return;
    }
    if (!/^\d{2}:\d{2}$/.test(form.startTime) || !/^\d{2}:\d{2}$/.test(form.endTime)) {
      setFormError('Times must be in HH:MM format.');
      return;
    }
    setSaving(true);
    try {
      const payload = {
        name: form.name.trim(),
        start_time: form.startTime,
        end_time: form.endTime,
        crosses_midnight: form.crossesMidnight,
        color: form.color,
      };
      if (modal.mode === 'create') {
        await api.createShift(payload);
        toast.success('Shift created.');
      } else {
        await api.updateShift(modal.shift.id, payload);
        toast.success('Shift updated.');
      }
      closeModal();
      load();
    } catch (err) {
      setFormError(err.message);
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async (shift) => {
    if (!window.confirm(`Delete shift "${shift.name}"? This will also remove it from any employee rosters.`)) return;
    try {
      await api.deleteShift(shift.id);
      toast.success('Shift deleted.');
      load();
    } catch (err) {
      toast.error(err.message);
    }
  };

  if (loading) return <PageLoader label="Loading shifts…" />;
  if (error) return <ErrorBanner message={error} onRetry={load} />;

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">Settings</div>
          <h1>Shifts</h1>
          <p className="page-sub">Define work shifts. Shifts can cross midnight (e.g., 22:00–06:00). Assign them to employees on the Roster page.</p>
        </div>
        <button type="button" className="btn btn-primary" onClick={openCreate}>
          <Plus size={16} /> Add shift
        </button>
      </header>

      {shifts.length === 0 ? (
        <div className="empty-state card">
          <span className="empty-icon"><RotateCcw size={28} /></span>
          <h3>No shifts yet</h3>
          <p>Create your first shift to start building rosters.</p>
          <button type="button" className="btn btn-primary" onClick={openCreate}>
            <Plus size={16} /> Add shift
          </button>
        </div>
      ) : (
        <div className="card shifts-grid">
          {shifts.map((shift) => (
            <div key={shift.id} className="shift-card" style={{ borderLeftColor: shift.color }}>
              <div className="shift-header">
                <div>
                  <strong>{shift.name}</strong>
                  <span className="shift-times">
                    {shift.start_time} – {shift.end_time}
                    {shift.crosses_midnight && <span className="badge badge-info"><Moon size={12} /> Overnight</span>}
                  </span>
                </div>
                <div className="shift-color-dot" style={{ background: shift.color }} />
              </div>
              <div className="shift-actions">
                <button type="button" className="btn btn-secondary btn-sm" onClick={() => openEdit(shift)}>
                  <Pencil size={14} /> Edit
                </button>
                <button type="button" className="btn btn-danger-soft btn-sm" onClick={() => handleDelete(shift)}>
                  <Trash2 size={14} /> Delete
                </button>
              </div>
            </div>
          ))}
        </div>
      )}

      {modal && (
        <Modal
          title={modal.mode === 'create' ? 'Add shift' : 'Edit shift'}
          subtitle="Shifts define work hours for late/early/overtime calculations. Overnight shifts cross midnight."
          onClose={closeModal}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={closeModal} disabled={saving}>Cancel</button>
              <button type="submit" form="shift-form" className="btn btn-primary" disabled={saving}>
                {saving ? <Spinner size={16} /> : <Save size={16} />}
                {saving ? 'Saving…' : modal.mode === 'create' ? 'Add shift' : 'Save changes'}
              </button>
            </>
          }
        >
          {formError && <Notice tone="error">{formError}</Notice>}
          <form id="shift-form" onSubmit={handleSubmit} className="form-grid">
            <label className="field">
              <span>Shift name</span>
              <input
                type="text"
                value={form.name}
                onChange={(e) => setForm({ ...form, name: e.target.value })}
                placeholder="e.g. Morning, Night, Swing"
                maxLength={50}
                required
                autoFocus
              />
            </label>
            <label className="field">
              <span>Start time</span>
              <input
                type="time"
                value={form.startTime}
                onChange={(e) => setForm({ ...form, startTime: e.target.value })}
                required
              />
            </label>
            <label className="field">
              <span>End time</span>
              <input
                type="time"
                value={form.endTime}
                onChange={(e) => setForm({ ...form, endTime: e.target.value })}
                required
              />
            </label>
            <label className="field field-full">
              <span>Color</span>
              <div className="color-picker">
                {DEFAULT_COLORS.map((c) => (
                  <button
                    key={c}
                    type="button"
                    className={`color-option ${form.color === c ? 'selected' : ''}`}
                    style={{ background: c }}
                    onClick={() => setForm({ ...form, color: c })}
                    aria-label={c}
                  />
                ))}
              </div>
            </label>
            <label className="field field-full toggle-field">
              <div>
                <span>Crosses midnight</span>
                <small>Shift ends on the next calendar day (e.g., 22:00–06:00).</small>
              </div>
              <input
                type="checkbox"
                checked={form.crossesMidnight}
                onChange={(e) => setForm({ ...form, crossesMidnight: e.target.checked })}
                id="crosses-midnight"
              />
            </label>
          </form>
        </Modal>
      )}
    </div>
  );
}