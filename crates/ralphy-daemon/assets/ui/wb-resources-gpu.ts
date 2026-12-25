// The GPUs of a `machine.detail` frame, as the load summary and the Resources tab
// read them: one line for each GPU, or one line that says why there is none.
// A frame with no `gpus` key (an older peer) is not known, never "no GPU".
import { reasonText } from "./wb-machine-reason.ts";
import type { DetailFrame, DetailGpu } from "./wb-machine-wire.d.ts";

/** One GPU of a frame, or the one line of a machine whose GPUs are not known. */
export type GpuLine = {
  /** `gpu:<index>`: the position in the frame, since two cards may share a name. */
  key: `gpu:${number}`;
  label: string;
  /** The card's name, or "". */
  model: string;
  /** The busy share, or null with `why`. */
  busy: number | null;
  /** Video memory in bytes; null when not known, or when the GPU has none of its own. */
  used: number | null;
  total: number | null;
  /** Why `busy` is not known, or "". */
  why: string;
};

const LABEL = "GPU";
/** A GPU with less dedicated memory than this works in the memory of the computer. */
const OWN_MEMORY_FROM = 1024 ** 3;

// The line of a machine with no list of GPUs, with the reason of the frame.
function absent(frame: DetailFrame): GpuLine {
  const why = reasonText(frame.unknown?.gpus);
  return { key: "gpu:0", label: LABEL, model: "", busy: null, used: null, total: null, why };
}

/** The label of the GPU `index` of `frame`: `GPU`, or `GPU 2` when there are more. */
export function gpuLabel(frame: DetailFrame | undefined, index: number): string {
  return gpusOf(frame).length > 1 ? `${LABEL} ${index + 1}` : LABEL;
}

/** The card's name; "" when the system has none to show, which it sends as `GPU`. */
export function gpuModel(gpu: DetailGpu | undefined): string {
  return gpu === undefined || gpu.name === LABEL ? "" : gpu.name;
}

/** Whether `gpu` has only a small part of memory of its own, and uses the computer's. */
export function sharesMemory(gpu: DetailGpu): boolean {
  return gpu.memory_total !== null && gpu.memory_total < OWN_MEMORY_FROM;
}

/** The GPUs of `frame`; an unknown or empty list is one line with no busy share. */
export function gpuLines(frame: DetailFrame): GpuLine[] {
  const list = gpusOf(frame);
  if (list.length === 0) return [absent(frame)];
  return list.map((gpu, index) => ({
    key: `gpu:${index}`,
    label: gpuLabel(frame, index),
    model: gpuModel(gpu),
    busy: gpu.busy,
    used: sharesMemory(gpu) ? null : gpu.memory_used,
    total: sharesMemory(gpu) ? null : gpu.memory_total,
    why: gpu.busy === null ? reasonText(gpu.unknown.busy) : "",
  }));
}

/** Only the GPUs that exist: nothing for an unknown or an empty list. */
export function gpusOf(frame: DetailFrame | undefined): DetailGpu[] {
  return frame?.gpus ?? [];
}

/** The GPU `index` of `frame`, if the frame has it. */
export function gpuAt(frame: DetailFrame | undefined, index: number): DetailGpu | undefined {
  return gpusOf(frame)[index];
}
