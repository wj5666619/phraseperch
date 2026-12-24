import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import ErrorBoundary from "./shared/components/ErrorBoundary";
import "./styles/global.css";
import "./styles/components.css";

// 贴纸窗口与主窗互斥，按需懒加载独立 chunk，避免主窗首屏加载贴纸页代码。
const StickerPage = React.lazy(() => import("./features/sticker/StickerPage"));
// 迷你快捷粘贴窗同样单独成 chunk：它只跑得到 30 条结果，不该背上主界面的代码。
const QuickPaste = React.lazy(() => import("./features/quick/QuickPaste"));

const isSticker = /^#sticker\/\d+/.test(window.location.hash);
const isQuick = window.location.hash === "#quick";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <ErrorBoundary>
      {isQuick ? (
        <React.Suspense fallback={null}>
          <QuickPaste />
        </React.Suspense>
      ) : isSticker ? (
        <React.Suspense fallback={null}>
          <StickerPage />
        </React.Suspense>
      ) : (
        <App />
      )}
    </ErrorBoundary>
  </React.StrictMode>
);
