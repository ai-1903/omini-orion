import React from "react";
import ReactDOM from "react-dom/client";
import { FluentProvider, webLightTheme } from "@fluentui/react-components";
const App = React.lazy(() => import("./App"));

document.documentElement.lang = "zh-CN";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <FluentProvider theme={webLightTheme} style={{ minHeight: "100vh" }}>
      <React.Suspense fallback={null}>
        <App />
      </React.Suspense>
    </FluentProvider>
  </React.StrictMode>,
);
