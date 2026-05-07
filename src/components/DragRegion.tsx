import { ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

const isMac = navigator.platform.includes("Mac");

interface DragRegionProps {
  className?: string;
  children?: ReactNode;
}

export default function DragRegion({ className, children }: DragRegionProps) {
  if (isMac) {
    return (
      <div
        className={className}
        onMouseDown={(e) => {
          // Only start dragging when NOT clicking interactive children (button, input, etc.)
          const target = e.target as HTMLElement;
          if (!target.closest("button, input, select, textarea")) {
            getCurrentWindow().startDragging();
          }
        }}
      >
        {children}
      </div>
    );
  }

  return (
    <div className={className} data-tauri-drag-region>
      {children}
    </div>
  );
}
