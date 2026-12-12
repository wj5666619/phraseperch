import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const host = process.env.TAURI_DEV_HOST;

// https://vitejs.dev/config/
export default defineConfig({
  base: "./",
  plugins: [react()],
  // Tauri 期望窗口在加载前端时不被 Vite 清空屏幕
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13",
    minify: !process.env.TAURI_ENV_DEBUG ? "esbuild" : false,
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
    chunkSizeWarningLimit: 600,
    rollupOptions: {
      output: {
        // 拆分大依赖为独立 vendor chunk，减小主包体积并利于缓存复用
        manualChunks(id) {
          if (!id.includes("node_modules")) return undefined;
          if (id.includes("react-dom") || id.includes("/react/") || id.includes("react/jsx-runtime")) {
            return "vendor-react";
          }
          if (id.includes("react-virtuoso")) return "vendor-virtuoso";
          if (id.includes("lucide-react")) return "vendor-icons";
          if (id.includes("qrcode.react")) return "vendor-qrcode";
          if (id.includes("@tauri-apps")) return "vendor-tauri";
          return undefined;
        },
      },
    },
  },
});
