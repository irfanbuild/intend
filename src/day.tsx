import React from "react";
import ReactDOM from "react-dom/client";
import { Day } from "./windows/Day";
import "./theme.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Day />
  </React.StrictMode>,
);
