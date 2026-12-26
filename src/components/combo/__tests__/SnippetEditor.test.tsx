import { describe, it, expect, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { SnippetEditor } from "../SnippetEditor";

describe("SnippetEditor", () => {
  it("renders non-variable text visibly in the overlay", () => {
    render(<SnippetEditor value="hello world" onChange={vi.fn()} />);
    const overlay = screen.getByTestId("syntax-overlay");
    const spans = overlay.querySelectorAll("span");
    // No span should have text-transparent class
    spans.forEach((span) => {
      expect(span.className).not.toContain("text-transparent");
    });
  });

  it("highlights variable syntax with blue color", () => {
    render(<SnippetEditor value="Hello #{name}!" onChange={vi.fn()} />);
    const overlay = screen.getByTestId("syntax-overlay");
    const blueSpan = overlay.querySelector(".text-blue-600");
    expect(blueSpan).not.toBeNull();
    expect(blueSpan?.textContent).toBe("#{name}");
  });

  it("renders mixed text with visible non-variable and highlighted variable parts", () => {
    render(<SnippetEditor value="Dear #{name}, welcome!" onChange={vi.fn()} />);
    const overlay = screen.getByTestId("syntax-overlay");
    // Non-variable text should be visible (not transparent)
    const allSpans = overlay.querySelectorAll("span");
    const transparentSpans = Array.from(allSpans).filter((s) =>
      s.className.includes("text-transparent"),
    );
    expect(transparentSpans.length).toBe(0);
  });

  // jsdom has no layout; this only guards what makes the text of both layers wrap
  // and scroll in the same way.
  it("keeps the highlighted text exactly behind the text of the field", () => {
    const { rerender } = render(<SnippetEditor value="#{date}" onChange={vi.fn()} />);
    const overlay = screen.getByTestId("syntax-overlay");
    const field = screen.getByRole("textbox");
    // Otherwise the lines are wider in one of them once the other has a scrollbar.
    expect(overlay).toHaveClass("overflow-y-scroll");
    expect(field).toHaveClass("overflow-y-scroll", "block");
    // Bold text can be wider.
    expect(screen.getByText("#{date}", { selector: "span" }).className).not.toMatch(/font-/);

    field.scrollTop = 30;
    fireEvent.scroll(field);
    expect(overlay.scrollTop).toBe(30);
    field.scrollTop = 40;
    rerender(<SnippetEditor value={"#{date}\n"} onChange={vi.fn()} />);
    expect(overlay.scrollTop).toBe(40);
  });
});
