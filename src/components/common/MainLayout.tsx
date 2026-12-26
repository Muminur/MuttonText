import React from "react";
import { MenuBar } from "./MenuBar";
import { Sidebar } from "../group/Sidebar";

interface MainLayoutProps {
  children: React.ReactNode;
  onOpenPreferences?: () => void;
  onOpenImport?: () => void;
  onOpenExport?: () => void;
  onOpenBackups?: () => void;
  onNewCombo?: () => void;
  onNewGroup?: () => void;
  onEnableAll?: () => void;
  onDisableAll?: () => void;
  onCheckForUpdates?: () => void;
}

const SIDEBAR_MIN_WIDTH = 180;
const SIDEBAR_MAX_WIDTH = 400;
const SIDEBAR_DEFAULT_WIDTH = 250;
const SIDEBAR_WIDTH_KEY = "muttontext-sidebar-width";

/**
 * Main application layout shell with menu bar, sidebar, and content area.
 * Uses CSS Grid for layout: menu bar at top, sidebar on left, content on right.
 * Sidebar is resizable with min/max width constraints and persists size in localStorage.
 */
export const MainLayout: React.FC<MainLayoutProps> = ({
  children,
  onOpenPreferences,
  onOpenImport,
  onOpenExport,
  onOpenBackups,
  onNewCombo,
  onNewGroup,
  onEnableAll,
  onDisableAll,
  onCheckForUpdates,
}) => {
  const [sidebarWidth, setSidebarWidth] = React.useState(() => {
    const saved = localStorage.getItem(SIDEBAR_WIDTH_KEY);
    if (saved) {
      const parsed = parseInt(saved, 10);
      return isNaN(parsed)
        ? SIDEBAR_DEFAULT_WIDTH
        : Math.max(SIDEBAR_MIN_WIDTH, Math.min(SIDEBAR_MAX_WIDTH, parsed));
    }
    return SIDEBAR_DEFAULT_WIDTH;
  });

  const [isResizing, setIsResizing] = React.useState(false);

  const handleMouseDown = (event: React.MouseEvent) => {
    event.preventDefault(); // Otherwise, moving the mouse selects text.
    setIsResizing(true);
  };

  React.useEffect(() => {
    if (!isResizing) return;

    const handleMouseMove = (e: MouseEvent) => {
      const newWidth = Math.max(SIDEBAR_MIN_WIDTH, Math.min(SIDEBAR_MAX_WIDTH, e.clientX));
      setSidebarWidth(newWidth);
    };

    const handleMouseUp = () => {
      setIsResizing(false);
      setSidebarWidth((current) => {
        localStorage.setItem(SIDEBAR_WIDTH_KEY, current.toString());
        return current;
      });
    };

    document.addEventListener("mousemove", handleMouseMove);
    document.addEventListener("mouseup", handleMouseUp);

    return () => {
      document.removeEventListener("mousemove", handleMouseMove);
      document.removeEventListener("mouseup", handleMouseUp);
    };
  }, [isResizing]);

  return (
    <div className="flex h-screen flex-col bg-white dark:bg-gray-900 text-gray-900 dark:text-gray-100">
      <MenuBar
        onOpenPreferences={onOpenPreferences}
        onOpenImport={onOpenImport}
        onOpenExport={onOpenExport}
        onOpenBackups={onOpenBackups}
        onNewCombo={onNewCombo}
        onNewGroup={onNewGroup}
        onEnableAll={onEnableAll}
        onDisableAll={onDisableAll}
        onCheckForUpdates={onCheckForUpdates}
      />

      {/* Main content area with resizable sidebar */}
      <div className="flex flex-1 overflow-hidden">
        {/* Sidebar with the chosen width, unless this leaves too little for the list */}
        <div
          style={{ width: `${sidebarWidth}px` }}
          className="relative max-w-[40%] border-r border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-800"
          data-testid="sidebar-slot"
        >
          <Sidebar />

          {/* Resize handle */}
          <div
            className="absolute right-0 top-0 h-full w-1 cursor-col-resize hover:bg-blue-500"
            onMouseDown={handleMouseDown}
            data-testid="sidebar-resize-handle"
          />
        </div>

        {/* Content area */}
        <div className="flex min-w-0 flex-1 flex-col overflow-auto" data-testid="content-slot">
          {children}
        </div>
      </div>
    </div>
  );
};
