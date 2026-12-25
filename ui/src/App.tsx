import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { useTauriEvent } from "./lib/useTauriEvent";
import { messageDialog } from "./lib/dialogs";
import { errorMessage } from "./lib/errors";
import { Icon, type IconName } from "./components/Icon";
import CrashNotice from "./components/CrashNotice";
import { startDownloadStore } from "./lib/downloadStore";
import HomeScreen from "./screens/HomeScreen";
import DictationScreen from "./screens/DictationScreen";
import InsightsScreen from "./screens/InsightsScreen";
import DictionaryScreen from "./screens/DictionaryScreen";
import CommandModeScreen from "./screens/CommandModeScreen";
import NotetakerScreen from "./screens/NotetakerScreen";
import TransformsScreen from "./screens/TransformsScreen";
import AutoTextScreen from "./screens/AutoTextScreen";
import ModelsScreen from "./screens/ModelsScreen";
import SettingsScreen from "./screens/SettingsScreen";
import ProScreen from "./screens/ProScreen";
import { isSettingsTab, type SettingsTabId } from "./settings/tabs/shared";
import OnboardingScreen from "./screens/OnboardingScreen";
import { shouldShowPermissionRepair, type Permission } from "./lib/permissions";
import DeveloperScreen from "./screens/DeveloperScreen";
import { useRuntimeStatus } from "./lib/runtimeStatus";
import { DEFAULT_POLISH_TAB, resolveRoute, type PolishTab } from "./screens/polish/polishRoutes";

type Screen =
  | "home"
  | "dictation"
  | "insights"
  | "transforms"
  | "autotext"
  | "dictionary"
  | "command-mode"
  | "notetaker"
  | "models"
  | "settings"
  | "pro"
  | "developer";

// Grouped sidebar (item 11): items are arranged into product sections so the
// user can find a feature by what it does, not by scrolling a flat list.
// The group label is hidden in the narrow (icon-only) layout.
type NavItem = { id: Screen; label: string; icon: IconName };
const NAV_GROUPS_BASE: { label: string; items: NavItem[] }[] = [
  {
    label: "App",
    items: [
      { id: "home", label: "Home", icon: "home" },
      { id: "insights", label: "Insights", icon: "insights" },
    ],
  },
  {
    label: "Record",
    items: [
      { id: "dictation", label: "Dictation", icon: "dictation" },
      { id: "notetaker", label: "Notetaker", icon: "notetaker" },
    ],
  },
  {
    label: "Process",
    items: [
      { id: "transforms", label: "Polish", icon: "sparkles" },
      { id: "autotext", label: "AutoText", icon: "autotext" },
      { id: "dictionary", label: "Dictionary", icon: "dictionary" },
      { id: "command-mode", label: "Command Mode", icon: "zap" },
    ],
  },
  {
    label: "System",
    items: [
      { id: "models", label: "Models", icon: "models" },
      { id: "settings", label: "Settings", icon: "settings" },
    ],
  },
  {
    // Last group, after the features it explains: the plan page is where a
    // user lands once the lock or the sidebar has shown them what Pro is.
    label: "Plan",
    items: [{ id: "pro", label: "Teletype Pro", icon: "sparkles" }],
  },
];

// Style and Personalization are tabs inside Polish now (owner decision Q5, spec
// P2-1). Their old ids still work as deep links through ROUTE_ALIASES in
// screens/polish/polishRoutes.ts.

// The screen ids a `navigate` event may carry: every sidebar entry, plus the
// Developer tab, which only joins the nav when it is enabled.
const NAVIGABLE_SCREENS: Screen[] = [
  ...NAV_GROUPS_BASE.flatMap((group) => group.items.map((item) => item.id)),
  "developer",
];

// The sidebar shows whichever icon the user picked. The light tile is the default.
const APP_ICON_SRC: Record<string, string> = {
  white: "/teletype-app-icon-white.png",
  purple: "/teletype-app-icon-purple.png",
};

export default function App() {
  const [screen, setScreen] = useState<Screen>("home");
  const [focusShortcuts, setFocusShortcuts] = useState(false);
  // The Polish tab lives here, not in the screen, so a `transforms:<tab>` link
  // can pick it and it survives leaving Polish and coming back.
  const [polishTab, setPolishTab] = useState<PolishTab>(DEFAULT_POLISH_TAB);
  // The Settings tab a `settings:<tab>` link asked for. Only real tab ids are
  // passed on; "settings:shortcuts" is the Shortcuts jump handled by
  // focusShortcuts, and a bare "settings" clears it so the same link works twice.
  const [settingsTab, setSettingsTab] = useState<SettingsTabId | undefined>(undefined);
  const [dictationState, setDictationState] = useState<string>("idle");
  const [onboardingDone, setOnboardingDone] = useState<boolean | null>(null);
  // Decided once at launch: onboarding was done earlier but a required
  // permission is missing (revoked, or reset by a changed signature).
  const [permissionRepair, setPermissionRepair] = useState<boolean>(false);
  const [appIcon, setAppIcon] = useState<string>("white");
  const [developerTabEnabled, setDeveloperTabEnabled] = useState<boolean>(false);
  const [theme, setTheme] = useState<string>("system");
  const [reduceMotion, setReduceMotion] = useState<boolean>(false);
  // Responsive: collapse the nav to icons-only when the window is narrow.
  const [narrow, setNarrow] = useState<boolean>(false);
  // Shown under the sidebar status so a user can say which build they are on.
  // Empty until the IPC answers; the row is not rendered while it is empty.
  const [appVersion, setAppVersion] = useState<string>("");
  useEffect(() => {
    const mq = window.matchMedia("(max-width: 760px)");
    setNarrow(mq.matches);
    const handler = (e: MediaQueryListEvent) => setNarrow(e.matches);
    mq.addEventListener("change", handler);
    return () => mq.removeEventListener("change", handler);
  }, []);
  // A transform skip/fallback toast shown at dictation time (P1-16 T7b).
  const [skipToast, setSkipToast] = useState<string | null>(null);
  // One timer for the whole toast: a second message resets the clock instead
  // of letting the first timer dismiss the second one early.
  const skipToastTimer = useRef<number | null>(null);
  // Escape-recovery offer: a crashed run left a spool behind. The backend
  // emits "recovery-available" at startup, but it fires before this UI
  // mounts, so mount also polls recovery_status to catch it.
  const [recoverySeconds, setRecoverySeconds] = useState<number | null>(null);
  const [recoveryTotalSeconds, setRecoveryTotalSeconds] = useState<number | null>(null);
  const [recoveryTruncated, setRecoveryTruncated] = useState<boolean>(false);
  const [recoveredText, setRecoveredText] = useState<string | null>(null);
  const [recoveryBusy, setRecoveryBusy] = useState(false);
  // Live model state for the nav footer. Polled coarsely and paused when the
  // window is hidden; see lib/runtimeStatus.tsx for why this is not an event.
  const runtime = useRuntimeStatus().status;

  useEffect(() => {
    getVersion()
      .then(setAppVersion)
      .catch((e) => console.error("getVersion failed", e));
  }, []);

  // A standing notice the backend set for itself (a migration, a degraded
  // fallback). It lives in settings so it survives a restart and stays until
  // the user acknowledges it — see dismiss_pending_notice.
  const [pendingNotice, setPendingNotice] = useState<string | null>(null);
  const [crashNotice, setCrashNotice] = useState<string | null>(null);
  const dismissNotice = async () => {
    setPendingNotice(null);
    try {
      // No arguments: the backend clears settings.pendingNotice itself.
      await invoke("dismiss_pending_notice");
    } catch (e) {
      // The banner is informational; a missing or failing command must never
      // trap the user behind it. It stays cleared locally for this session.
      console.warn("[teletype] dismiss_pending_notice failed:", e);
    }
  };

  // Apply the theme and motion preferences to <html>. "system" (the default)
  // removes the data-theme attribute so the OS media query decides; "light"/
  // "dark" force the palette. Reduce Motion, when on, sets data-motion so the
  // CSS near-instant rule applies; when off the OS preference still applies.
  useEffect(() => {
    const root = document.documentElement;
    if (theme === "system") root.removeAttribute("data-theme");
    else root.dataset.theme = theme;
    if (reduceMotion) root.dataset.motion = "reduced";
    else root.removeAttribute("data-motion");
  }, [theme, reduceMotion]);

  // Keep model-download-progress alive across screen unmounts.
  useEffect(() => {
    startDownloadStore();
  }, []);

  useTauriEvent<{ phase: string; text?: string }>("dictation-state", ({ payload }) => {
    setDictationState(payload.phase);
    // Surface a transform skip/fallback message as a toast. The backend sends
    // UiState::Message with the skip text; we show it for a few seconds.
    if (payload.phase === "message" && payload.text) {
      setSkipToast(payload.text);
      if (skipToastTimer.current !== null) window.clearTimeout(skipToastTimer.current);
      skipToastTimer.current = window.setTimeout(() => setSkipToast(null), 6000);
    }
  });

  // Screen jumps that start outside this window: the tray menu's "Settings…"
  // emits `navigate` with a screen id (crates/teletype-desktop/src/tray.rs), as
  // does `open_main_window(route)`, and the cross-screen links in Settings emit
  // the same event. An unknown route is ignored rather than blanking the UI.
  //
  // Every route, from an event or from a screen's onNavigate prop, goes through
  // goTo so the alias table and `screen:tab` links behave the same everywhere.
  const goTo = (route: string) => {
    const target = resolveRoute(route, NAVIGABLE_SCREENS);
    if (!target) {
      console.warn(`[teletype] navigate("${route}"): unknown screen`);
      return;
    }
    // "settings:shortcuts" lands on the single canonical Shortcuts section
    // inside Settings.
    setFocusShortcuts(target.screen === "settings" && target.tab === "shortcuts");
    if (target.screen === "transforms" && target.tab) setPolishTab(target.tab as PolishTab);
    if (target.screen === "settings") setSettingsTab(isSettingsTab(target.tab) ? target.tab : undefined);
    setScreen(target.screen as Screen);
  };
  useTauriEvent<string>("navigate", ({ payload }) => goTo(payload));

  // Launch-time permission check (once). Settings may still be loading, so it
  // uses the settings' own answer for "onboarding done" rather than the
  // optimistic default.
  useEffect(() => {
    let cancelled = false;
    Promise.all([
      invoke<{ hasCompletedOnboarding?: boolean }>("get_settings"),
      invoke<Permission[]>("get_permissions"),
    ])
      .then(([s, perms]) => {
        if (!cancelled && shouldShowPermissionRepair(s.hasCompletedOnboarding ?? true, perms)) {
          setPermissionRepair(true);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    invoke<{ hasCompletedOnboarding: boolean; appIcon: string; enableDeveloperTab?: boolean; theme?: string; reduceMotion?: boolean; pendingNotice?: string | null; crashNotice?: string | null }>(
      "get_settings"
    )
      .then((s) => {
        setOnboardingDone(s.hasCompletedOnboarding);
        if (s.appIcon) setAppIcon(s.appIcon);
        setDeveloperTabEnabled(!!s.enableDeveloperTab);
        setTheme(s.theme || "system");
        setReduceMotion(!!s.reduceMotion);
        setPendingNotice(s.pendingNotice ?? null);
        setCrashNotice(s.crashNotice ?? null);
      })
      .catch((e) => {
        console.error("[teletype] get_settings failed:", e);
        // A failed settings read must not trap a configured user on a
        // transient error (permissions.ts rule). Show onboarding with a
        // retry so the user can get back in.
        setOnboardingDone(false);
      });
  }, []);

  // Re-fetch settings when the backend emits settings-changed (e.g. after
  // toggling "Show Developer tab" in Settings). Without this, the NAV array
  // is computed once on mount and never updates.
  useTauriEvent<{ path: string; seconds: number; totalSeconds?: number; truncated?: boolean }>(
    "recovery-available",
    ({ payload }) => {
      setRecoverySeconds(payload.seconds);
      setRecoveryTotalSeconds(payload.totalSeconds ?? payload.seconds);
      setRecoveryTruncated(payload.truncated ?? false);
    }
  );

  useEffect(() => {
    // Catch a spool the startup event fired before this UI subscribed.
    invoke<{ seconds: number; truncated: boolean; totalSeconds: number } | null>("recovery_status")
      .then((s) => {
        if (s) {
          setRecoverySeconds(s.seconds);
          setRecoveryTotalSeconds(s.totalSeconds);
          setRecoveryTruncated(s.truncated);
        }
      })
      .catch(() => {});
  }, []);

  const recoverSpool = async () => {
    setRecoveryBusy(true);
    try {
      const text = await invoke<string>("recover_last_dictation");
      setRecoveredText(text);
    } catch (e) {
      setRecoveredText(`Recovery failed: ${errorMessage(e)}`);
    } finally {
      setRecoveryBusy(false);
    }
  };

  const discardSpool = async () => {
    await invoke("discard_recovery").catch(() => {});
    setRecoverySeconds(null);
    setRecoveredText(null);
  };

  // Auto-learn undo offer: the backend emits this when personalization
  // learns from an edit. The tray menu carries the same offer for when this
  // window is closed; the toast is the visible half.
  const [learnedOffer, setLearnedOffer] = useState<{ message: string; ids: string[] } | null>(null);
  useTauriEvent<{ message: string; ids: string[] }>("learned-preference", ({ payload }) => {
    setLearnedOffer(payload);
  });
  const undoLearned = async () => {
    if (!learnedOffer) return;
    try {
      const result = await invoke<string>("undo_learned", { ids: learnedOffer.ids });
      if (result === "stale") {
        void messageDialog("That change was already undone or expired.", {
          title: "Already undone",
          kind: "info",
        });
      }
    } catch (e) {
      // Surface the failure instead of silently swallowing it. A dead Undo
      // button that looks working is worse than an honest error.
      console.error("[teletype] undo_learned failed:", e);
      void messageDialog(`Could not undo the learned preference: ${e}`, {
        title: "Undo failed",
        kind: "error",
      });
    }
    setLearnedOffer(null);
  };

  useTauriEvent<void>("settings-changed", () => {
    invoke<{ hasCompletedOnboarding: boolean; appIcon: string; enableDeveloperTab?: boolean; theme?: string; reduceMotion?: boolean; pendingNotice?: string | null; crashNotice?: string | null }>(
      "get_settings"
    )
      .then((s) => {
        setOnboardingDone(s.hasCompletedOnboarding);
        if (s.appIcon) setAppIcon(s.appIcon);
        setDeveloperTabEnabled(!!s.enableDeveloperTab);
        setTheme(s.theme || "system");
        setReduceMotion(!!s.reduceMotion);
        setPendingNotice(s.pendingNotice ?? null);
        setCrashNotice(s.crashNotice ?? null);
      })
      .catch((e) => {
        console.error("[teletype] settings-changed refetch failed:", e);
      });
  });


  if (onboardingDone === null) {
    // Settings have not loaded yet: render nothing rather than guessing.
    return null;
  }
  if (!onboardingDone) {
    return (
      <OnboardingScreen
        onCompleted={() => {
          setOnboardingDone(true);
          setPermissionRepair(false);
        }}
      />
    );
  }
  if (permissionRepair) {
    return <OnboardingScreen repair onCompleted={() => setPermissionRepair(false)} />;
  }

  const listening = dictationState !== "idle";
  // Append the Developer group only when the tab is enabled, so the sidebar
  // stays honest about what is reachable.
  const navGroups: { label: string; items: NavItem[] }[] = developerTabEnabled
    ? [
        ...NAV_GROUPS_BASE,
        { label: "Debug", items: [{ id: "developer", label: "Developer", icon: "terminal" as IconName }] },
      ]
    : NAV_GROUPS_BASE;

  // The footer dot is the one piece of state visible from every screen, so it
  // has to be true at all times rather than only when it looks good. Dictation
  // phase wins when it is anything but idle, because that is what the user is
  // doing right now; otherwise the answer comes from the runtime. The
  // "error" branch keeps the footer consistent with the shared StatusRow,
  // which renders the same state as a warning, not a green "Ready".
  const navStatus = listening
    ? {
        label: dictationState,
        color: "var(--success)",
        title: `Dictation: ${dictationState}`,
      }
    : !runtime
      ? { label: "Checking…", color: "var(--text-tertiary)", title: "Checking what is loaded" }
      : runtime.speech.state === "missing" || runtime.speech.state === "none"
        ? {
            label: "Model needed",
            color: "var(--warning)",
            title: runtime.speech.detail,
          }
        : runtime.speech.state === "error"
          ? {
              label: "Model error",
              color: "var(--warning)",
              title: runtime.speech.detail,
            }
        : runtime.speech.state === "loading"
          ? {
              label: "Loading model…",
              color: "var(--accent)",
              title: runtime.speech.detail,
            }
          : {
              label: "Ready",
              color: "var(--success)",
              title: `${runtime.speech.label} is available. ${runtime.speech.detail}`,
            };

  return (
    <div style={{ display: "flex", height: "100vh", position: "relative" }}>
      {/* One fixed stack for every shell toast. They used to each pin to
          bottom: 26 on their own, so two toasts at once (the recovery offer
          stays up until dismissed while a dictation toast can fire any time)
          landed on the same spot and one hid the other. */}
      {(skipToast !== null || recoverySeconds !== null || recoveredText !== null || learnedOffer !== null) && (
        <div
          style={{
            position: "fixed",
            bottom: 26,
            left: "50%",
            transform: "translateX(-50%)",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            gap: 10,
            zIndex: 1000,
            maxWidth: 520,
            width: "max-content",
          }}
        >
          {skipToast && (
            <div
              style={{
                background: "var(--text)",
                color: "var(--bg)",
                fontSize: 13,
                fontWeight: 500,
                padding: "11px 20px",
                borderRadius: "var(--radius-pill)",
                boxShadow: "var(--shadow-3)",
                animation: "fade-in 0.18s ease-out",
                maxWidth: 520,
                textAlign: "center",
              }}
            >
              <span
                aria-hidden
                style={{
                  display: "inline-block",
                  width: 6,
                  height: 6,
                  borderRadius: "50%",
                  background: "var(--warning)",
                  marginRight: 8,
                  verticalAlign: "middle",
                }}
              />
              {skipToast}
            </div>
          )}
          {(recoverySeconds !== null || recoveredText !== null) && (
            <div
              style={{
                background: "var(--text)",
                color: "var(--bg)",
                fontSize: 13,
                fontWeight: 500,
                padding: "12px 20px",
                borderRadius: "var(--radius)",
                boxShadow: "var(--shadow-3)",
                animation: "fade-in 0.18s ease-out",
                maxWidth: 520,
                textAlign: "center",
              }}
              role="alert"
            >
              {recoveredText === null ? (
                <>
                  <div>
                    {recoveryTruncated && recoverySeconds !== null && recoveryTotalSeconds !== null && recoveryTotalSeconds > recoverySeconds
                      ? `Found ~${recoverySeconds}s of a ~${recoveryTotalSeconds}s take. The rest was lost when Teletype stopped. Recover what survived?`
                      : `Unfinished dictation (~${recoverySeconds}s) from a previous run. Recover it?`}
                  </div>
                  <div style={{ marginTop: 8, display: "flex", gap: 8, justifyContent: "center" }}>
                    <button onClick={recoverSpool} disabled={recoveryBusy}>
                      {recoveryBusy ? "Recovering…" : "Recover"}
                    </button>
                    <button onClick={discardSpool} disabled={recoveryBusy}>
                      Discard
                    </button>
                  </div>
                </>
              ) : (
                <>
                  <div style={{ maxHeight: 120, overflow: "auto", textAlign: "left" }}>{recoveredText}</div>
                  <div style={{ marginTop: 4, fontSize: 12, color: "var(--bg)", opacity: 0.7 }}>
                    Saved to History.
                  </div>
                  <div style={{ marginTop: 8 }}>
                    <button onClick={discardSpool}>Dismiss</button>
                  </div>
                </>
              )}
            </div>
          )}
          {learnedOffer && (
            <div
              style={{
                background: "var(--text)",
                color: "var(--bg)",
                fontSize: 13,
                fontWeight: 500,
                padding: "12px 20px",
                borderRadius: "var(--radius)",
                boxShadow: "var(--shadow-3)",
                animation: "fade-in 0.18s ease-out",
                maxWidth: 520,
                textAlign: "center",
              }}
              role="alert"
            >
              <div>{learnedOffer.message}</div>
              <div style={{ marginTop: 8, display: "flex", gap: 8, justifyContent: "center" }}>
                <button onClick={undoLearned}>Undo</button>
                <button onClick={() => setLearnedOffer(null)}>Keep</button>
              </div>
            </div>
          )}
        </div>
      )}
      <nav
        style={{
          width: narrow ? 68 : 248,
          flex: narrow ? "0 0 68px" : "0 0 248px",
          background: "var(--surface)",
          borderRight: "1px solid var(--border-subtle)",
          padding: narrow ? "20px 10px 14px" : "22px 14px 16px",
          display: "flex",
          flexDirection: "column",
          transition: "width 0.15s ease",
          overflow: "hidden",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 11, padding: narrow ? "0 0 18px" : "0 12px 22px", justifyContent: narrow ? "center" : "flex-start" }}>
          <img
            src={APP_ICON_SRC[appIcon] ?? APP_ICON_SRC.white}
            alt=""
            width={32}
            height={32}
            style={{ borderRadius: 9, boxShadow: "var(--shadow-1)" }}
          />
          {!narrow && (
            <span
              style={{
                fontFamily: "var(--font-display)",
                fontWeight: 600,
                fontSize: 21,
                letterSpacing: "-0.04em",
                lineHeight: 1,
                whiteSpace: "nowrap",
                color: "var(--text)",
              }}
            >
              Teletype
            </span>
          )}
        </div>
        {/* The list scrolls and the footer status does not. With 15 destinations
            the last group used to be pushed off the bottom of a normal-height
            window with no way to see that more existed. */}
        <div
          className="tt-scroll-thin"
          style={{
            flex: 1,
            minHeight: 0,
            display: "flex",
            flexDirection: "column",
            gap: 2,
            paddingRight: 4,
            marginRight: -2,
          }}
        >
          {navGroups.map((group, gi) => (
            <div key={group.label} style={{ display: "flex", flexDirection: "column", gap: 2, marginTop: gi === 0 ? 0 : narrow ? 12 : 20 }}>
              {!narrow && (
                <div
                  style={{
                    padding: "0 14px",
                    marginBottom: 6,
                    fontSize: 10.5,
                    fontWeight: 600,
                    letterSpacing: "0.1em",
                    textTransform: "uppercase",
                    color: "var(--text-tertiary)",
                  }}
                >
                  {group.label}
                </div>
              )}
              {group.items.map((item) => {
                const active = screen === item.id;
                return (
                  <button
                    key={item.id}
                    className="tt-nav-item"
                    onClick={() => setScreen(item.id)}
                    title={item.label}
                    aria-current={active ? "page" : undefined}
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 11,
                      textAlign: "left",
                      padding: narrow ? "9px 0" : "9px 14px",
                      justifyContent: narrow ? "center" : "flex-start",
                      borderRadius: "var(--radius-pill)",
                      fontSize: 14,
                      fontWeight: active ? 600 : 500,
                      letterSpacing: "-0.01em",
                      border: "none",
                      whiteSpace: "nowrap",
                    }}
                  >
                    <Icon name={item.icon} size={19} />
                    {!narrow && item.label}
                  </button>
                );
              })}
            </div>
          ))}
        </div>
        {/* Footer status. This used to read "Ready" whenever dictation was
            idle, which is a claim about the whole app and was true only when a
            model happened to be both selected and present. It now distinguishes
            the three states a user can act on: a model is needed, one is
            loading, or dictation is genuinely ready. */}
        <div
          role="status"
          aria-live="polite"
          style={{
            padding: narrow ? "8px 0" : "12px 14px 4px",
            marginTop: narrow ? 8 : 12,
            borderTop: narrow ? "none" : "1px solid var(--border-subtle)",
            fontSize: 12.5,
            fontWeight: 500,
            textAlign: narrow ? "center" : "left",
            color: navStatus.color,
            overflow: "hidden",
            textOverflow: "ellipsis",
            display: "flex",
            alignItems: "center",
            gap: 7,
            flex: "0 0 auto",
            justifyContent: narrow ? "center" : "flex-start",
          }}
          title={navStatus.title}
        >
          <span
            aria-hidden
            style={{
              width: 6,
              height: 6,
              borderRadius: 999,
              flex: "0 0 auto",
              background: "currentColor",
              boxShadow: "0 0 0 3px color-mix(in srgb, currentColor 14%, transparent)",
            }}
          />
          {!narrow && navStatus.label}
        </div>
        {/* The build in use, bottom-left. Release notes and bug reports are
            unanswerable without it, and the Settings footer is two screens
            away. Same `getVersion` the updater reads, so it is the real
            bundle version, not one compiled into the webview. */}
        {appVersion && (
          <div
            data-app-version
            title={`Teletype ${appVersion}`}
            style={{
              padding: narrow ? "2px 0 0" : "2px 14px 0",
              marginTop: 2,
              fontSize: 11,
              fontVariantNumeric: "tabular-nums",
              color: "var(--text-tertiary)",
              textAlign: narrow ? "center" : "left",
              overflow: "hidden",
              whiteSpace: "nowrap",
              textOverflow: "ellipsis",
              userSelect: "text",
              flex: "0 0 auto",
            }}
          >
            {narrow ? appVersion.replace(/^v/, "") : `v${appVersion.replace(/^v/, "")}`}
          </div>
        )}
      </nav>
        <main style={{ flex: 1, overflow: "auto", padding: narrow ? 16 : 36 }}>
          <div style={{ width: "100%", maxWidth: 1200, margin: "0 auto" }}>
          {/* A standing notice from the backend (see settings.pendingNotice).
              Dismissing it clears the banner; the command that clears it on the
              backend is allowed to fail without trapping the user here. */}
          {pendingNotice && (
            <div
              role="status"
              style={{
                display: "flex",
                alignItems: "flex-start",
                gap: 12,
                marginBottom: 18,
                padding: "12px 16px",
                borderRadius: "var(--radius)",
                background: "var(--warning-soft)",
                border: "1px solid color-mix(in srgb, var(--warning) 30%, transparent)",
                fontSize: 13,
                lineHeight: 1.5,
              }}
            >
              <span style={{ color: "var(--warning)", display: "grid", placeItems: "center", flex: "0 0 auto" }}>
                <Icon name="alert" size={16} />
              </span>
              <span style={{ flex: 1, minWidth: 0 }}>{pendingNotice}</span>
              <button
                onClick={dismissNotice}
                style={{
                  flex: "0 0 auto",
                  padding: "4px 10px",
                  fontSize: 12,
                  fontWeight: 600,
                  color: "var(--text)",
                  background: "transparent",
                  border: "1px solid var(--border)",
                  borderRadius: "var(--radius-sm)",
                  cursor: "pointer",
                }}
              >
                Dismiss
              </button>
            </div>
          )}
          {/* One-time crash-recovery notice (see settings.crashNotice).
              The Details button opens the crash folder; Dismiss clears the
              banner for this session. The report file was already consumed
              by the backend at startup, so the notice appears once. */}
          {crashNotice && (
            <CrashNotice
              message={crashNotice}
              onDismiss={() => setCrashNotice(null)}
            />
          )}
          {/* All screens stay mounted; visibility toggles via display. This
              preserves component state (fetched data, scroll position, form
              inputs) across tab switches — no re-fetch, no flash. */}
          <div style={{ display: screen === "home" ? "block" : "none" }}>
            <HomeScreen onNavigate={goTo} active={screen === "home"} />
          </div>
          <div style={{ display: screen === "dictation" ? "block" : "none" }}>
            <DictationScreen active={screen === "dictation"} />
          </div>
          <div style={{ display: screen === "insights" ? "block" : "none" }}>
            <InsightsScreen onNavigate={goTo} active={screen === "insights"} />
          </div>
          <div style={{ display: screen === "transforms" ? "block" : "none" }}>
            <TransformsScreen
              onNavigate={goTo}
              active={screen === "transforms"}
              tab={polishTab}
              onTabChange={setPolishTab}
            />
          </div>
          <div style={{ display: screen === "dictionary" ? "block" : "none" }}>
            <DictionaryScreen active={screen === "dictionary"} />
          </div>
          <div style={{ display: screen === "command-mode" ? "block" : "none" }}>
            <CommandModeScreen />
          </div>
          <div style={{ display: screen === "notetaker" ? "block" : "none" }}>
            <NotetakerScreen active={screen === "notetaker"} />
          </div>
          <div style={{ display: screen === "autotext" ? "block" : "none" }}>
            <AutoTextScreen active={screen === "autotext"} />
          </div>
          <div style={{ display: screen === "models" ? "block" : "none" }}>
            <ModelsScreen active={screen === "models"} />
          </div>
          <div style={{ display: screen === "pro" ? "block" : "none" }}>
            <ProScreen />
          </div>
          <div style={{ display: screen === "settings" ? "block" : "none" }}>
            <SettingsScreen active={screen === "settings"} focusShortcuts={focusShortcuts} tab={settingsTab} />
          </div>
          <div style={{ display: screen === "developer" ? "block" : "none" }}>
            <DeveloperScreen active={screen === "developer"} />
          </div>
          </div>
        </main>
    </div>
  );
}
