import { useMessages } from "../i18n";

export function isClearCommand(input: string) {
  return /^\/(clear|cls)$/i.test(input.trim());
}

export function ClearScreen({ onClear }: { onClear: () => void }) {
  const m = useMessages();
  return (
    <button
      type="button"
      className="composer__clear"
      aria-label={m.chat.clearScreen}
      title={`${m.chat.clearScreen} (/clear, /cls)`}
      onClick={onClear}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M4 16 15 5a2 2 0 0 1 3 0l3 3a2 2 0 0 1 0 3L11 21H8l-4-4a1 1 0 0 1 0-1ZM9 11l7 7M11 21h10" />
      </svg>
    </button>
  );
}
