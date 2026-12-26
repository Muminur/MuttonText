// SnippetEditor - Textarea with syntax highlighting for variables
import { forwardRef, useCallback, useImperativeHandle, useLayoutEffect, useRef } from "react";

interface SnippetEditorProps {
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  className?: string;
  rows?: number;
  id?: string;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
}

// Regex to match variable syntax: #{...}
const VARIABLE_REGEX = /#{[^}]+}/g;

/**
 * Renders text with highlighted variable syntax
 */
function highlightVariables(text: string): React.ReactNode[] {
  const nodes: React.ReactNode[] = [];
  let lastIndex = 0;

  // Find all variable matches
  const matches = Array.from(text.matchAll(VARIABLE_REGEX));

  matches.forEach((match, i) => {
    const matchIndex = match.index!;

    // Add text before the match
    if (matchIndex > lastIndex) {
      nodes.push(
        <span key={`text-${i}`} className="text-gray-900 dark:text-gray-100">
          {text.substring(lastIndex, matchIndex)}
        </span>,
      );
    }

    // Add the highlighted variable
    nodes.push(
      <span key={`var-${i}`} className="text-blue-600 dark:text-blue-400">
        {match[0]}
      </span>,
    );

    lastIndex = matchIndex + match[0].length;
  });

  // Add remaining text
  if (lastIndex < text.length) {
    nodes.push(
      <span key="text-end" className="text-gray-900 dark:text-gray-100">
        {text.substring(lastIndex)}
      </span>,
    );
  }

  // If no matches, return the text as it is
  if (nodes.length === 0) {
    nodes.push(
      <span key="text-all" className="text-gray-900 dark:text-gray-100">
        {text}
      </span>,
    );
  }

  return nodes;
}

export const SnippetEditor = forwardRef<HTMLTextAreaElement, SnippetEditorProps>(
  ({ value, onChange, placeholder, className = "", rows = 6, id, ...ariaProps }, ref) => {
    const textareaRef = useRef<HTMLTextAreaElement>(null);
    const overlayRef = useRef<HTMLDivElement>(null);
    useImperativeHandle(ref, () => textareaRef.current!);

    const syncScroll = useCallback(() => {
      const textarea = textareaRef.current;
      const overlay = overlayRef.current;
      if (!textarea || !overlay) return;
      overlay.scrollTop = textarea.scrollTop;
      overlay.scrollLeft = textarea.scrollLeft;
    }, []);

    // The overlay may have been too short for the position until now.
    useLayoutEffect(syncScroll, [syncScroll, value]);

    // Everything that decides where a line ends has to be the same for both layers.
    // That includes a scrollbar that is always there, because it takes some width.
    const baseStyles = `font-mono text-sm leading-6 px-3 py-2 border rounded-lg whitespace-pre-wrap break-words overflow-x-hidden overflow-y-scroll ${className}`;

    return (
      <div className="relative">
        {/* Highlighting overlay */}
        <div
          ref={overlayRef}
          data-testid="syntax-overlay"
          className={`${baseStyles} absolute inset-0 pointer-events-none border-transparent`}
          aria-hidden="true"
        >
          {highlightVariables(value)}
          {/* Add trailing newline to match textarea behavior */}
          {value.endsWith("\n") && <span className="text-gray-900 dark:text-gray-100">{"\n"}</span>}
        </div>

        {/* Actual textarea */}
        <textarea
          ref={textareaRef}
          id={id}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onScroll={syncScroll}
          placeholder={placeholder}
          rows={rows}
          className={`${baseStyles} relative block bg-transparent border-gray-300 dark:border-gray-600 focus:outline-none focus:ring-2 focus:ring-blue-500 resize-none w-full caret-gray-900 dark:caret-gray-100`}
          style={{ color: "transparent" }}
          spellCheck={false}
          {...ariaProps}
        />
      </div>
    );
  },
);

SnippetEditor.displayName = "SnippetEditor";
