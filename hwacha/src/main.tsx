import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import "./monacoSetup.ts";
import "./echartsSetup.ts";

import App from "@/app/App.tsx";
import { installHoverNames } from "@/nitro/hoverNames";

installHoverNames();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
