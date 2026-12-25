import { describe, expect, it } from 'vitest';
import type { TrackerHit } from '../proto/TrackerHit';
import { trackerChipText } from './trackers';

const hit = (kind: TrackerHit['kind'], host = 'a.example'): TrackerHit => ({ host, kind });

describe('trackerChipText', () => {
  it('shows nothing when not analysed or empty', () => {
    expect(trackerChipText(null)).toBeNull();
    expect(trackerChipText(undefined)).toBeNull();
    expect(trackerChipText([])).toBeNull();
  });
  it('counts blocked images and tracked links', () => {
    expect(trackerChipText([hit('pixel')])).toBe('1 tracker blocked');
    expect(trackerChipText([hit('pixel'), hit('beacon', 'b.example')])).toBe('2 trackers blocked');
    expect(trackerChipText([hit('link')])).toBe('1 tracked link');
    expect(trackerChipText([hit('pixel'), hit('link')])).toBe('2 known trackers');
  });
});
