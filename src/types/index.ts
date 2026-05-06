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
