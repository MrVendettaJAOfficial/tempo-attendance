export class ApiError extends Error {
  constructor(message, status = 0) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
  }
}

function buildQuery(params = {}) {
  const search = new URLSearchParams();
  Object.entries(params).forEach(([key, value]) => {
    if (value !== undefined && value !== null && value !== '') search.set(key, value);
  });
  const query = search.toString();
  return query ? `?${query}` : '';
}

function notifyIfUnauthorized(path, status) {
  if (status === 401 && !path.startsWith('/auth/')) {
    window.dispatchEvent(new Event('tempo-auth-expired'));
  }
}

async function request(path, { method = 'GET', body } = {}) {
  const options = { method, headers: { Accept: 'application/json' }, credentials: 'same-origin' };
  if (body !== undefined) {
    options.headers['Content-Type'] = 'application/json';
    options.body = JSON.stringify(body);
  }

  let response;
  try {
    response = await fetch(`/api${path}`, options);
  } catch {
    throw new ApiError(
      'Cannot reach the local server. Check that Tempo is running on this PC and that this device is on the same network.',
      0
    );
  }

  const text = await response.text();
  let data = null;
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      data = null;
    }
  }

  if (!response.ok) {
    notifyIfUnauthorized(path, response.status);
    const message =
      data?.error ||
      (response.status === 404
        ? 'The local server did not find this request.'
        : `The local server returned an error (${response.status}).`);
    throw new ApiError(message, response.status);
  }
  return data;
}

export async function downloadExport(kind, params = {}) {
  const path = `/export/${kind}${buildQuery(params)}`;
  let response;
  try {
    response = await fetch(`/api${path}`, { credentials: 'same-origin' });
  } catch {
    throw new ApiError('Cannot reach the local server. Check that Tempo is running on this PC.', 0);
  }
  if (!response.ok) {
    notifyIfUnauthorized(path, response.status);
    let message = `The export failed (${response.status}).`;
    try {
      const data = await response.json();
      if (data?.error) message = data.error;
    } catch {
      // Keep the generic message.
    }
    throw new ApiError(message, response.status);
  }
  const blob = await response.blob();
  const disposition = response.headers.get('Content-Disposition') || '';
  const match = disposition.match(/filename="?([^";]+)"?/i);
  const filename = match ? match[1] : `tempo-${kind}.${params.format || 'csv'}`;
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  return filename;
}

export const api = {
  health: () => request('/health'),
  authStatus: () => request('/auth/status'),
  authSetup: (username, password) => request('/auth/setup', { method: 'POST', body: { username, password } }),
  authLogin: (username, password) => request('/auth/login', { method: 'POST', body: { username, password } }),
  authLogout: () => request('/auth/logout', { method: 'POST' }),
  changePassword: (currentPassword, newPassword) =>
    request('/auth/change-password', { method: 'POST', body: { currentPassword, newPassword } }),

  settings: () => request('/settings'),
  updateSettings: (body) => request('/settings', { method: 'PUT', body }),
  dashboard: () => request('/dashboard'),

  employees: () => request('/employees'),
  createEmployee: (body) => request('/employees', { method: 'POST', body }),
  updateEmployee: (id, body) => request(`/employees/${id}`, { method: 'PUT', body }),
  deleteEmployee: (id) => request(`/employees/${id}`, { method: 'DELETE' }),

  attendance: (params) => request(`/attendance${buildQuery(params)}`),
  addManualPunch: (body) => request('/attendance/manual', { method: 'POST', body }),
  updateAttendance: (id, body) => request(`/attendance/${id}`, { method: 'PUT', body }),
  deleteAttendance: (id) => request(`/attendance/${id}`, { method: 'DELETE' }),

  reportSummary: (params) => request(`/reports/summary${buildQuery(params)}`),
  payroll: (params) => request(`/payroll${buildQuery(params)}`),
  logs: (params) => request(`/logs${buildQuery(params)}`),

  backups: () => request('/backups'),
  runBackup: () => request('/backups/run', { method: 'POST' }),
  restoreBackup: (name) => request('/backups/restore', { method: 'POST', body: { name } }),

  testDevice: () => request('/device/test', { method: 'POST' }),
  syncDevice: () => request('/device/sync', { method: 'POST' }),

  // Shifts & Roster
  shifts: () => request('/shifts'),
  createShift: (body) => request('/shifts', { method: 'POST', body }),
  updateShift: (id, body) => request(`/shifts/${id}`, { method: 'PUT', body }),
  deleteShift: (id) => request(`/shifts/${id}`, { method: 'DELETE' }),
  employeeShifts: (employeeId) => request(`/employees/${employeeId}/shifts`),
  createEmployeeShift: (employeeId, body) => request(`/employees/${employeeId}/shifts`, { method: 'POST', body }),
  deleteEmployeeShift: (employeeId, id) => request(`/employees/${employeeId}/shifts/${id}`, { method: 'DELETE' }),
  roster: (params) => request(`/roster${buildQuery(params)}`),
  bulkAssignShifts: (body) => request('/roster/bulk', { method: 'POST', body }),

  // Leave & Holiday
  leaveTypes: () => request('/leave-types'),
  createLeaveType: (body) => request('/leave-types', { method: 'POST', body }),
  updateLeaveType: (id, body) => request(`/leave-types/${id}`, { method: 'PUT', body }),
  deleteLeaveType: (id) => request(`/leave-types/${id}`, { method: 'DELETE' }),
  listLeaveRequests: (params) => request(`/leave-requests${buildQuery(params)}`),
  createLeaveRequest: (body) => request('/leave-requests', { method: 'POST', body }),
  approveLeaveRequest: (id, body) => request(`/leave-requests/${id}/approve`, { method: 'POST', body }),
  deleteLeaveRequest: (id) => request(`/leave-requests/${id}`, { method: 'DELETE' }),
  holidays: () => request('/holidays'),
  createHoliday: (body) => request('/holidays', { method: 'POST', body }),
  updateHoliday: (id, body) => request(`/holidays/${id}`, { method: 'PUT', body }),
  deleteHoliday: (id) => request(`/holidays/${id}`, { method: 'DELETE' }),
  holidaysRange: (params) => request(`/holidays/range${buildQuery(params)}`),

  // Admin Users
  listAdminUsers: () => request('/admin-users'),
  createAdminUser: (body) => request('/admin-users', { method: 'POST', body }),
  updateAdminUser: (id, body) => request(`/admin-users/${id}`, { method: 'PUT', body }),
  deactivateAdminUser: (id) => request(`/admin-users/${id}/deactivate`, { method: 'POST' }),
  deleteAdminUser: (id) => request(`/admin-users/${id}`, { method: 'DELETE' }),
  adminRoles: () => request('/admin-users/roles'),
  changeAdminPassword: (id, body) => request(`/admin-users/${id}/password`, { method: 'POST', body }),
};
