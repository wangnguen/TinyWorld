import Image from '@tiptap/extension-image';
import Paragraph from '@tiptap/extension-paragraph';
import { ReactNodeViewRenderer } from '@tiptap/react';

import { notesApi } from '../api';
import { NoteImageView } from '../components/NoteImage';

export const NoteImageExtension = Image.extend({
  addNodeView() {
    return ReactNodeViewRenderer(NoteImageView);
  },
}).configure({ inline: true });

export const NoteParagraph = Paragraph.extend({
  parseMarkdown(token, helpers) {
    // Giữ ảnh đứng riêng trong paragraph vì ảnh ghi chú là node inline.
    if (token.tokens?.length === 1 && token.tokens[0].type === 'image') {
      return helpers.createNode('paragraph', undefined, helpers.parseInline(token.tokens));
    }
    return this.parent?.(token, helpers) ?? [];
  },
});

export async function storeClipboardImage(file: File) {
  const bitmap = await createImageBitmap(file);
  try {
    const maxBytes = 4 * 1024 * 1024;
    const canvas = document.createElement('canvas');
    const context = canvas.getContext('2d');
    if (!context) throw new Error('2D canvas unavailable');
    const encode = (maxSide: number) => {
      const scale = Math.min(1, maxSide / Math.max(bitmap.width, bitmap.height));
      canvas.width = Math.max(1, Math.round(bitmap.width * scale));
      canvas.height = Math.max(1, Math.round(bitmap.height * scale));
      context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
      return new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
    };
    let png = await encode(1600);
    if (png && png.size > maxBytes) png = await encode(960);
    if (!png || png.size > maxBytes) throw new Error('Invalid PNG size');
    const payload = png;
    const data = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result).split(',', 2)[1]);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(payload);
    });
    return notesApi.storeNoteImage(data);
  } finally {
    bitmap.close();
  }
}
