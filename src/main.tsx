import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import ErrorBoundary from "./shared/components/ErrorBoundary";
import "./styles/global.css";
import "./styles/components.css";

// 贴纸窗口与主窗互斥，按需懒加载独立 chunk，避免主窗首屏加载贴纸页代码。
const StickerPage = React.lazy(() => import("./features/sticker/StickerPage"));
const PreviewPage = React.lazy(() => import("./features/preview/PreviewPage"));

const isSticker = /^#sticker\/\d+/.test(window.location.hash);
const isPreview = /^#preview/.test(window.location.hash);

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <ErrorBoundary>
      {isSticker ? (
        <React.Suspense fallback={null}>
          <StickerPage />
        </React.Suspense>
      ) : isPreview ? (
        <React.Suspense fallback={null}>
          <PreviewPage />
        </React.Suspense>
      ) : (
        <App />
      )}
    </ErrorBoundary>
  </React.StrictMode>
);
