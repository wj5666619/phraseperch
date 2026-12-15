import React from "react";
import ReactDOM from "react-dom/client";
import ErrorBoundary from "./shared/components/ErrorBoundary";
import "./styles/global.css";
import "./styles/components.css";

// 独立面板窗口与主窗互斥，按需懒加载独立 chunk，避免主窗首屏加载面板页代码。
// 主窗 App 同样懒加载：独立窗不再静态求值主窗模块顶层（getCurrentWindow 等副作用）。
const App = React.lazy(() => import("./App"));
const StickerPage = React.lazy(() => import("./features/sticker/StickerPage"));
const PreviewPage = React.lazy(() => import("./features/preview/PreviewPage"));
const SettingsPage = React.lazy(() => import("./features/panels/SettingsPage"));
const EmojiPage = React.lazy(() => import("./features/panels/EmojiPage"));
const TagsPage = React.lazy(() => import("./features/panels/TagsPage"));
const DetailPage = React.lazy(() => import("./features/panels/DetailPage"));
const StickerManagerPage = React.lazy(() => import("./features/panels/StickerManagerPage"));

const isSticker = /^#sticker\/\d+/.test(window.location.hash);
const isPreview = /^#preview/.test(window.location.hash);
const isSettings = /^#settings/.test(window.location.hash);
const isEmoji = /^#emoji/.test(window.location.hash);
const isTags = /^#tags/.test(window.location.hash);
const isDetail = /^#detail\/\d+/.test(window.location.hash);
const isStickerManager = /^#sticker-manager/.test(window.location.hash);

function Lazy({ children }: { children: React.ReactNode }) {
  return <React.Suspense fallback={null}>{children}</React.Suspense>;
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <ErrorBoundary>
      {isSticker ? (
        <Lazy>
          <StickerPage />
        </Lazy>
      ) : isPreview ? (
        <Lazy>
          <PreviewPage />
        </Lazy>
      ) : isSettings ? (
        <Lazy>
          <SettingsPage />
        </Lazy>
      ) : isEmoji ? (
        <Lazy>
          <EmojiPage />
        </Lazy>
      ) : isTags ? (
        <Lazy>
          <TagsPage />
        </Lazy>
      ) : isDetail ? (
        <Lazy>
          <DetailPage />
        </Lazy>
      ) : isStickerManager ? (
        <Lazy>
          <StickerManagerPage />
        </Lazy>
      ) : (
        <Lazy>
          <App />
        </Lazy>
      )}
    </ErrorBoundary>
  </React.StrictMode>
);
