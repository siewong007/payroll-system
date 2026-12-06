/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_DISABLE_WASM_DOMAINS?: string;
  readonly VITE_API_URL?: string;
  readonly VITE_TURNSTILE_SITE_KEY?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

declare const __APP_VERSION__: string;
declare const __APP_REVISION__: string;
declare const __APP_BUILD_ID__: string;
declare const __APP_BUILT_AT__: string;
