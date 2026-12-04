import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "@fontsource-variable/archivo/wdth.css";
import "./styles.css";
import { App } from "./App";
import { inTauri } from "./api";
import { Overlay } from "./Overlay";
import { AppProvider } from "./store";

// The in-game overlay is a second window of the same app; in a browser preview, open #overlay.
const overlay = inTauri ? getCurrentWindow().label === "overlay" : location.hash === "#overlay";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {overlay ? (
      <Overlay />
    ) : (
      <AppProvider>
        <App />
      </AppProvider>
    )}
  </StrictMode>,
);
