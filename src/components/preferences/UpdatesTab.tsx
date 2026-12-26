import React, { useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import type { Preferences, VersionInfo } from "@/lib/types";
import * as api from "@/lib/tauri";
import { getErrorMessage } from "@/lib/errors";
import { gitHubReleaseSchema } from "@/lib/schemas";
import { isMacOS } from "@/lib/utils";
import { CheckboxField } from "./CheckboxField";
import type { z } from "zod";

interface UpdatesTabProps {
  preferences: Preferences;
  onChange: (prefs: Preferences) => void;
}

type ReleaseAsset = z.infer<typeof gitHubReleaseSchema>["assets"][number];

/** Only the first lines are shown; the rest is on the page of the release */
const MAX_NOTES_LENGTH = 2_000;

function getPlatformAsset(assets: ReleaseAsset[]): ReleaseAsset | undefined {
  const ua = navigator.userAgent.toLowerCase();
  if (isMacOS()) return assets.find((a) => a.name.endsWith(".dmg"));
  if (ua.includes("win"))
    return assets.find((a) => a.name.endsWith(".exe") || a.name.endsWith(".msi"));
  // Linux: prefer AppImage, then deb
  return (
    assets.find((a) => a.name.endsWith(".AppImage")) || assets.find((a) => a.name.endsWith(".deb"))
  );
}

export const UpdatesTab: React.FC<UpdatesTabProps> = ({ preferences, onChange }) => {
  const [checking, setChecking] = useState(false);
  const [updateAvailable, setUpdateAvailable] = useState<VersionInfo | null>(null);
  const [releaseUrl, setReleaseUrl] = useState<string>("");
  const [downloadUrl, setDownloadUrl] = useState<string>("");
  const [message, setMessage] = useState<string | null>(null);
  /** A new version that the user does not want to hear about */
  const [skipped, setSkipped] = useState<VersionInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [currentVersion, setCurrentVersion] = useState<string>("");

  const update = (partial: Partial<Preferences>) => {
    onChange({ ...preferences, ...partial });
  };

  React.useEffect(() => {
    getVersion()
      .then(setCurrentVersion)
      .catch(() => setCurrentVersion("unknown"));
  }, []);

  const handleCheckUpdates = async () => {
    setChecking(true);
    setMessage(null);
    setSkipped(null);
    setError(null);
    setUpdateAvailable(null);
    try {
      const response = await fetch(
        "https://api.github.com/repos/Muminur/MuttonText/releases/latest",
        { headers: { Accept: "application/vnd.github+json" } },
      );
      if (!response.ok) throw new Error(`GitHub API returned ${response.status}`);

      const answer = gitHubReleaseSchema.safeParse(await response.json());
      if (!answer.success) throw new Error("GitHub sent an unexpected answer");
      const release = answer.data;
      const version = release.tag_name.replace(/^v/, "");

      const versionInfo: VersionInfo = {
        version,
        releaseUrl: release.html_url,
        releaseNotes: (release.body ?? "").slice(0, MAX_NOTES_LENGTH),
        publishedAt: release.published_at,
      };

      setReleaseUrl(release.html_url);
      const asset = getPlatformAsset(release.assets);
      setDownloadUrl(asset?.browser_download_url || release.html_url);

      const status = await api.checkForUpdates(versionInfo);
      if (status === "available") {
        setUpdateAvailable(versionInfo);
      } else if (status === "skipped") {
        setSkipped(versionInfo);
      } else {
        setMessage("You are running the latest version.");
      }
    } catch (error) {
      setError(`Update check failed: ${getErrorMessage(error)}`);
    } finally {
      setChecking(false);
    }
  };

  const handleOpen = async (url: string) => {
    setError(null);
    try {
      await api.openReleaseUrl(url);
    } catch (error) {
      setError(`${url} could not be opened: ${getErrorMessage(error)}`);
    }
  };

  const handleSkip = async () => {
    if (!updateAvailable) return;
    setError(null);
    try {
      await api.skipUpdateVersion(updateAvailable.version);
      setSkipped(updateAvailable);
      setUpdateAvailable(null);
    } catch (error) {
      setError(getErrorMessage(error));
    }
  };

  const handleShowSkipped = () => {
    setUpdateAvailable(skipped);
    setSkipped(null);
  };

  return (
    <div className="space-y-6">
      <h3 className="text-lg font-medium text-gray-900 dark:text-gray-100">Updates</h3>

      <div className="space-y-4">
        <CheckboxField
          label="Automatically check for updates"
          description="Check for new versions when the app starts."
          checked={preferences.autoCheckUpdates}
          onChange={(autoCheckUpdates) => update({ autoCheckUpdates })}
          unavailable
        />

        <div>
          <button
            onClick={handleCheckUpdates}
            disabled={checking}
            className="rounded bg-blue-600 px-4 py-2 text-sm text-white hover:bg-blue-700 disabled:opacity-50"
          >
            {checking ? "Checking…" : "Check for Updates"}
          </button>
        </div>

        {message && (
          <p role="status" className="text-sm text-gray-600 dark:text-gray-400">
            {message}
          </p>
        )}

        {skipped && (
          <div className="flex items-center gap-3 text-sm text-gray-600 dark:text-gray-400">
            <p role="status">You skipped version {skipped.version}.</p>
            <button
              onClick={handleShowSkipped}
              className="text-blue-600 underline hover:text-blue-700 dark:text-blue-400"
            >
              Show it anyway
            </button>
          </div>
        )}

        {error && (
          <p role="alert" className="break-words text-sm text-red-500">
            {error}
          </p>
        )}

        {updateAvailable && (
          <div className="rounded border border-blue-200 dark:border-blue-700 bg-blue-50 dark:bg-blue-900/30 p-4 space-y-3">
            <div>
              <p className="text-sm font-semibold text-blue-800 dark:text-blue-300">
                Version {updateAvailable.version} is available
              </p>
              {updateAvailable.releaseNotes && (
                <p className="mt-1 text-xs text-blue-700 dark:text-blue-400 whitespace-pre-line break-words line-clamp-4">
                  {updateAvailable.releaseNotes}
                </p>
              )}
            </div>
            <div className="flex flex-wrap gap-2">
              <button
                onClick={() => handleOpen(downloadUrl)}
                className="rounded bg-blue-600 px-3 py-1.5 text-sm text-white hover:bg-blue-700"
              >
                Download Update
              </button>
              <button
                onClick={() => handleOpen(releaseUrl)}
                className="rounded border border-blue-300 dark:border-blue-600 px-3 py-1.5 text-sm text-blue-700 dark:text-blue-300 hover:bg-blue-50 dark:hover:bg-blue-900/50"
              >
                View Release Notes
              </button>
              <button
                onClick={handleSkip}
                className="rounded border border-gray-300 dark:border-gray-600 px-3 py-1.5 text-sm text-gray-600 dark:text-gray-400 hover:bg-gray-50 dark:hover:bg-gray-800"
              >
                Skip This Version
              </button>
            </div>
          </div>
        )}

        <div className="rounded border border-gray-200 dark:border-gray-600 bg-gray-50 dark:bg-gray-900 p-3">
          <p className="text-xs text-gray-500 dark:text-gray-400">
            Current version: {currentVersion || "loading…"}
          </p>
        </div>
      </div>
    </div>
  );
};
