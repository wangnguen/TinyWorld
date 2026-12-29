import type { ComponentType } from 'react';
import Image from '@tiptap/extension-image';
import Paragraph from '@tiptap/extension-paragraph';
import { ReactNodeViewRenderer, type ReactNodeViewProps } from '@tiptap/react';

export type PictureView = ComponentType<ReactNodeViewProps>;

/** Where an editor puts the pictures that are pasted, and how it shows them. */
export interface Pictures {
  /** Takes a PNG in base64 and returns the address that stands for it in the text. */
  store: (png: string) => Promise<string>;
  View: PictureView;
}

export const pictureExtension = (View: PictureView) =>
  Image.extend({
    addNodeView() {
      return ReactNodeViewRenderer(View);
    },
  }).configure({ inline: true });

export const PictureParagraph = Paragraph.extend({
  parseMarkdown(token, helpers) {
    // A picture that stands alone stays in its paragraph, because pictures are inline here.
    if (token.tokens?.length === 1 && token.tokens[0].type === 'image') {
      return helpers.createNode('paragraph', undefined, helpers.parseInline(token.tokens));
    }
    return this.parent?.(token, helpers) ?? [];
  },
});

/** A pasted picture as PNG in base64, made smaller when it is too large to keep. */
export async function clipboardPng(file: File): Promise<string> {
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
    return await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result).split(',', 2)[1]);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(payload);
    });
  } finally {
    bitmap.close();
  }
}
