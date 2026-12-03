/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_PUBLIC_BASE?: string;
  readonly VITE_TOKEN_KEY?: string;
  readonly VITE_POOL_API_BASE?: string;
  readonly VITE_BRAND_HOST?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
