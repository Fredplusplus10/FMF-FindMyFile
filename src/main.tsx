import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import "./styles.css";

// Synthetic backend for UI review (`npm run demo`); removed from production builds.
if (import.meta.env.MODE === "demo") await import("./dev/demo");

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
