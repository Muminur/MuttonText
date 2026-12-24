// InsertVariableMenu - Dropdown menu for inserting variables into snippets
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { Plus } from "lucide-react";

interface Variable {
  syntax: string;
  name: string;
  description: string;
}

interface VariableCategory {
  name: string;
  variables: Variable[];
}

interface InsertVariableMenuProps {
  onInsert: (variable: string) => void;
}

// Only variables that `variable_evaluator.rs` evaluates. A test there reads this
// list, so every `syntax` has to be a string that works as it is.
const VARIABLE_CATEGORIES: VariableCategory[] = [
  {
    name: "Date/Time",
    variables: [
      {
        syntax: "#{date}",
        name: "date",
        description: "Current date, e.g. 2026-12-25",
      },
      {
        syntax: "#{time}",
        name: "time",
        description: "Current time, e.g. 14:30:05",
      },
      {
        syntax: "#{dateTime}",
        name: "dateTime",
        description: "Current date and time, e.g. 2026-12-25 14:30:05",
      },
      {
        syntax: "#{dateTime:%d.%m.%Y %H:%M}",
        name: "dateTime:format",
        description: "Date and time in your own strftime format",
      },
      {
        syntax: "#{dateTime:+1d:%Y-%m-%d}",
        name: "dateTime:shift:format",
        description: "Shifted date, here tomorrow. Units: s, m, h, d, w, M (months), y",
      },
    ],
  },
  {
    name: "Clipboard",
    variables: [
      {
        syntax: "#{clipboard}",
        name: "clipboard",
        description: "Text on the clipboard",
      },
    ],
  },
  {
    name: "References",
    variables: [
      {
        syntax: "#{combo:keyword}",
        name: "combo:keyword",
        description: "Insert another combo by keyword",
      },
      {
        syntax: "#{lower:keyword}",
        name: "lower:keyword",
        description: "Insert combo in lowercase",
      },
      {
        syntax: "#{upper:keyword}",
        name: "upper:keyword",
        description: "Insert combo in uppercase",
      },
    ],
  },
  {
    name: "Interactive",
    variables: [
      {
        syntax: "#{cursor}",
        name: "cursor",
        description: "Position of the cursor after the expansion",
      },
    ],
  },
  {
    name: "System",
    variables: [
      {
        syntax: "#{envVar:USER}",
        name: "envVar:name",
        description: "Environment variable: USER, HOME, LANG, PATH, SHELL and a few more",
      },
    ],
  },
];

export function InsertVariableMenu({ onInsert }: InsertVariableMenuProps) {
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          className="px-3 py-1 text-sm bg-gray-100 hover:bg-gray-200 rounded flex items-center gap-1"
          aria-label="Insert Variable"
        >
          <Plus className="w-4 h-4" />
          Insert Variable
        </button>
      </DropdownMenu.Trigger>

      <DropdownMenu.Portal>
        <DropdownMenu.Content
          className="bg-white border rounded-lg shadow-lg p-1 min-w-[350px] max-h-[500px] overflow-y-auto z-50"
          sideOffset={5}
        >
          {VARIABLE_CATEGORIES.map((category, categoryIndex) => (
            <div key={category.name}>
              {categoryIndex > 0 && <DropdownMenu.Separator className="h-px bg-gray-200 my-1" />}

              <DropdownMenu.Label className="px-3 py-2 text-xs font-semibold text-gray-500 uppercase">
                {category.name}
              </DropdownMenu.Label>

              {category.variables.map((variable) => (
                <DropdownMenu.Item
                  key={variable.syntax}
                  className="px-3 py-2 hover:bg-gray-100 rounded cursor-pointer focus:bg-gray-100 focus:outline-none"
                  onSelect={() => onInsert(variable.syntax)}
                >
                  <div className="font-mono text-sm font-medium text-blue-600">
                    {variable.syntax}
                  </div>
                  <div className="text-xs text-gray-600 mt-0.5">{variable.description}</div>
                </DropdownMenu.Item>
              ))}
            </div>
          ))}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
