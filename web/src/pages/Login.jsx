import { useState } from 'react';
import { KeyRound, Lock, ShieldCheck, User } from 'lucide-react';
import { api } from '../api.js';
import { Notice, Spinner } from '../components/ui.jsx';

export default function Login({ setupRequired, onDone }) {
  const [username, setUsername] = useState(setupRequired ? 'admin' : '');
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  const submitSetup = async (event) => {
    event.preventDefault();
    setError('');
    if (!username.trim()) {
      setError('Enter a username.');
      return;
    }
    if (password.length < 8) {
      setError('Use a password with at least 8 characters.');
      return;
    }
    if (password !== confirm) {
      setError('The two passwords do not match.');
      return;
    }
    setBusy(true);
    try {
      await api.authSetup(username.trim(), password);
      await onDone();
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  };

  const submitLogin = async (event) => {
    event.preventDefault();
    setError('');
    if (!username.trim() || !password) {
      setError('Enter your username and password.');
      return;
    }
    setBusy(true);
    try {
      await api.authLogin(username.trim(), password);
      await onDone();
    } catch (err) {
      setError(err.message);
      setPassword('');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="login-shell">
      <div className="login-card card">
        <div className="login-brand">
          <span className="brand-mark" aria-hidden="true">
            <Lock size={22} strokeWidth={2.4} />
          </span>
          <div>
            <strong>Tempo Admin</strong>
            <span>Local attendance on this PC</span>
          </div>
        </div>

        {setupRequired ? (
          <form className="login-body" onSubmit={submitSetup}>
            <h1>Set up master admin</h1>
            <p className="login-sub">
              Create the master admin account. After logging in you can add sub-admins with read, write, or read &amp;
              write permission.
            </p>
            {error ? <Notice tone="error">{error}</Notice> : null}
            <label className="field">
              <span>Username</span>
              <input
                type="text"
                value={username}
                onChange={(event) => setUsername(event.target.value)}
                autoComplete="username"
                maxLength={50}
                required
              />
              <small>Letters, numbers, dots, dashes, and underscores only.</small>
            </label>
            <label className="field">
              <span>Password</span>
              <input
                type="password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
                minLength={8}
                autoComplete="new-password"
                required
              />
            </label>
            <label className="field">
              <span>Repeat password</span>
              <input
                type="password"
                value={confirm}
                onChange={(event) => setConfirm(event.target.value)}
                minLength={8}
                autoComplete="new-password"
                required
              />
            </label>
            <button type="submit" className="btn btn-primary login-submit" disabled={busy}>
              {busy ? <Spinner size={16} /> : <KeyRound size={16} />}
              {busy ? 'Creating…' : 'Create master admin'}
            </button>
          </form>
        ) : (
          <form className="login-body" onSubmit={submitLogin}>
            <h1>Log in</h1>
            <p className="login-sub">Enter your username and password.</p>
            {error ? <Notice tone="error">{error}</Notice> : null}
            <label className="field">
              <span>Username</span>
              <input
                type="text"
                value={username}
                onChange={(event) => setUsername(event.target.value)}
                autoComplete="username"
                autoFocus
                required
              />
            </label>
            <label className="field">
              <span>Password</span>
              <input
                type="password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
                autoComplete="current-password"
                required
              />
            </label>
            <button type="submit" className="btn btn-primary login-submit" disabled={busy}>
              {busy ? <Spinner size={16} /> : <User size={16} />}
              {busy ? 'Checking…' : 'Log in'}
            </button>
          </form>
        )}

        <p className="login-foot">
          <ShieldCheck size={14} />
          Accounts and passwords are stored only in the local database on this PC.
        </p>
      </div>
    </div>
  );
}
