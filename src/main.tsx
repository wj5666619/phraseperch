import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import StickerPage from "./features/sticker/StickerPage";
import "./styles/global.css";
import "./styles/components.css";

const isSticker = /^#sticker\/\d+/.test(window.location.hash);

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>{isSticker ? <StickerPage /> : <App />}</React.StrictMode>
);
