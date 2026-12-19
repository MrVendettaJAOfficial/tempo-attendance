import {
  Pencil,
  Key,
  UserX,
  UserCheck,
  Trash2,
} from 'lucide-react';

export default function AdminUserActions({
  user,
  superAdminCount,
  onEdit,
  onPassword,
  onDeactivate,
  onActivate,
  onDelete,
}) {
  const isLastSuperAdmin = user.role === 'super_admin' && superAdminCount <= 1;
  const canDelete = user.role !== 'super_admin' || superAdminCount > 1;

  return (
    <div style={{ display: 'flex', gap: '6px' }}>
      <button type="button" className="btn btn-secondary btn-sm" onClick={onEdit} title="Edit">
        <Pencil size={14} />
      </button>
      <button type="button" className="btn btn-secondary btn-sm" onClick={onPassword} title="Change password">
        <Key size={14} />
      </button>
      {user.active ? (
        isLastSuperAdmin ? (
          <button type="button" className="btn btn-secondary btn-sm" disabled title="Cannot deactivate the last Super Admin">
            <UserX size={14} />
          </button>
        ) : (
          <button type="button" className="btn btn-danger-soft btn-sm" onClick={onDeactivate} title="Deactivate">
            <UserX size={14} />
          </button>
        )
      ) : (
        <button type="button" className="btn btn-success btn-sm" onClick={onActivate} title="Activate">
          <UserCheck size={14} />
        </button>
      )}
      {canDelete && (
        <button type="button" className="btn btn-danger-soft btn-sm" onClick={onDelete} title="Delete">
          <Trash2 size={14} />
        </button>
      )}
    </div>
  );
}