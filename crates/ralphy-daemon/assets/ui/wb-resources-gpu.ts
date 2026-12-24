// The GPUs of a `machine.detail` frame, as the load summary and the Resources tab
// read them: one line for each GPU, or one line that says why there is none.
// A frame with no `gpus` key (an older peer) is not known, never "no GPU".
import { reasonText } from "./wb-machine-reason.ts";
import type { DetailFrame, DetailGpu } from "./wb-machine-wire.d.ts";

/** One GPU of a frame, or the one line of a machine whose GPUs are not known. */
export type GpuLine = {
  /** `gpu:<index>`: the position in the frame, since two cards may share a name. */
  key: `gpu:${number}`;
  name: string;
  /** The busy share, or null with `why`. */
  busy: number | null;
  /** Video memory in bytes; null when not known. */
  used: number | null;
  total: number | null;
  /** Why `busy` is not known, or "". */
  why: string;
};

const NO_LIST = "GPU";

// The line of a machine with no list of GPUs, with the reason of the frame.
function absent(frame: DetailFrame): GpuLine {
  const why = reasonText(frame.unknown?.gpus);
  return { key: "gpu:0", name: NO_LIST, busy: null, used: null, total: null, why };
}

function lineOf(gpu: DetailGpu, index: number): GpuLine {
  const why = gpu.busy === null ? reasonText(gpu.unknown.busy) : "";
  const { name, busy } = gpu;
  const key = `gpu:${index}` as const;
  return { key, name, busy, used: gpu.memory_used, total: gpu.memory_total, why };
}

/** The GPUs of `frame`; the line of an unknown or empty list has the name "GPU" and no busy. */
export function gpuLines(frame: DetailFrame): GpuLine[] {
  const list = frame.gpus;
  if (list == null || list.length === 0) return [absent(frame)];
  return list.map((gpu, index) => lineOf(gpu, index));
}

/** Only the GPUs that exist: nothing for an unknown or an empty list. */
export function gpusOf(frame: DetailFrame | undefined): DetailGpu[] {
  return frame?.gpus ?? [];
}

/** The GPU `index` of `frame`, if the frame has it. */
export function gpuAt(frame: DetailFrame | undefined, index: number): DetailGpu | undefined {
  return gpusOf(frame)[index];
}
