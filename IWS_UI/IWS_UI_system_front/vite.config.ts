import { defineConfig, loadEnv } from "vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), "");
  const apiTarget = env.VITE_API_PROXY_TARGET || "http://127.0.0.1:8787";

  return {
    plugins: [react()],
    cacheDir: "../runtime/vite",
    build: {
      outDir: "../runtime/browser",
      emptyOutDir: true,
    },
    server: {
      fs: {
        allow: [
          ".",
          fileURLToPath(new URL("../../IWS_Aresenal/OCR_module_arsenal/OCR_module_representations", import.meta.url)),
          fileURLToPath(new URL("../../IWS_Aresenal/cyber_security/cyber_security_representations", import.meta.url)),
          fileURLToPath(new URL("../../IWS_Aresenal/recursive_improvement/_representations", import.meta.url)),
          fileURLToPath(new URL("../../IWS_Aresenal/medical_image/_representations", import.meta.url)),
          fileURLToPath(new URL("../../IWS_Aresenal/multi_agent_constract/multi_agent_construct_representations", import.meta.url)),
          fileURLToPath(new URL("../../IWS_Aresenal/knowledge_graph/_representations", import.meta.url)),
          fileURLToPath(new URL("../../IWS_Aresenal/SI_construct/_representations", import.meta.url)),
        ],
      },
      host: "127.0.0.1",
      port: 5173,
      strictPort: true,
      allowedHosts: ["127.0.0.1", "localhost"],
      proxy: {
        "/api": {
          target: apiTarget,
          changeOrigin: true,
        },
      },
    },
    preview: {
      host: "127.0.0.1",
      port: 4173,
      strictPort: true,
    },
  };
});