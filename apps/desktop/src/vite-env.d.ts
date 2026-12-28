/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_VOLTIP_FORK_BASE_TAG?: string;
  readonly VITE_VOLTIP_FORK_UPSTREAM_COUNT?: string;
  readonly VITE_VOLTIP_FORK_UPSTREAM_SHA8?: string;
  readonly VITE_VOLTIP_FORK_BUILD_SHA8?: string;
}
