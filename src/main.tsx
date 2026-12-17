import React from "react";
import ReactDOM from "react-dom/client";
import { HashRouter } from "react-router-dom";
import App from "./App";
import { initStore } from "./store";
import "./index.css";

const render = () => ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <HashRouter>
      <App />
    </HashRouter>
  </React.StrictMode>,
);

// Subscribe before the HUD requests its snapshot to avoid losing early events.
// The isolated camera view only has access to its frame command.
if (window.location.hash === "#/webcam-preview") render();
else void initStore().catch(console.error).then(render);
