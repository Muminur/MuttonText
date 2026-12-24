import { useEffect, useState, useCallback } from "react";
import { MainLayout } from "./components/common/MainLayout";
import { ContentArea } from "./components/common/ContentArea";
import { AccessibilityBanner } from "./components/common/AccessibilityBanner";
import { StartupWarnings } from "./components/common/StartupWarnings";
import { ComboList } from "./components/combo/ComboList";
import { PreferencesDialog } from "./components/preferences/PreferencesDialog";
import { ImportDialog, ExportDialog, BackupManager } from "./components/data";
import { usePreferencesStore } from "./stores/preferencesStore";
import { useComboStore } from "./stores/comboStore";
import { useGroupStore } from "./stores/groupStore";
import { useTheme } from "./hooks/useTheme";
import { getErrorMessage } from "./lib/errors";
import { EVENTS } from "./lib/events";
import type { Combo } from "./lib/types";

function App() {
  const [preferencesOpen, setPreferencesOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [backupsOpen, setBackupsOpen] = useState(false);
  const { preferences, loadPreferences } = usePreferencesStore();
  const {
    combos,
    toggleCombo: toggleSingleCombo,
    loadCombos,
    clearSelection,
    setActionError,
  } = useComboStore();
  const { loadGroups, selectGroup } = useGroupStore();
  useTheme(preferences?.theme);

  useEffect(() => {
    loadPreferences();
  }, [loadPreferences]);

  const handleKeyDown = useCallback((e: KeyboardEvent) => {
    if ((e.ctrlKey || e.metaKey) && e.key === ",") {
      e.preventDefault();
      setPreferencesOpen(true);
    }
  }, []);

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

  const toggleEach = useCallback(
    async (selected: Combo[]) => {
      // A combo cannot be enabled if its keyword is in use, e.g. for a copy
      const errors: string[] = [];
      for (const combo of selected) {
        await toggleSingleCombo(combo.id).catch((error) => errors.push(getErrorMessage(error)));
      }
      if (errors.length > 0) {
        const count = errors.length === 1 ? "1 combo" : `${errors.length} combos`;
        setActionError(`${count} could not be changed. ${errors[0]}`);
      }
    },
    [toggleSingleCombo, setActionError],
  );

  const handleEnableAll = useCallback(
    () => toggleEach(combos.filter((c) => !c.enabled)),
    [combos, toggleEach],
  );

  const handleDisableAll = useCallback(
    () => toggleEach(combos.filter((c) => c.enabled)),
    [combos, toggleEach],
  );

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

  const handleCheckForUpdates = useCallback(() => {
    setPreferencesOpen(true);
  }, []);

  return (
    <MainLayout
      onOpenPreferences={() => setPreferencesOpen(true)}
      onOpenImport={() => setImportOpen(true)}
      onOpenExport={() => setExportOpen(true)}
      onOpenBackups={() => setBackupsOpen(true)}
      onNewCombo={handleNewCombo}
      onNewGroup={handleNewGroup}
      onEnableAll={handleEnableAll}
      onDisableAll={handleDisableAll}
      onCheckForUpdates={handleCheckForUpdates}
    >
      <AccessibilityBanner />
      <StartupWarnings />
      <ContentArea>
        <ComboList />
      </ContentArea>

      <PreferencesDialog isOpen={preferencesOpen} onClose={() => setPreferencesOpen(false)} />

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
