import { useState } from 'react';
import { Check, Copy, KeyRound, Lock, ShieldCheck, Smartphone } from 'lucide-react';
import { QRCodeSVG } from 'qrcode.react';
import { api } from '../api.js';
import { Notice, Spinner } from '../components/ui.jsx';

export default function Login({ setupRequired: initialSetup, onDone }) {
  const [setupRequired, setSetupRequired] = useState(initialSetup);
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [code, setCode] = useState('');
  const [secretData, setSecretData] = useState(null);
  const [copied, setCopied] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  const copySecret = async () => {
    if (!secretData?.secret) return;
    try {
      const plain = secretData.secret.replace(/(.{4})/g, '$1 ').trim();
      await navigator.clipboard.writeText(plain);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      setError('Could not copy. Select the secret and copy it by hand.');
    }
  };

  const submitSetup = async (event) => {
    event.preventDefault();
    setError('');
    if (password.length < 8) {
      setError('Use an admin password with at least 8 characters.');
      return;
    }
    if (password !== confirm) {
      setError('The two passwords do not match.');
      return;
    }
    setBusy(true);
    try {
      const result = await api.authSetup(password);
      setSecretData(result);
      setPassword('');
      setConfirm('');
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  };

  const submitLogin = async (event) => {
    event.preventDefault();
    setError('');
    setBusy(true);
    try {
      await api.authLogin(password, code);
      await onDone();
    } catch (err) {
      setError(err.message);
      setCode('');
    } finally {
      setBusy(false);
    }
  };

  const goToLogin = () => {
    setSecretData(null);
    setSetupRequired(false);
    setError('');
    setCode('');
  };

  const secretDisplay = secretData?.secret?.replace(/(.{4})/g, '$1 ').trim();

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

        {secretData ? (
          <div className="login-body">
            <h1>Connect your authenticator app</h1>
            <p className="login-sub">
              Open Google Authenticator, Authy, Microsoft Authenticator or any TOTP app. Scan this QR code with the phone camera:
            </p>
            <div className="qr-box">
              <QRCodeSVG value={secretData.otpauthUri} size={180} marginSize={2} level="M" />
            </div>
            <p className="login-sub">Or add the account manually and enter this secret key:</p>
            <div className="secret-box">
              <code>{secretDisplay}</code>
              <button type="button" className="btn btn-secondary btn-sm" onClick={copySecret}>
                {copied ? <Check size={15} /> : <Copy size={15} />}
                {copied ? 'Copied' : 'Copy'}
              </button>
            </div>
            <p className="login-hint">
              You can also open this link on the phone that has the authenticator app:{' '}
              <a href={secretData.otpauthUri}>add Tempo to authenticator</a>
            </p>
            <Notice tone="info">
              <span>
                The app will show a new 6-digit code every 30 seconds. Keep the secret safe. You need it to log in.
              </span>
            </Notice>
            <button type="button" className="btn btn-primary login-submit" onClick={goToLogin}>
              <ShieldCheck size={16} />
              I added the account, go to login
            </button>
          </div>
        ) : setupRequired ? (
          <form className="login-body" onSubmit={submitSetup}>
            <h1>Set up admin login</h1>
            <p className="login-sub">
              This is the first start. Create the admin password. After that you will connect a 2FA authenticator app. Every page is
              locked behind this login.
            </p>
            {error ? <Notice tone="error">{error}</Notice> : null}
            <label className="field">
              <span>Admin password</span>
              <input
                type="password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
                minLength={8}
                autoComplete="new-password"
                placeholder="At least 8 characters"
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
              {busy ? 'Creating…' : 'Create admin login'}
            </button>
          </form>
        ) : (
          <form className="login-body" onSubmit={submitLogin}>
            <h1>Admin login</h1>
            <p className="login-sub">
              Enter the admin password and the 6-digit code from your authenticator app. Both are needed.
            </p>
            {error ? <Notice tone="error">{error}</Notice> : null}
            <label className="field">
              <span>Admin password</span>
              <input
                type="password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
                autoComplete="current-password"
                required
              />
            </label>
            <label className="field">
              <span>2FA code</span>
              <input
                type="text"
                inputMode="numeric"
                value={code}
                onChange={(event) => setCode(event.target.value.replace(/\D/g, '').slice(0, 6))}
                autoComplete="one-time-code"
                placeholder="6-digit code"
                className="code-input"
                required
              />
              <small>Open the authenticator app on your phone to see the code.</small>
            </label>
            <button type="submit" className="btn btn-primary login-submit" disabled={busy}>
              {busy ? <Spinner size={16} /> : <Smartphone size={16} />}
              {busy ? 'Checking…' : 'Log in'}
            </button>
          </form>
        )}

        <p className="login-foot">
          <ShieldCheck size={14} />
          The password and 2FA secret are stored only in the local database on this PC.
        </p>
      </div>
    </div>
  );
}
