import { defineConfig } from "vite";
import type { Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

/** Tauri dev 固定连这个端口（src-tauri/tauri.conf.json 的 devUrl） */
const DEV_PORT = 1420;

/**
 * CSP 只写在 index.html 一个地方。开发时 React 热更新要注入一段 inline script，
 * 所以只在 dev server 下给 script-src 加 'unsafe-inline'；打包出来的版本照样严格。
 */
function devCsp(): Plugin {
  return {
    name: "mylibrary-dev-csp",
    apply: "serve",
    transformIndexHtml(html) {
      return html.replace("script-src 'self'", "script-src 'self' 'unsafe-inline'");
    },
  };
}

export default defineConfig({
  plugins: [react(), tailwindcss(), devCsp()],
  // Tauri（Rust 编译）的输出也在同一个终端里，不要被 Vite 清屏
  clearScreen: false,
  server: { port: DEV_PORT, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true },
});
