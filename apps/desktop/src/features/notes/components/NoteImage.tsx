import { useEffect, useRef, useState } from 'react';
import { NodeViewWrapper, type NodeViewProps } from '@tiptap/react';

import { useMessages } from '@/shared/i18n';

import { notesApi } from '../api';

const localImage = /^notes-images\/[0-9a-f]{64}\.png$/;
/**
 * Ảnh đã đọc (và đang đọc) theo tên file. Tên là mã băm nội dung nên không bao giờ cũ; giữ chừng này ảnh dùng gần nhất
 * để thẻ cuộn ra rồi vào lại không phải xin lại ảnh base64 qua kết nối nội bộ.
 */
const loadedImages = new Map<string, Promise<string>>();
const KEEP_IMAGES = 16;

function loadImage(reference: string): Promise<string> {
  let request = loadedImages.get(reference);
  if (request) {
    // Dùng lại: đưa xuống cuối hàng để không bị bỏ trước.
    loadedImages.delete(reference);
  } else {
    request = notesApi.readNoteImage(reference);
    request.catch(() => {
      if (loadedImages.get(reference) === request) loadedImages.delete(reference);
    });
  }
  loadedImages.set(reference, request);
  while (loadedImages.size > KEEP_IMAGES) {
    const oldest = loadedImages.keys().next().value;
    if (oldest === undefined) break;
    loadedImages.delete(oldest);
  }
  return request;
}

export function NoteImageView({ node }: NodeViewProps) {
  return (
    <NodeViewWrapper as="span" className="note-image-node" contentEditable={false}>
      <NoteImage reference={node.attrs.src} alt={node.attrs.alt} />
    </NodeViewWrapper>
  );
}

export function NoteImage({ reference, alt, lazy = false }: { reference?: string; alt?: string; lazy?: boolean }) {
  const m = useMessages();
  const element = useRef<HTMLSpanElement>(null);
  const [image, setImage] = useState<{ reference: string; src: string | null }>();
  useEffect(() => {
    if (!reference || !localImage.test(reference)) return;
    let active = true;
    const load = () => {
      loadImage(reference).then(
        (src) => {
          if (active) setImage({ reference, src });
        },
        () => {
          if (active) setImage({ reference, src: null });
        },
      );
    };
    let observer: IntersectionObserver | undefined;
    if (lazy && element.current) {
      observer = new IntersectionObserver((entries) => {
        if (!entries.some((entry) => entry.isIntersecting)) return;
        observer?.disconnect();
        load();
      });
      observer.observe(element.current);
    } else {
      load();
    }
    return () => {
      active = false;
      observer?.disconnect();
    };
  }, [reference, lazy]);

  const current = image?.reference === reference ? image : undefined;
  return (
    <span ref={element} className="note-image">
      {current?.src ? (
        <img src={current.src} alt={alt || m.notes.format.image} draggable={false} />
      ) : (
        alt || m.notes.format.image
      )}
    </span>
  );
}
