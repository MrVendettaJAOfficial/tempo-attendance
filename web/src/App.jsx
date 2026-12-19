import { useCallback, useEffect, useState } from 'react';
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import Layout from './components/Layout.jsx';
import { PageLoader, ToastProvider } from './components/ui.jsx';
import { api } from './api.js';
import Login from './pages/Login.jsx';
import Dashboard from './pages/Dashboard.jsx';
import Attendance from './pages/Attendance.jsx';
import Employees from './pages/Employees.jsx';
import Reports from './pages/Reports.jsx';
import Payroll from './pages/Payroll.jsx';
import Logs from './pages/Logs.jsx';
import Device from './pages/Device.jsx';
import Shifts from './pages/Shifts.jsx';
import Roster from './pages/Roster.jsx';
import Leave from './pages/Leave.jsx';
import AdminUsers from './pages/AdminUsers.jsx';

function AppShell() {
  const [auth, setAuth] = useState(null);
  const [loadError, setLoadError] = useState('');

  const check = useCallback(async () => {
    try {
      setLoadError('');
      const result = await api.authStatus();
      setAuth(result);
    } catch (error) {
      setLoadError(error.message);
    }
  }, []);

  useEffect(() => {
    check();
    const onExpired = () => setAuth((current) => (current ? { ...current, authenticated: false } : current));
    window.addEventListener('tempo-auth-expired', onExpired);
    return () => window.removeEventListener('tempo-auth-expired', onExpired);
  }, [check]);

  if (loadError) {
    return (
      <div className="login-shell">
        <div className="login-card card">
          <div className="login-body">
            <h1>Cannot reach Tempo</h1>
            <p className="login-sub">{loadError}</p>
            <button type="button" className="btn btn-primary login-submit" onClick={check}>
              Try again
            </button>
          </div>
        </div>
      </div>
    );
  }

  if (!auth) {
    return (
      <div className="login-shell">
        <PageLoader label="Checking admin login…" />
      </div>
    );
  }

  if (!auth.authenticated) {
    return <Login setupRequired={auth.setupRequired} onDone={check} />;
  }

  return (
    <Routes>
      <Route element={<Layout user={auth.user} />}>
        <Route index element={<Dashboard />} />
        <Route path="attendance" element={<Attendance />} />
        <Route path="employees" element={<Employees />} />
        <Route path="reports" element={<Reports />} />
        <Route path="payroll" element={<Payroll />} />
        <Route path="logs" element={<Logs />} />
        <Route path="device" element={<Device />} />
        <Route path="shifts" element={<Shifts />} />
        <Route path="roster" element={<Roster />} />
        <Route path="leave" element={<Leave />} />
        <Route
          path="admin-users"
          element={auth.user?.isMaster ? <AdminUsers user={auth.user} /> : <Navigate to="/" replace />}
        />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Route>
    </Routes>
  );
}

export default function App() {
  return (
    <BrowserRouter>
      <ToastProvider>
        <AppShell />
      </ToastProvider>
    </BrowserRouter>
  );
}
