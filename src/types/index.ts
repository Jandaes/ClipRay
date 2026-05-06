export interface LANPeer {
  id: string;
  name: string;
  ip: string;
  port: number;
  connected: boolean;
}

export interface SyncConfig {
  enabled: boolean;
  webdav: WebDAVConfig;
  lan_enabled: boolean;
  device_name: string;
  encryption_password: string;
}

export interface WebDAVConfig {
  url: string;
  username: string;
  password: string;
  sync_dir: string;
}

export interface Clip {
  id: string;
  content: string;
  content_hash: string;
  clip_type: "text" | "code" | "link" | "file" | "image";
  language: string | null;
  source_app: string | null;
  is_pinned: boolean;
  created_at: string;
  updated_at: string;
}

export interface Snippet {
  id: string;
  name: string;
  content: string;
  language: string | null;
  tags: string | null;
  created_at: string;
  updated_at: string;
}
