import { NavLink, Outlet } from 'react-router-dom';
import {
  BarChart3,
  Calendar,
  CalendarDays,
  Clock,
  Cpu,
  Database,
  LayoutDashboard,
  LogOut,
  RotateCcw,
  ScrollText,
  Shield,
  Users,
  Wallet,
} from 'lucide-react';
import { api } from '../api.js';

const NAV = [
  { to: '/', label: 'Dashboard', icon: LayoutDashboard, end: true },
  { to: '/attendance', label: 'Attendance', icon: Clock },
  { to: '/employees', label: 'Employees', icon: Users },
  { to: '/reports', label: 'Reports', icon: BarChart3 },
  { to: '/payroll', label: 'Payroll', icon: Wallet },
  { to: '/leave', label: 'Leave', icon: CalendarDays },
  { to: '/roster', label: 'Roster', icon: Calendar },
  { to: '/shifts', label: 'Shifts', icon: RotateCcw },
  { to: '/admin-users', label: 'Admin Users', icon: Shield },
  { to: '/logs', label: 'Logs', icon: ScrollText },
  { to: '/device', label: 'Device', icon: Cpu },
];

function Brand({ compact = false }) {
  return (
    <div className={`brand ${compact ? 'brand-compact' : ''}`}>
      <span className="brand-mark" aria-hidden="true">
        <Clock size={compact ? 19 : 23} strokeWidth={2.5} />
      </span>
      <span className="brand-copy">
        <span className="brand-name">Tempo</span>
        {compact ? null : <span className="brand-sub">ZKTeco attendance</span>}
      </span>
    </div>
  );
}

const ROLE_LABEL = {
  super_admin: 'Master admin',
  read_write: 'Read & write',
  read_only: 'Read only',
  write_only: 'Write only',
};

export default function Layout({ user }) {
  const canRead = user?.canRead !== false;
  const nav = NAV.filter((item) => item.to !== '/admin-users' || user?.isMaster);

  const logout = async () => {
    try {
      await api.authLogout();
    } catch {
      // Still reload to the login screen.
    }
    window.location.href = '/';
  };

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <Brand />

        <div className="nav-label">Workspace</div>
        <nav className="side-nav" aria-label="Main navigation">
          {nav.map(({ to, label, icon: Icon, end }) => (
            <NavLink key={to} to={to} end={end} className={({ isActive }) => `nav-link ${isActive ? 'active' : ''}`}>
              <Icon size={19} strokeWidth={2.1} />
              <span>{label}</span>
            </NavLink>
          ))}
        </nav>

        <div className="sidebar-spacer" />

        <button type="button" className="nav-link logout-btn" onClick={logout}>
          <LogOut size={19} strokeWidth={2.1} />
          <span>Log out</span>
        </button>

        <div className="local-card">
          <span className="local-card-icon">
            <Database size={18} />
          </span>
          <strong>Private by design</strong>
          <p>All records stay in a local database on this PC. No cloud account is needed.</p>
          <div className="local-status">
            <span className="pulse-dot" />
            {user ? `Signed in as ${user.username} · ${ROLE_LABEL[user.role] || user.role}` : 'Admin session active'}
          </div>
        </div>
      </aside>

      <header className="mobile-header">
        <Brand compact />
        <button type="button" className="btn btn-secondary btn-sm" onClick={logout}>
          <LogOut size={14} />
          Log out
        </button>
      </header>

      <main className="main">
        {canRead ? (
          <Outlet />
        ) : (
          <div className="page">
            <header className="page-head">
              <div>
                <div className="eyebrow">Permission</div>
                <h1>Write-only account</h1>
                <p className="page-sub">
                  This account can make changes but does not have read permission to view pages. Ask the master admin
                  to add read permission if you need to view data in the app.
                </p>
              </div>
            </header>
          </div>
        )}
      </main>

      <nav className="bottom-nav" aria-label="Main navigation">
        {nav.map(({ to, label, icon: Icon, end }) => (
          <NavLink key={to} to={to} end={end} className={({ isActive }) => `bottom-link ${isActive ? 'active' : ''}`}>
            <Icon size={20} strokeWidth={2.15} />
            <span>{label}</span>
          </NavLink>
        ))}
      </nav>
    </div>
  );
}
