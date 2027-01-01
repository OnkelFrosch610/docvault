import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { SorterDropzone } from "./components/SorterDropzone";
import "./styles.css";

const isSorterMode =
  new URLSearchParams(window.location.search).get("mode") === "sorter";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{isSorterMode ? <SorterDropzone /> : <App />}</React.StrictMode>,
);
