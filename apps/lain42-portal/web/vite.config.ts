import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig(({ mode }) => {
  const isPool = mode === "pool";
  const base = isPool ? "/pool-app/" : "/";

  return {
    base,
    plugins: [react(), tailwindcss()],
    define: {
      "import.meta.env.VITE_PUBLIC_BASE": JSON.stringify(isPool ? "/pool-app" : ""),
      ...(isPool
        ? {
            "import.meta.env.VITE_TOKEN_KEY": JSON.stringify("wb-token"),
            "import.meta.env.VITE_POOL_API_BASE": JSON.stringify("/pool/api/"),
            "import.meta.env.VITE_BRAND_HOST": JSON.stringify("lain42.top"),
          }
        : {}),
    },
    build: {
      outDir: isPool ? "dist-pool" : "dist",
      emptyOutDir: true,
      rollupOptions: {
        output: {
          manualChunks: {
            "react-vendor": ["react", "react-dom"],
            "charts-vendor": ["recharts"],
            "icons-vendor": ["lucide-react"],
          },
        },
      },
    },
    server: {
      port: 5173,
      proxy: {
        "/api": "http://127.0.0.1:8080",
        "/studio": "http://127.0.0.1:8080",
        "/go": "http://127.0.0.1:8080",
        "/relay": "http://127.0.0.1:8080",
      },
    },
  };
});
