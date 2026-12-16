type Pointer = Pick<PointerEvent, 'pointerId' | 'button' | 'isPrimary'>;
type Capture = Pick<HTMLCanvasElement, 'setPointerCapture' | 'hasPointerCapture' | 'releasePointerCapture'>;

// Lost capture follows a normal pointerup too. Only the first terminal
// event from the owning pointer may finish or cancel an edit.
export function timelinePointer() {
  let owner: { canvas: Capture; id: number } | null = null;

  function reset() {
    const previous = owner;
    owner = null;
    if (previous?.canvas.hasPointerCapture(previous.id)) {
      previous.canvas.releasePointerCapture(previous.id);
    }
  }

  return {
    begin(canvas: Capture, event: Pointer) {
      if (owner || !event.isPrimary || event.button !== 0) return false;
      canvas.setPointerCapture(event.pointerId);
      owner = { canvas, id: event.pointerId };
      return true;
    },
    acceptsMove(id: number) {
      return !owner || owner.id === id;
    },
    finish(id: number) {
      if (owner?.id !== id) return false;
      owner = null;
      return true;
    },
    reset,
  };
}
