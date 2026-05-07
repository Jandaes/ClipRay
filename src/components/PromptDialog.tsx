import { useState, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";

interface PromptDialogProps {
  message: string;
  placeholder?: string;
  onResult: (value: string | null) => void;
}

export default function PromptDialog({ message, placeholder, onResult }: PromptDialogProps) {
  const [value, setValue] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);
  const { t } = useTranslation();

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    e.stopPropagation();
    onResult(value || null);
  };

  return (
    <div
      className="fixed inset-0 z-[100] flex items-center justify-center bg-black/30"
      onMouseDown={(e) => { e.stopPropagation(); onResult(null); }}
    >
      <form
        onSubmit={handleSubmit}
        className="bg-popover border border-border rounded-lg shadow-xl p-4 w-64"
        onMouseDown={(e) => e.stopPropagation()}
        onClick={(e) => e.stopPropagation()}
      >
        <p className="text-sm text-foreground mb-2">{message}</p>
        <input
          ref={inputRef}
          type="text"
          className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none mb-3"
          placeholder={placeholder}
          value={value}
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Escape") onResult(null); }}
        />
        <div className="flex gap-2 justify-end">
          <button
            type="button"
            className="text-xs px-2.5 py-1 rounded bg-secondary text-secondary-foreground"
            onClick={() => onResult(null)}
          >
            {t("actions.cancel", "Cancel")}
          </button>
          <button
            type="submit"
            className="text-xs px-2.5 py-1 rounded bg-primary text-primary-foreground"
          >
            {t("actions.ok", "OK")}
          </button>
        </div>
      </form>
    </div>
  );
}
