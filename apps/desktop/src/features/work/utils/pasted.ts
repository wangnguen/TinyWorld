/**
 * Pictures that are pasted into an answer. Until it is sent they are only in the memory of this window, since they can
 * show the work of somebody else. In the text `pasted:<number>` stands for one.
 */
const pictures = new Map<string, string>();
/** Where a picture is on the server, by task and name: a second try does not add it again. */
const added = new Map<string, string>();
let count = 0;

/** A picture in the text that only this computer knows: one of these, or one that was copied from a note. */
const LOCAL = /(!\[[^\]]*\]\()(pasted:\d+|notes-images\/[^)\s]+)/g;

export function storePasted(png: string): Promise<string> {
  count += 1;
  const name = `pasted:${count}`;
  pictures.set(name, png);
  return Promise.resolve(name);
}

export const pastedPicture = (name: string) => pictures.get(name);

/** `text` with its pictures on the server, where `add` puts them. Null when one of them is not there any more. */
export async function withPictures(
  task: number,
  text: string,
  add: (png: string) => Promise<string>,
): Promise<string | null> {
  const names = new Set([...text.matchAll(LOCAL)].map((found) => found[2] ?? ''));
  if ([...names].some((name) => !pictures.has(name))) return null;
  for (const name of names) {
    const key = `${task} ${name}`;
    if (!added.has(key)) added.set(key, await add(pictures.get(name) ?? ''));
  }
  return text.replace(LOCAL, (_, before: string, name: string) => before + added.get(`${task} ${name}`));
}

/** The answer was sent: its pictures are not needed any more. */
export function forgetPasted(text: string) {
  for (const found of text.matchAll(LOCAL)) pictures.delete(found[2] ?? '');
}
