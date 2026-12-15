import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { api } from "./lib/api";
import { applyIdentity, findIdentity } from "./lib/identity";
import "./styles.css";

// Synthetic backend for UI review (`npm run demo`); removed from production builds.
if (import.meta.env.MODE === "demo") await import("./dev/demo");

// The saved identity is applied before the first paint, so no other colours flash first.
const saved = await api.settings().then((s) => s.identity, () => undefined);
const identity = findIdentity(saved);
applyIdentity(identity);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App savedIdentity={identity} />
  </StrictMode>,
);
