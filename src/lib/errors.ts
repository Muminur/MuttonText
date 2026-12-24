const UNKNOWN_ERROR = "An unknown error occurred";

/**
 * Get a text to show for anything that can be thrown.
 *
 * Backend commands reject with a plain `{ code, message }` object, or with a
 * string if an argument could not be parsed, and not with an `Error`.
 */
export function getErrorMessage(error: unknown): string {
  const message =
    typeof error === "object" && error !== null && "message" in error ? error.message : error;
  return typeof message === "string" && message !== "" ? message : UNKNOWN_ERROR;
}
