import { type Settings } from '@tinyworld/core';

export interface Props {
  settings: Settings;
  onChange: (patch: Partial<Settings>) => void;
}
