import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Suspense, lazy, useEffect, type ReactNode } from "react";
import type { AppSettings } from "./types/models";
import type { SettingsTab } from "./components/BrandArtwork";
import { syncThemeAndAccent } from "./utils/accent";

const BatchWindow = lazy(() =>
  import("./components/BatchWindow").then((m) => ({ default: m.BatchWindow })),
);
const ProgressIslandWindow = lazy(() =>
  import("./components/ProgressIsland").then((m) => ({
    default: m.ProgressIslandWindow,
  })),
);
const SettingsWindow = lazy(() =>
  import("./components/SettingsWindow").then((m) => ({
    default: m.SettingsWindow,
  })),
);
const WheelOverlayWindow = lazy(() =>
  import("./components/WheelOverlayWindow").then((m) => ({
    default: m.WheelOverlayWindow,
  })),
);
const ToolRoot = lazy(() =>
  import("./components/tools/ToolRoot").then((m) => ({ default: m.ToolRoot })),
);

function resolveSettingsTab(raw: string | null): SettingsTab {
  if (raw === "appearance" || raw === "conversion" || raw === "about") return raw;
  return "general";
}

export function App() {
  const params = new URLSearchParams(window.location.search);
  const windowKind = params.get("window") ?? "settings";
  const tab = resolveSettingsTab(params.get("tab"));
  const sessionId = params.get("session") ?? "";

  useEffect(() => {
    const isOverlay = windowKind === "wheel" || windowKind === "island";
    document.body.classList.toggle("ot-transparent", isOverlay);
    document.body.classList.toggle("ot-window", !isOverlay);
  }, [windowKind]);

  useEffect(() => {
    invoke<AppSettings>("get_settings")
      .then((s) => void syncThemeAndAccent(s))
      .catch(() => {});

    const unlisten = listen<AppSettings>("settings:updated", (e) => {
      void syncThemeAndAccent(e.payload);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  let content: ReactNode;
  switch (windowKind) {
    case "wheel":
      content = <WheelOverlayWindow />;
      break;
    case "island":
      content = <ProgressIslandWindow />;
      break;
    case "batch":
      content = <BatchWindow />;
      break;
    case "tool":
      content = <ToolRoot sessionId={sessionId} />;
      break;
    default:
      content = <SettingsWindow initialTab={tab} />;
      break;
  }

  return <Suspense fallback={null}>{content}</Suspense>;
}

export default App;
