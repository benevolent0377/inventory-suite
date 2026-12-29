import { useTheme } from "../theme/useTheme";
import { useEffect, useState } from "react";
import { Eye, EyeOff } from "lucide-react";
import { request } from "../api/client";
import { notify } from "../utils/notify";
import { confirm } from "../utils/confirm";
import CsvExportImport from "../components/ui/CsvExportImport";

const THEMES = [
  { value: "cephalon-teal", label: "Cephalon Teal" },
  { value: "corpus", label: "Corpus" },
  { value: "cy", label: "Cy" },
  { value: "dark", label: "Dark" },
  { value: "grineer", label: "Grineer" },
  { value: "infested", label: "Infested" },
  { value: "jade", label: "Jade" },
  { value: "light", label: "Light" },
  { value: "light-soft-orokin", label: "Light Soft Orokin" },
  { value: "light-void-blue", label: "Light Void Blue" },
  { value: "lotus", label: "Lotus" },
  { value: "murmur", label: "Murmur" },
  { value: "orokin", label: "Orokin" },
  { value: "orokin-gold", label: "Orokin Gold" },
  { value: "solar", label: "Solar" },
  { value: "tenno-steel", label: "Tenno Steel" },
  { value: "venus", label: "Venus" },
  { value: "void", label: "Void" },
];

export default function SettingsPage() {
  const { theme, setTheme, textSize, setTextSize } = useTheme();
  const [error, setError] = useState("");
  const [layoutDensity, setLayoutDensity] = useState(() => localStorage.getItem("inventory-layout-density") || "comfortable");
  const [reduceMotion, setReduceMotion] = useState(() => localStorage.getItem("inventory-reduce-motion") === "true");
  const [currentPasskey, setCurrentPasskey] = useState("");
  const [newPasskey, setNewPasskey] = useState("");
  const [accountUser, setAccountUser] = useState(null);
  const [idleTimeout, setIdleTimeout] = useState(300);

  const [isAdmin] = useState(() => {
    const user = localStorage.getItem("inventory-user");
    if (user) {
      try {
        return JSON.parse(user)?.is_admin === true;
      } catch {
        return false;
      }
    }
    return false;
  });
  const [showAddUser, setShowAddUser] = useState(false);
  const [addUserName, setAddUserName] = useState("");
  const [addUserUsername, setAddUserUsername] = useState("");
  const [addUserEmail, setAddUserEmail] = useState("");
  const [addUserPasskey, setAddUserPasskey] = useState("");
  const [addUserConfirmPasskey, setAddUserConfirmPasskey] = useState("");
  const [showAddUserPasskey, setShowAddUserPasskey] = useState(false);
  const [addUserLoading, setAddUserLoading] = useState(false);
  const [users, setUsers] = useState([]);
  const [locations, setLocations] = useState([]);
  const [newLocationName, setNewLocationName] = useState("");
  const [locationSaving, setLocationSaving] = useState(false);

  useEffect(() => {
    document.documentElement.dataset.layoutDensity = layoutDensity;
    localStorage.setItem("inventory-layout-density", layoutDensity);
  }, [layoutDensity]);

  useEffect(() => {
    document.documentElement.dataset.reduceMotion = reduceMotion ? "true" : "false";
    localStorage.setItem("inventory-reduce-motion", String(reduceMotion));
  }, [reduceMotion]);

  useEffect(() => {
    request("/api/auth/me")
      .then((me) => {
        setAccountUser(me);
        setIdleTimeout(me.idle_timeout_seconds ?? 300);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!isAdmin) return;
    request("/api/users")
      .then((data) => setUsers(data || []))
      .catch((err) => setError(err.message));
    request("/api/locations")
      .then((data) => setLocations(data || []))
      .catch((err) => setError(err.message));
  }, [isAdmin]);

  async function handleChangePasskey(event) {
    event.preventDefault();
    setError("");
    try {
      await request("/api/auth/change-passkey", {
        method: "POST",
        body: JSON.stringify({ current_passkey: currentPasskey, new_passkey: newPasskey }),
      });
      notify("Passkey updated");
      setCurrentPasskey("");
      setNewPasskey("");
    } catch (err) {
      setError(err.message);
    }
  }

  async function handleAddUser(event) {
    event.preventDefault();
    setError("");
    if (addUserPasskey !== addUserConfirmPasskey) {
      setError("Passkeys do not match.");
      return;
    }
    setAddUserLoading(true);
    try {
      await request("/api/auth/register", {
        method: "POST",
        body: JSON.stringify({
          name: addUserName,
          username: addUserUsername,
          email: addUserEmail,
          passkey: addUserPasskey,
        }),
      });
      notify(`User ${addUserUsername} created`);
      setAddUserName("");
      setAddUserUsername("");
      setAddUserEmail("");
      setAddUserPasskey("");
      setAddUserConfirmPasskey("");
      setShowAddUserPasskey(false);
      setShowAddUser(false);
      const data = await request("/api/users");
      setUsers(data || []);
    } catch (err) {
      setError(err.message);
    } finally {
      setAddUserLoading(false);
    }
  }

  async function handleIdleTimeoutChange(event) {
    const seconds = Number(event.target.value);
    setIdleTimeout(seconds);
    setError("");
    if (!accountUser) return;
    try {
      await request(`/api/users/${accountUser.id}`, {
        method: "PUT",
        body: JSON.stringify({
          name: accountUser.name,
          username: accountUser.username,
          email: accountUser.email || "",
          theme: accountUser.theme || "dark",
          idle_timeout_seconds: seconds,
        }),
      });
      let stored = {};
      try {
        stored = JSON.parse(localStorage.getItem("inventory-user") || "{}");
      } catch {
        stored = {};
      }
      localStorage.setItem("inventory-user", JSON.stringify({ ...stored, idle_timeout_seconds: seconds }));
      window.dispatchEvent(new CustomEvent("inventory-user-changed"));
      notify(seconds < 60 ? `Idle timeout set to ${seconds} seconds` : `Idle timeout set to ${seconds / 60} minutes`);
    } catch (err) {
      setError(err.message);
    }
  }

  async function handleAddLocation(event) {
    event.preventDefault();
    const name = newLocationName.trim();
    if (!name) return;
    setError("");
    setLocationSaving(true);
    try {
      await request("/api/locations", { method: "POST", body: JSON.stringify({ name }) });
      setNewLocationName("");
      const data = await request("/api/locations", { skipCache: true });
      setLocations(data || []);
      notify(`Location ${name} added`);
    } catch (err) {
      setError(err.message);
    } finally {
      setLocationSaving(false);
    }
  }

  async function handleDeleteLocation(location) {
    if (!(await confirm(`Delete location "${location.name}"? Products using it will be set to no location.`))) return;
    setError("");
    try {
      await request(`/api/locations/${location.id}`, { method: "DELETE" });
      const data = await request("/api/locations", { skipCache: true });
      setLocations(data || []);
      notify("Location deleted");
    } catch (err) {
      setError(err.message);
    }
  }

  async function handleUnlockUser(userId) {
    setError("");
    try {
      await request(`/api/auth/users/${userId}/unlock`, { method: "POST" });
      notify("User unlocked");
      const data = await request("/api/users");
      setUsers(data || []);
    } catch (err) {
      setError(err.message);
    }
  }

  return (
    <div className="page settings-page">
      <h2>Settings</h2>

      <section className="settings-section">
        <h3>Appearance</h3>
        <label>
          Theme
          <select value={theme} onChange={(event) => setTheme(event.target.value)}>
            {THEMES.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Text Size: {textSize}%
          <input
            type="range"
            min="80"
            max="130"
            step="5"
            value={textSize}
            onChange={(event) => setTextSize(Number(event.target.value))}
          />
        </label>
      </section>

      <section className="settings-section">
        <h3>Accessibility</h3>
        <label>
          Layout Density
          <select value={layoutDensity} onChange={(event) => setLayoutDensity(event.target.value)}>
            <option value="compact">Compact</option>
            <option value="comfortable">Comfortable</option>
            <option value="spacious">Spacious</option>
          </select>
        </label>
        <label>
          <input
            type="checkbox"
            checked={reduceMotion}
            onChange={(event) => setReduceMotion(event.target.checked)}
          />
          {" "}Disable animations and hover motion.
        </label>
      </section>

      <section className="settings-section">
        <h3>Account</h3>
        <label>
          Idle Timeout
          <select value={idleTimeout} onChange={handleIdleTimeoutChange}>
            <option value={30}>30 seconds</option>
            <option value={60}>1 minute</option>
            <option value={120}>2 minutes</option>
            <option value={300}>5 minutes</option>
            <option value={600}>10 minutes</option>
            <option value={900}>15 minutes</option>
            <option value={1800}>30 minutes</option>
          </select>
        </label>
        {/* Admin accounts have no passkey change/reset field; passkey resets
            for admins are also blocked by the API. */}
        {!isAdmin && (
        <form onSubmit={handleChangePasskey}>
          <label>
            Current Passkey
            <input type="password" value={currentPasskey} onChange={(event) => setCurrentPasskey(event.target.value)} required />
          </label>
          <label>
            New Passkey
            <input type="password" value={newPasskey} onChange={(event) => setNewPasskey(event.target.value)} required minLength={8} />
          </label>
          <button type="submit">Update Passkey</button>
        </form>
        )}
      </section>

      {isAdmin && (
        <section className="settings-section">
          <h3>User Management</h3>
          {!showAddUser ? (
            <button type="button" onClick={() => setShowAddUser(true)}>
              Add User
            </button>
          ) : (
            <form onSubmit={handleAddUser}>
              <label>
                Name
                <input value={addUserName} onChange={(event) => setAddUserName(event.target.value)} required />
              </label>
              <label>
                Username
                <input value={addUserUsername} onChange={(event) => setAddUserUsername(event.target.value)} required />
              </label>
              <label>
                Email
                <input value={addUserEmail} onChange={(event) => setAddUserEmail(event.target.value)} />
              </label>
              <label>
                Passkey
                <input
                  type={showAddUserPasskey ? "text" : "password"}
                  value={addUserPasskey}
                  onChange={(event) => setAddUserPasskey(event.target.value)}
                  required
                  minLength={8}
                />
              </label>
              <label>
                Confirm Passkey
                <input
                  type={showAddUserPasskey ? "text" : "password"}
                  value={addUserConfirmPasskey}
                  onChange={(event) => setAddUserConfirmPasskey(event.target.value)}
                  required
                  minLength={8}
                />
              </label>
              <div className="form-actions">
                <button
                  type="button"
                  className="secondary"
                  aria-pressed={showAddUserPasskey}
                  onClick={() => setShowAddUserPasskey((visible) => !visible)}
                >
                  {showAddUserPasskey ? <><EyeOff size={14} /> Hide Passkeys</> : <><Eye size={14} /> Show Passkeys</>}
                </button>
              </div>
              <div className="form-actions">
                <button type="submit" disabled={addUserLoading}>
                  {addUserLoading ? "Creating..." : "Create User"}
                </button>
                <button
                  type="button"
                  className="secondary"
                  onClick={() => {
                    setShowAddUser(false);
                    setAddUserName("");
                    setAddUserUsername("");
                    setAddUserEmail("");
                    setAddUserPasskey("");
                    setAddUserConfirmPasskey("");
                    setShowAddUserPasskey(false);
                    setError("");
                  }}
                >
                  Cancel
                </button>
              </div>
            </form>
          )}

          <div className="user-list" style={{ marginTop: "1rem" }}>
            <h4>Users</h4>
            {users.length === 0 && <p className="muted">No users found.</p>}
            {users.map((u) => {
              const isLocked = Boolean(u.locked_at);
              return (
                <div key={u.id} className="user-list-row" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "0.5rem", padding: "0.5rem 0", borderBottom: "1px solid var(--border)" }}>
                  <div>
                    <strong>{u.name || u.username}</strong>
                    {u.is_admin && <span className="badge" style={{ marginLeft: "0.5rem" }}>Admin</span>}
                    {isLocked && (
                      <span className="error" style={{ marginLeft: "0.5rem", fontSize: "0.85rem" }}>
                        Locked ({u.failed_login_attempts || 0} attempts)
                      </span>
                    )}
                  </div>
                  {isLocked && !u.is_admin && (
                    <button type="button" onClick={() => handleUnlockUser(u.id)}>Unlock</button>
                  )}
                </div>
              );
            })}
          </div>
        </section>
      )}

      {isAdmin && (
        <section className="settings-section">
          <h3>Locations</h3>
          <p className="muted">Locations appear in the location dropdown on the items page.</p>
          <form className="form-row" onSubmit={handleAddLocation}>
            <label>
              New Location
              <input
                value={newLocationName}
                onChange={(event) => setNewLocationName(event.target.value)}
                placeholder="e.g. Store, Warehouse"
                required
              />
            </label>
            <button type="submit" disabled={locationSaving || !newLocationName.trim()}>
              {locationSaving ? "Adding..." : "Add Location"}
            </button>
          </form>
          <div className="user-list" style={{ marginTop: "1rem" }}>
            {locations.length === 0 && <p className="muted">No locations yet.</p>}
            {locations.map((location) => (
              <div
                key={location.id}
                className="user-list-row"
                style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "0.5rem", padding: "0.5rem 0", borderBottom: "1px solid var(--border)" }}
              >
                <strong>{location.name}</strong>
                <button type="button" className="secondary" onClick={() => handleDeleteLocation(location)}>Delete</button>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* CSV export/import is admin-only; the API enforces it too. */}
      {isAdmin && <CsvExportImport />}

      {error && <p className="error">{error}</p>}
    </div>
  );
}