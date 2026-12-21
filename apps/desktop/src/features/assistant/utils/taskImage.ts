/** Decode the PNG locally because the content security policy restricts fetch to IPC. */
export function pngBlob(src: string): Blob {
  const bytes = atob(src.slice(src.indexOf(',') + 1));
  const data = new Uint8Array(bytes.length);
  for (let i = 0; i < bytes.length; i++) data[i] = bytes.charCodeAt(i);
  return new Blob([data], { type: 'image/png' });
}
