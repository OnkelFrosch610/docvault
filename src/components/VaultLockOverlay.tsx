import React, { useState } from "react";
import { Fingerprint, KeyRound, Lock, ShieldCheck } from "lucide-react";
import type { SecurityStatus } from "../types";

interface VaultLockOverlayProps {
  security: SecurityStatus;
  onUnlockTouchId: () => Promise<void>;
  onUnlockPin: (pin: string) => Promise<void>;
}

export const VaultLockOverlay: React.FC<VaultLockOverlayProps> = ({
  security,
  onUnlockTouchId,
  onUnlockPin,
}) => {
  const [pin, setPin] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleTouchId = async () => {
    setBusy(true);
    setError(null);
    try {
      await onUnlockTouchId();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handlePinSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!pin.trim()) return;
    setBusy(true);
    setError(null);
    try {
      await onUnlockPin(pin.trim());
      setPin("");
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="vault-lock-screen">
      <div className="vault-lock-card">
        <div className="vault-lock-icon">
          <Lock size={30} />
        </div>
        <h2>DocVault ist gesperrt</h2>
        <p className="vault-lock-sub">
          {security.biometric_available
            ? `Authentifiziere dich per ${security.biometric_label}, um deinen lokalen Dokumenten-Tresor und AES-256-GCM geschützte Ordner zu öffnen.`
            : "Gib deine Tresor-PIN ein, um deinen lokalen Dokumenten-Tresor und AES-256-GCM geschützte Ordner zu öffnen."}
        </p>

        {(security.biometric_available || !security.has_pin) && (
          <button
            type="button"
            className="btn btn-primary btn-full vault-touchid-btn"
            disabled={busy}
            onClick={handleTouchId}
          >
            <Fingerprint size={18} />
            <span>
              {busy
                ? "Prüfe Authentifizierung…"
                : security.biometric_available
                  ? `Mit ${security.biometric_label} entsperren`
                  : "Tresor entsperren"}
            </span>
          </button>
        )}

        {security.has_pin && (
          <form className="vault-pin-form" onSubmit={handlePinSubmit}>
            <div className="inline-control">
              <input
                type="password"
                className="text-input"
                autoFocus={!security.biometric_available}
                value={pin}
                onChange={(e) => setPin(e.target.value)}
                placeholder={
                  security.biometric_available
                    ? "Oder Tresor-PIN eingeben…"
                    : "Tresor-PIN eingeben…"
                }
              />
              <button
                type="submit"
                className={`btn btn-sm ${
                  security.biometric_available ? "btn-secondary" : "btn-primary"
                }`}
                disabled={busy || !pin.trim()}
              >
                <KeyRound size={14} />
                <span>{security.biometric_available ? "PIN" : "Entsperren"}</span>
              </button>
            </div>
          </form>
        )}

        {error && <div className="form-error">{error}</div>}

        <div className="vault-lock-footer">
          <ShieldCheck size={13} />
          <span>100 % Lokal · AES-256-GCM · Keine Cloud</span>
        </div>
      </div>
    </div>
  );
};
