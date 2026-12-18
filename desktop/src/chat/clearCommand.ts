export function isClearCommand(input: string) {
  return /^\/(clear|cls)$/i.test(input.trim());
}
