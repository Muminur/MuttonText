import { useEffect } from "react";

const isTextField = (target: EventTarget | null) =>
  target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;

/**
 * Ignores files and links that are dropped where nothing takes them. The webview
 * would open them in place of the app. Links and text can be dropped into a field.
 */
export function useDropGuard() {
  useEffect(() => {
    const handleDrag = (event: DragEvent) => {
      const { dataTransfer } = event;
      if (event.defaultPrevented || !dataTransfer) return;
      const types = [...dataTransfer.types];
      const isLink = types.includes("text/uri-list") && !isTextField(event.target);
      if (!types.includes("Files") && !isLink) return;
      event.preventDefault();
      dataTransfer.dropEffect = "none";
    };
    // On the window, so that a drop zone gets the event first.
    window.addEventListener("dragover", handleDrag);
    window.addEventListener("drop", handleDrag);
    return () => {
      window.removeEventListener("dragover", handleDrag);
      window.removeEventListener("drop", handleDrag);
    };
  }, []);
}
