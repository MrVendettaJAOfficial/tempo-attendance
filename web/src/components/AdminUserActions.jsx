import {
  Pencil,
  Key,
  UserX,
  UserCheck,
  Trash2,
} from 'lucide-react';

export default function AdminUserActions({
  user,
  onEdit,
  onPassword,
  onDeactivate,
  onActivate,
  onDelete,
}) {
  if (user.role === 'super_admin') {
    return (
      <div style={{ display: 'flex', gap: '6px' }}>
        <button type="button" className="btn btn-secondary btn-sm" onClick={onPassword} title="Reset password">
          <Key size={14} />
        </button>
      </div>
    );
  }

  return (
    <div style={{ display: 'flex', gap: '6px' }}>
      <button type="button" className="btn btn-secondary btn-sm" onClick={onEdit} title="Edit">
        <Pencil size={14} />
      </button>
      <button type="button" className="btn btn-secondary btn-sm" onClick={onPassword} title="Reset password">
        <Key size={14} />
      </button>
      {user.active ? (
        <button type="button" className="btn btn-danger-soft btn-sm" onClick={onDeactivate} title="Disable">
          <UserX size={14} />
        </button>
      ) : (
        <button type="button" className="btn btn-success btn-sm" onClick={onActivate} title="Enable">
          <UserCheck size={14} />
        </button>
      )}
      <button type="button" className="btn btn-danger-soft btn-sm" onClick={onDelete} title="Delete">
        <Trash2 size={14} />
      </button>
    </div>
  );
}
