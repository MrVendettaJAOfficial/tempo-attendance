import { useCallback, useEffect, useState } from 'react';
import {
  Plus,
  Shield,
  Key,
  Eye,
  EyeOff,
  Save,
} from 'lucide-react';
import { api } from '../api.js';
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
import AdminUserActions from '../components/AdminUserActions.jsx';

const ROLE_INFO = {
  super_admin: { label: 'Master Admin', color: '#7357c8' },
  read_write: { label: 'Read & write', color: '#1f9d7a' },
  read_only: { label: 'Read only', color: '#4a73c9' },
  write_only: { label: 'Write only', color: '#e79a2c' },
};

export default function AdminUsersPage({ user: currentUser }) {
  const toast = useToast();
  const [users, setUsers] = useState([]);
  const [roles, setRoles] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [modal, setModal] = useState(null); // { user, mode: 'create'|'edit'|'password' }
  const [form, setForm] = useState({
    username: '',
    password: '',
    role: 'read_only',
    newPassword: '',
    confirmPassword: '',
  });
  const [formError, setFormError] = useState('');
  const [saving, setSaving] = useState(false);
  const [showPassword, setShowPassword] = useState(false);

  const load = useCallback(async () => {
    try {
      setError('');
      const [usersData, rolesData] = await Promise.all([
        api.listAdminUsers(),
        api.adminRoles(),
      ]);
      setUsers(usersData);
      setRoles(rolesData);
    } catch (err) {
      setError(err.message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const subAdminRoles = roles.filter((role) => role.value !== 'super_admin');

  const openCreate = () => {
    setForm({ username: '', password: '', role: 'read_only', newPassword: '', confirmPassword: '' });
    setShowPassword(false);
    setFormError('');
    setModal({ user: null, mode: 'create' });
  };

  const openEdit = (user) => {
    setForm({ username: user.username, password: '', role: user.role, newPassword: '', confirmPassword: '' });
    setFormError('');
    setModal({ user, mode: 'edit' });
  };

  const openPassword = (user) => {
    setForm({ username: user.username, password: '', role: user.role, newPassword: '', confirmPassword: '' });
    setShowPassword(false);
    setFormError('');
    setModal({ user, mode: 'password' });
  };

  const closeModal = () => setModal(null);

  const handleSubmit = async (e) => {
    e.preventDefault();
    setFormError('');
    if (modal.mode === 'create') {
      if (!form.username.trim() || !form.password) {
        setFormError('Fill in all required fields.');
        return;
      }
      if (form.password.length < 8) {
        setFormError('Password must be at least 8 characters.');
        return;
      }
    } else if (modal.mode === 'edit') {
      if (!form.username.trim()) {
        setFormError('Enter a username.');
        return;
      }
    } else if (modal.mode === 'password') {
      if (!form.newPassword) {
        setFormError('Enter a new password.');
        return;
      }
      if (form.newPassword.length < 8) {
        setFormError('Password must be at least 8 characters.');
        return;
      }
      if (form.newPassword !== form.confirmPassword) {
        setFormError('The two passwords do not match.');
        return;
      }
    }
    setSaving(true);
    try {
      if (modal.mode === 'create') {
        await api.createAdminUser({
          username: form.username.trim(),
          password: form.password,
          role: form.role,
        });
        toast.success('Sub-admin created.');
      } else if (modal.mode === 'edit') {
        await api.updateAdminUser(modal.user.id, {
          username: form.username.trim(),
          role: form.role,
        });
        toast.success('Sub-admin updated.');
      } else if (modal.mode === 'password') {
        await api.changeAdminPassword(modal.user.id, { newPassword: form.newPassword });
        toast.success('Password updated.');
        if (modal.user.id === currentUser?.id) {
          window.location.assign('/');
          return;
        }
      }
      closeModal();
      load();
    } catch (err) {
      setFormError(err.message);
    } finally {
      setSaving(false);
    }
  };

  const handleDeactivate = async (user) => {
    if (!window.confirm(`Disable ${user.username}? They will not be able to log in.`)) return;
    try {
      await api.deactivateAdminUser(user.id);
      toast.success('Sub-admin disabled.');
      load();
    } catch (err) {
      toast.error(err.message);
    }
  };

  const handleActivate = async (user) => {
    try {
      await api.updateAdminUser(user.id, { username: user.username, role: user.role, active: true });
      toast.success('Sub-admin enabled.');
      load();
    } catch (err) {
      toast.error(err.message);
    }
  };

  const handleDelete = async (user) => {
    if (!window.confirm(`Delete ${user.username}? This cannot be undone.`)) return;
    try {
      await api.deleteAdminUser(user.id);
      toast.success('Sub-admin deleted.');
      load();
    } catch (err) {
      toast.error(err.message);
    }
  };

  if (loading) return <PageLoader label="Loading admin users…" />;
  if (error) return <ErrorBanner message={error} onRetry={load} />;

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">Settings</div>
          <h1>Admin Users</h1>
          <p className="page-sub">Manage the master admin and sub-admin accounts. Sub-admins can be given read, write, or read &amp; write permission.</p>
        </div>
        <button type="button" className="btn btn-primary" onClick={openCreate}>
          <Plus size={16} /> Add sub-admin
        </button>
      </header>

      <section className="card" style={{ marginBottom: '18px' }}>
        <div className="section-head">
          <div>
            <span className="section-kicker">Permissions</span>
            <h2>Sub-admin access levels</h2>
          </div>
        </div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: '12px' }}>
          {subAdminRoles.map((role) => (
            <div key={role.value} className="role-badge" style={{ borderLeftColor: ROLE_INFO[role.value]?.color }}>
              <strong>{role.label}</strong>
              <span>{role.description}</span>
            </div>
          ))}
        </div>
      </section>

      {users.length === 0 ? (
        <EmptyState icon={Shield} title="No admin users" text="Add a sub-admin to get started.">
          <button type="button" className="btn btn-primary" onClick={openCreate}>
            <Plus size={16} /> Add sub-admin
          </button>
        </EmptyState>
      ) : (
        <div className="card">
          <div className="table-wrapper">
            <table className="data-table">
              <thead>
                <tr>
                  <th>User</th>
                  <th>Permission</th>
                  <th>Status</th>
                  <th>Last login</th>
                  <th>Created</th>
                  <th>Actions</th>
                </tr>
              </thead>
              <tbody>
                {users.map((user) => {
                  const info = ROLE_INFO[user.role] || { label: user.role, color: '#64766f' };
                  return (
                    <tr key={user.id}>
                      <td>
                        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                          <Avatar name={user.username} size="sm" />
                          <span>{user.username}</span>
                        </div>
                      </td>
                      <td>
                        <span className="badge" style={{ background: `${info.color}20`, color: info.color }}>
                          {info.label}
                        </span>
                      </td>
                      <td>
                        <span className={`badge ${user.active ? 'badge-green' : 'badge-red'}`}>
                          {user.active ? 'Active' : 'Disabled'}
                        </span>
                      </td>
                      <td>{user.lastLoginAt ? user.lastLoginAt.split('T')[0] : 'Never'}</td>
                      <td>{user.createdAt.split('T')[0]}</td>
                      <td>
                        <AdminUserActions
                          user={user}
                          onEdit={() => openEdit(user)}
                          onPassword={() => openPassword(user)}
                          onDeactivate={() => handleDeactivate(user)}
                          onActivate={() => handleActivate(user)}
                          onDelete={() => handleDelete(user)}
                        />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {modal && modal.mode !== 'password' && (
        <Modal
          title={modal.mode === 'create' ? 'Add sub-admin' : 'Edit sub-admin'}
          subtitle={modal.mode === 'create' ? 'Create a sub-admin account and choose its permission.' : `Editing ${modal.user.username}`}
          onClose={closeModal}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={closeModal} disabled={saving}>Cancel</button>
              <button type="submit" form="admin-user-form" className="btn btn-primary" disabled={saving}>
                {saving ? <Spinner size={16} /> : <Save size={16} />}
                {saving ? 'Saving…' : modal.mode === 'create' ? 'Add sub-admin' : 'Save changes'}
              </button>
            </>
          }
        >
          {formError && <Notice tone="error">{formError}</Notice>}
          <form id="admin-user-form" onSubmit={handleSubmit} className="form-grid">
            <label className="field">
              <span>Username</span>
              <input
                type="text"
                value={form.username}
                onChange={(e) => setForm({ ...form, username: e.target.value })}
                maxLength={50}
                required
                autoFocus
                disabled={modal.mode === 'edit'}
              />
              <small>Letters, numbers, dots, dashes, and underscores only.</small>
            </label>
            {modal.mode === 'create' && (
              <label className="field">
                <span>Password</span>
                <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                  <input
                    type={showPassword ? 'text' : 'password'}
                    value={form.password}
                    onChange={(e) => setForm({ ...form, password: e.target.value })}
                    minLength={8}
                    required
                    style={{ flex: 1 }}
                  />
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => setShowPassword(!showPassword)}>
                    {showPassword ? <EyeOff size={16} /> : <Eye size={16} />}
                  </button>
                </div>
                <small>At least 8 characters.</small>
              </label>
            )}
            <label className="field">
              <span>Permission</span>
              <select value={form.role} onChange={(e) => setForm({ ...form, role: e.target.value })} required>
                {subAdminRoles.map((role) => (
                  <option key={role.value} value={role.value}>{role.label}</option>
                ))}
              </select>
            </label>
          </form>
        </Modal>
      )}

      {modal && modal.mode === 'password' && (
        <Modal
          title="Reset password"
          subtitle={`Set a new password for ${modal.user.username}`}
          onClose={closeModal}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={closeModal} disabled={saving}>Cancel</button>
              <button type="submit" form="admin-password-form" className="btn btn-primary" disabled={saving}>
                {saving ? <Spinner size={16} /> : <Key size={16} />}
                {saving ? 'Updating…' : 'Update password'}
              </button>
            </>
          }
        >
          {formError && <Notice tone="error">{formError}</Notice>}
          <form id="admin-password-form" onSubmit={handleSubmit} className="form-grid">
            <label className="field">
              <span>New password</span>
              <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                <input
                  type={showPassword ? 'text' : 'password'}
                  value={form.newPassword}
                  onChange={(e) => setForm({ ...form, newPassword: e.target.value })}
                  autoComplete="new-password"
                  minLength={8}
                  required
                  style={{ flex: 1 }}
                />
                <button type="button" className="btn btn-secondary btn-sm" onClick={() => setShowPassword(!showPassword)}>
                  {showPassword ? <EyeOff size={16} /> : <Eye size={16} />}
                </button>
              </div>
              <small>At least 8 characters.</small>
            </label>
            <label className="field">
              <span>Confirm new password</span>
              <input
                type={showPassword ? 'text' : 'password'}
                value={form.confirmPassword}
                onChange={(e) => setForm({ ...form, confirmPassword: e.target.value })}
                autoComplete="new-password"
                minLength={8}
                required
              />
              <small>Must match the new password above.</small>
            </label>
          </form>
        </Modal>
      )}
    </div>
  );
}
