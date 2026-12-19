import { useCallback, useEffect, useState } from 'react';
import {
  Plus,
  Pencil,
  Trash2,
  Shield,
  UserCheck,
  UserX,
  Key,
  Eye,
  EyeOff,
  Save,
  X,
  AlertCircle,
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
  StatusBadge,
  useToast,
} from '../components/ui.jsx';
import AdminUserActions from '../components/AdminUserActions.jsx';

const ROLE_INFO = {
  super_admin: { label: 'Super Admin', description: 'Full access including admin management', color: 'violet' },
  admin: { label: 'Admin', description: 'Full access except admin management', color: 'blue' },
  manager: { label: 'Manager', description: 'Manage employees, attendance, shifts, leave', color: 'green' },
  viewer: { label: 'Viewer', description: 'Read-only access to dashboard, reports', color: 'slate' },
};

export default function AdminUsersPage() {
  const toast = useToast();
  const [users, setUsers] = useState([]);
  const [roles, setRoles] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [modal, setModal] = useState(null); // { user: AdminUser|null, mode: 'create'|'edit'|'password' }
  const [form, setForm] = useState({
    username: '',
    password: '',
    role: 'admin',
    currentPassword: '',
    newPassword: '',
    confirmPassword: '',
    totpCode: '',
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

  const openCreate = () => {
    setForm({ username: '', password: '', role: 'admin' });
    setFormError('');
    setModal({ user: null, mode: 'create' });
  };

  const openEdit = (user) => {
    setForm({ username: user.username, password: '', role: user.role });
    setFormError('');
    setModal({ user, mode: 'edit' });
  };

  const openPassword = (user) => {
    setForm({ currentPassword: '', newPassword: '', confirmPassword: '', totpCode: '' });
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
      if (!form.currentPassword || !form.newPassword || !form.totpCode) {
        setFormError('Fill in all fields.');
        return;
      }
      if (form.newPassword.length < 8) {
        setFormError('New password must be at least 8 characters.');
        return;
      }
      if (form.newPassword !== form.confirmPassword) {
        setFormError('The two new passwords do not match.');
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
        toast.success('Admin user created.');
      } else if (modal.mode === 'edit') {
        await api.updateAdminUser(modal.user.id, {
          username: form.username.trim(),
          role: form.role,
        });
        toast.success('Admin user updated.');
      } else if (modal.mode === 'password') {
        await api.changeAdminPassword(modal.user.id, {
          currentPassword: form.currentPassword,
          newPassword: form.newPassword,
          totpCode: form.totpCode,
        });
        toast.success('Password changed.');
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
    if (!window.confirm(`Deactivate ${user.username}? They will not be able to log in.`)) return;
    try {
      await api.deactivateAdminUser(user.id);
      toast.success('Admin user deactivated.');
      load();
    } catch (err) {
      toast.error(err.message);
    }
  };

  const handleActivate = async (user) => {
    try {
      await api.updateAdminUser(user.id, { username: user.username, role: user.role });
      toast.success('Admin user activated.');
      load();
    } catch (err) {
      toast.error(err.message);
    }
  };

  const handleDelete = async (user) => {
    if (!window.confirm(`Delete ${user.username}? This cannot be undone.`)) return;
    try {
      await api.deleteAdminUser(user.id);
      toast.success('Admin user deleted.');
      load();
    } catch (err) {
      toast.error(err.message);
    }
  };

  const superAdminCount = users.filter(u => u.role === 'super_admin' && u.active).length;

  if (loading) return <PageLoader label="Loading admin users…" />;
  if (error) return <ErrorBanner message={error} onRetry={load} />;

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <div className="eyebrow">Settings</div>
          <h1>Admin Users</h1>
          <p className="page-sub">Manage admin accounts and their roles. At least one Super Admin must remain active.</p>
        </div>
        <button type="button" className="btn btn-primary" onClick={openCreate}>
          <Plus size={16} /> Add admin
        </button>
      </header>

      {/* Role legend */}
      <section className="card" style={{ marginBottom: '18px' }}>
        <div className="section-head">
          <div>
            <span className="section-kicker">Roles</span>
            <h2>Permission levels</h2>
          </div>
        </div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: '12px' }}>
          {roles.map((role) => (
            <div key={role.value} className="role-badge" style={{ borderLeftColor: `var(--${ROLE_INFO[role.value]?.color || 'slate'})` }}>
              <strong>{role.label}</strong>
              <span>{role.description}</span>
            </div>
          ))}
        </div>
      </section>

      {users.length === 0 ? (
        <EmptyState icon={Shield} title="No admin users" text="Create your first admin user to get started.">
          <button type="button" className="btn btn-primary" onClick={openCreate}>
            <Plus size={16} /> Add admin
          </button>
        </EmptyState>
      ) : (
        <div className="card">
          <div className="table-wrapper">
            <table className="data-table">
              <thead>
                <tr>
                  <th>User</th>
                  <th>Role</th>
                  <th>Status</th>
                  <th>Last login</th>
                  <th>Created</th>
                  <th>Actions</th>
                </tr>
              </thead>
              <tbody>
                {users.map((user) => (
                  <tr key={user.id}>
                    <td>
                      <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                        <Avatar name={user.username} size="sm" />
                        <span>{user.username}</span>
                      </div>
                    </td>
                    <td>
                      <span className="badge" style={{ background: `var(--${ROLE_INFO[user.role]?.color || 'slate'})20`, color: `var(--${ROLE_INFO[user.role]?.color || 'slate'})` }}>
                        {ROLE_INFO[user.role]?.label || user.role}
                      </span>
                    </td>
                    <td>
                      <StatusBadge status={user.active ? 'present' : 'absent'} />
                    </td>
                    <td>{user.lastLoginAt ? user.lastLoginAt.split('T')[0] : 'Never'}</td>
                    <td>{user.createdAt.split('T')[0]}</td>
                    <td>
                      <AdminUserActions
                        user={user}
                        superAdminCount={superAdminCount}
                        onEdit={() => openEdit(user)}
                        onPassword={() => openPassword(user)}
                        onDeactivate={() => handleDeactivate(user)}
                        onActivate={() => handleActivate(user)}
                        onDelete={() => handleDelete(user)}
                      />
                    </td>
                    </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* Create/Edit Modal */}
      {modal && modal.mode !== 'password' && (
        <Modal
          title={modal.mode === 'create' ? 'Add admin user' : 'Edit admin user'}
          subtitle={modal.mode === 'create' ? 'Create a new admin account with the selected role.' : `Editing ${modal.user.username}`}
          onClose={closeModal}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={closeModal} disabled={saving}>Cancel</button>
              <button type="submit" form="admin-user-form" className="btn btn-primary" disabled={saving}>
                {saving ? <Spinner size={16} /> : <Save size={16} />}
                {saving ? 'Saving…' : modal.mode === 'create' ? 'Add admin' : 'Save changes'}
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
                placeholder="e.g. jane.doe"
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
                    placeholder="At least 8 characters"
                    minLength={8}
                    required
                    style={{ flex: 1 }}
                  />
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => setShowPassword(!showPassword)}>
                    {showPassword ? <EyeOff size={16} /> : <Eye size={16} />}
                  </button>
                </div>
              </label>
            )}
            <label className="field">
              <span>Role</span>
              <select value={form.role} onChange={(e) => setForm({ ...form, role: e.target.value })} required>
                {roles.map((role) => (
                  <option key={role.value} value={role.value}>{role.label}</option>
                ))}
              </select>
            </label>
          </form>
        </Modal>
      )}

      {/* Password Change Modal */}
      {modal && modal.mode === 'password' && (
        <Modal
          title="Change password"
          subtitle={`Changing password for ${modal.user.username}` }
          onClose={closeModal}
          footer={
            <>
              <button type="button" className="btn btn-secondary" onClick={closeModal} disabled={saving}>Cancel</button>
              <button type="submit" form="admin-password-form" className="btn btn-primary" disabled={saving}>
                {saving ? <Spinner size={16} /> : <Key size={16} />}
                {saving ? 'Changing…' : 'Change password'}
              </button>
            </>
          }
        >
          {formError && <Notice tone="error">{formError}</Notice>}
          <form id="admin-password-form" onSubmit={handleSubmit} className="form-grid">
            <label className="field">
              <span>Current password</span>
              <input
                type="password"
                value={form.currentPassword}
                onChange={(e) => setForm({ ...form, currentPassword: e.target.value })}
                autoComplete="current-password"
                required
              />
            </label>
            <label className="field">
              <span>2FA code</span>
              <input
                type="text"
                inputMode="numeric"
                value={form.totpCode}
                onChange={(e) => setForm({ ...form, totpCode: e.target.value.replace(/\D/g, '').slice(0, 6) })}
                placeholder="6-digit code"
                required
              />
            </label>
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