import React, { useEffect, useState } from "react";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { LucideIcon } from "lucide-react";
import { FileIcon, ListIcon, FolderIcon, HelpCircleIcon, ChevronDownIcon } from "lucide-react";
import { getErrorMessage } from "@/lib/errors";
import { useComboStore } from "@/stores/comboStore";
import { MENU_CONTENT, MENU_ITEM, MENU_SEPARATOR } from "./menuStyles";
import { Modal } from "./Modal";

interface MenuBarProps {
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

interface MenuProps {
  label: string;
  icon: LucideIcon;
  testId: string;
  children: React.ReactNode;
}

function Menu({ label, icon: Icon, testId, children }: MenuProps) {
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <button
          className="flex items-center gap-1 rounded px-2 py-1 text-sm hover:bg-gray-200 dark:hover:bg-gray-700"
          data-testid={testId}
        >
          <Icon size={14} aria-hidden="true" />
          {label}
          <ChevronDownIcon size={12} aria-hidden="true" />
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content className={MENU_CONTENT} sideOffset={2}>
          {children}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

function MenuItem({ onSelect, children }: { onSelect?: () => void; children: React.ReactNode }) {
  return (
    <DropdownMenu.Item className={MENU_ITEM} onSelect={() => onSelect?.()}>
      {children}
    </DropdownMenu.Item>
  );
}

const Separator = () => <DropdownMenu.Separator className={MENU_SEPARATOR} />;

/**
 * Menu bar component with File, Combos, Groups, and Help menus.
 * Uses Radix UI DropdownMenu for accessible menu implementation.
 */
export const MenuBar: React.FC<MenuBarProps> = ({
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
  const [aboutOpen, setAboutOpen] = useState(false);
  const [appVersion, setAppVersion] = useState("");
  const setActionError = useComboStore((state) => state.setActionError);

  useEffect(() => {
    let mounted = true;
    // Rejects when the frontend runs outside Tauri (plain browser, tests).
    getVersion()
      .catch(() => "unknown")
      .then((version) => {
        if (mounted) setAppVersion(version);
      });
    return () => {
      mounted = false;
    };
  }, []);

  const handleExit = async () => {
    try {
      await getCurrentWindow().close();
    } catch (error) {
      setActionError(getErrorMessage(error));
    }
  };

  return (
    <nav
      className="flex h-8 items-center gap-1 border-b border-gray-200 dark:border-gray-700 bg-gray-100 dark:bg-gray-800 text-gray-900 dark:text-gray-100 px-2"
      aria-label="Main menu"
    >
      <Menu label="File" icon={FileIcon} testId="file-menu-trigger">
        <MenuItem onSelect={onNewCombo}>New Combo</MenuItem>
        <MenuItem onSelect={onNewGroup}>New Group</MenuItem>
        <Separator />
        <MenuItem onSelect={onOpenImport}>Import...</MenuItem>
        <MenuItem onSelect={onOpenExport}>Export...</MenuItem>
        <MenuItem onSelect={onOpenBackups}>Backups...</MenuItem>
        <Separator />
        <MenuItem onSelect={onOpenPreferences}>
          Preferences
          <span className="ml-auto pl-4 text-xs text-gray-400"> Ctrl+,</span>
        </MenuItem>
        <Separator />
        <MenuItem onSelect={handleExit}>Exit</MenuItem>
      </Menu>

      <Menu label="Combos" icon={ListIcon} testId="combos-menu-trigger">
        <MenuItem onSelect={onEnableAll}>Enable All</MenuItem>
        <MenuItem onSelect={onDisableAll}>Disable All</MenuItem>
      </Menu>

      <Menu label="Groups" icon={FolderIcon} testId="groups-menu-trigger">
        <MenuItem onSelect={onNewGroup}>New Group</MenuItem>
      </Menu>

      <Menu label="Help" icon={HelpCircleIcon} testId="help-menu-trigger">
        <MenuItem onSelect={() => setAboutOpen(true)}>About</MenuItem>
        <MenuItem onSelect={onCheckForUpdates}>Check for Updates</MenuItem>
      </Menu>

      <Modal
        open={aboutOpen}
        onClose={() => setAboutOpen(false)}
        title="MuttonText"
        description="About this app"
        className="w-80"
      >
        <div className="p-6 text-center text-sm">
          <p className="mb-3 text-gray-600 dark:text-gray-400">
            A fast, cross-platform text expansion tool
          </p>
          <p className="text-gray-500 dark:text-gray-400">Version: {appVersion || "loading…"}</p>
        </div>
      </Modal>
    </nav>
  );
};
