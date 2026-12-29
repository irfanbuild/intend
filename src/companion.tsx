import React from "react";
import ReactDOM from "react-dom/client";
import { Companion } from "./windows/Companion";
import "./theme.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Companion />
  </React.StrictMode>,
);
