import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
export default defineConfig({
  plugins: [react(), tailwindcss()],
  base: "./",
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    fs: { allow: [".", "./node_modules", "../../node_modules"] },
    watch: {
      ignored: ["**/src-tauri/**", "**/.test-data/**", "**/.downloads/**"],
    },
  },
  build: {
    target: "es2022",
    rollupOptions: {
      output: {
        manualChunks: {
          globe: ["three"],
          react: ["react", "react-dom", "framer-motion"],
        },
      },
    },
  },
});
