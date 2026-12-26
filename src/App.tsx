import { useEffect, useState, useCallback } from "react";
import { MainLayout } from "./components/common/MainLayout";
import { ContentArea } from "./components/common/ContentArea";
import { AccessibilityBanner } from "./components/common/AccessibilityBanner";
import { StartupWarnings } from "./components/common/StartupWarnings";
import { ConfirmDialog } from "./components/common/ConfirmDialog";
import { ComboList } from "./components/combo/ComboList";
import { PreferencesDialog } from "./components/preferences/PreferencesDialog";
import type { TabId } from "./components/preferences/PreferencesDialog";
import { ImportDialog, ExportDialog, BackupManager } from "./components/data";
import { usePreferencesStore } from "./stores/preferencesStore";
import { useComboStore } from "./stores/comboStore";
import { useGroupStore } from "./stores/groupStore";
import { useDropGuard } from "./hooks/useDropGuard";
import { useTheme } from "./hooks/useTheme";
import { startAction } from "./lib/errors";
import { EVENTS } from "./lib/events";

const isDialogOpen = () => document.querySelector('[role="dialog"], [role="alertdialog"]') !== null;

/** The combos that are switched on, or those that are not */
const getComboIds = (enabled: boolean) =>
  useComboStore
    .getState()
    .combos.filter((combo) => combo.enabled === enabled)
    .map((combo) => combo.id);

function App() {
  const [preferencesOpen, setPreferencesOpen] = useState(false);
  const [preferencesTab, setPreferencesTab] = useState<TabId>("behavior");
  const [importOpen, setImportOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [backupsOpen, setBackupsOpen] = useState(false);
  const [combosToDisable, setCombosToDisable] = useState<string[]>([]);
  // Selectors: the app does not have to render again whenever a combo is selected.
  const theme = usePreferencesStore((state) => state.preferences?.theme);
  const loadPreferences = usePreferencesStore((state) => state.loadPreferences);
  const loadCombos = useComboStore((state) => state.loadCombos);
  const clearSelection = useComboStore((state) => state.clearSelection);
  const setCombosEnabled = useComboStore((state) => state.setCombosEnabled);
  const loadGroups = useGroupStore((state) => state.loadGroups);
  const selectGroup = useGroupStore((state) => state.selectGroup);
  useTheme(theme);
  useDropGuard();

  useEffect(() => {
    loadPreferences();
  }, [loadPreferences]);

  const openPreferences = useCallback((tab: TabId) => {
    setPreferencesTab(tab);
    setPreferencesOpen(true);
  }, []);

  const handleKeyDown = useCallback(
    (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        if (!isDialogOpen()) openPreferences("behavior");
      }
    },
    [openPreferences],
  );

  useEffect(() => {
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [handleKeyDown]);

  const handleNewCombo = useCallback(() => {
    window.dispatchEvent(new CustomEvent(EVENTS.NEW_COMBO));
  }, []);

  const handleNewGroup = useCallback(() => {
    window.dispatchEvent(new CustomEvent(EVENTS.NEW_GROUP));
  }, []);

  const handleEnableAll = useCallback(() => {
    const ids = getComboIds(false);
    if (ids.length > 0) startAction(setCombosEnabled(ids, true));
  }, [setCombosEnabled]);

  const handleDisableAll = useCallback(() => setCombosToDisable(getComboIds(true)), []);

  const reloadLibrary = useCallback(() => {
    loadGroups();
    loadCombos();
  }, [loadGroups, loadCombos]);

  const handleRestored = useCallback(() => {
    // The selected combos and group may no longer exist
    clearSelection();
    selectGroup(null);
    reloadLibrary();
    loadPreferences();
  }, [clearSelection, selectGroup, reloadLibrary, loadPreferences]);

  return (
    <MainLayout
      onOpenPreferences={() => openPreferences("behavior")}
      onOpenImport={() => setImportOpen(true)}
      onOpenExport={() => setExportOpen(true)}
      onOpenBackups={() => setBackupsOpen(true)}
      onNewCombo={handleNewCombo}
      onNewGroup={handleNewGroup}
      onEnableAll={handleEnableAll}
      onDisableAll={handleDisableAll}
      onCheckForUpdates={() => openPreferences("updates")}
    >
      <AccessibilityBanner />
      <StartupWarnings />
      <ContentArea>
        <ComboList />
      </ContentArea>

      <ConfirmDialog
        open={combosToDisable.length > 0}
        title="Disable All Combos"
        description={`This switches off ${
          combosToDisable.length === 1 ? "1 combo" : `${combosToDisable.length} combos`
        }. “Enable All” will also switch on those that are off already.`}
        confirmLabel="Disable All"
        onConfirm={() => startAction(setCombosEnabled(combosToDisable, false))}
        onClose={() => setCombosToDisable([])}
      />

      <PreferencesDialog
        isOpen={preferencesOpen}
        initialTab={preferencesTab}
        onClose={() => setPreferencesOpen(false)}
      />

      <ImportDialog
        isOpen={importOpen}
        onClose={() => setImportOpen(false)}
        onImportComplete={reloadLibrary}
      />

      <ExportDialog isOpen={exportOpen} onClose={() => setExportOpen(false)} />

      <BackupManager
        isOpen={backupsOpen}
        onClose={() => setBackupsOpen(false)}
        onRestored={handleRestored}
      />
    </MainLayout>
  );
}

export default App;
