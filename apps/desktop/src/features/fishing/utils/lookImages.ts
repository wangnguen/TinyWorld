/** Shop previews of rods and ponds, shared with the website. Vite silently returns no files for a wrong path. */
const FOLDER = '../../../../../../website/img/fishing';
const images = import.meta.glob<string>('../../../../../../website/img/fishing/*.webp', {
  eager: true,
  query: '?url',
  import: 'default',
});

/** Image URL for a name such as "pond-lotus" or "rod-bamboo". */
export const lookImage = (name: string): string | undefined => images[`${FOLDER}/${name}.webp`];
