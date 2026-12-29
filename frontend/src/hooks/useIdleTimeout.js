import { useEffect } from "react";
import { request } from "../api/client";

const ACTIVITY_EVENTS = ["mousedown", "keydown", "scroll", "touchstart", "pointermove"];
const CHECK_INTERVAL_MS = 5000;
const DEFAULT_IDLE_SECONDS = 300;
const MIN_IDLE_SECONDS = 30;
const MAX_IDLE_SECONDS = 1800;

function readIdleSeconds() {
  try {
    const user = JSON.parse(localStorage.getItem("inventory-user") || "null");
    const seconds = Number(user?.idle_timeout_seconds);
    if (Number.isFinite(seconds) && seconds >= MIN_IDLE_SECONDS && seconds <= MAX_IDLE_SECONDS) {
      return seconds;
    }
  } catch {
    // Fall back to the default when the stored user cannot be read.
  }
  return DEFAULT_IDLE_SECONDS;
}

// Logs the user out after their configured period of inactivity. The backend
// enforces the same limit on the session, so this timer only makes the logout
// immediate instead of waiting for the next rejected API request.
export function useIdleTimeout() {
  useEffect(() => {
    let timer = null;
    let lastActivity = Date.now();
    let idleSeconds = readIdleSeconds();

    function recordActivity() {
      lastActivity = Date.now();
    }

    function stop() {
      if (timer !== null) {
        window.clearInterval(timer);
        timer = null;
      }
    }

    function start() {
      stop();
      idleSeconds = readIdleSeconds();
      recordActivity();
      if (!localStorage.getItem("inventory-token")) return;
      timer = window.setInterval(() => {
        if (Date.now() - lastActivity < idleSeconds * 1000) return;
        stop();
        sessionStorage.setItem("inventory-idle-logout", "1");
        request("/api/auth/logout", { method: "POST" }).catch(() => {});
        localStorage.removeItem("inventory-token");
        localStorage.removeItem("inventory-user");
        // Force a full page reload so every screen returns to the login gate.
        window.location.reload();
      }, CHECK_INTERVAL_MS);
    }

    ACTIVITY_EVENTS.forEach((eventName) => {
      window.addEventListener(eventName, recordActivity, { passive: true, capture: true });
    });
    window.addEventListener("inventory-user-logged-in", start);
    window.addEventListener("inventory-user-changed", start);
    start();

    return () => {
      stop();
      ACTIVITY_EVENTS.forEach((eventName) => {
        window.removeEventListener(eventName, recordActivity, { capture: true });
      });
      window.removeEventListener("inventory-user-logged-in", start);
      window.removeEventListener("inventory-user-changed", start);
    };
  }, []);
}
