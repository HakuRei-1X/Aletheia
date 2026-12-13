import type { ItemId, Inspection } from './api';

export type InspectionResult = { item: ItemId; shown: Inspection | null; error: string | null };

// Bind responses to the exact selection. A project can reuse the same
// kind/index after a deletion or an open, even while a read is in flight.
export function watchInspection(
  item: ItemId, read: (item: ItemId) => Promise<Inspection | null>,
  publish: (result: InspectionResult) => void,
) {
  let live = true;
  void read(item).then(
    shown => { if (live) publish({item,shown,error:null}); },
    failure => { if (live) publish({item,shown:null,error:String(failure)}); },
  );
  return () => { live = false; };
}

export function inspectionFor(result: InspectionResult | null, selection: ItemId | null) {
  return result && result.item === selection ? result : null;
}
