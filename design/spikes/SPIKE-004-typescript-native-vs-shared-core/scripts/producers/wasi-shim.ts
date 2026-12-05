// The WASI preview-1 functions imported by the gram-frame module, enough to run it in a browser.
export function wasiImports(memory: () => WebAssembly.Memory): WebAssembly.Imports {
  const view = () => new DataView(memory().buffer);
  const ok = 0;
  return {
    wasi_snapshot_preview1: {
      random_get: (ptr: number, len: number) => { crypto.getRandomValues(new Uint8Array(memory().buffer, ptr, len)); return ok; },
      environ_sizes_get: (countPtr: number, sizePtr: number) => { view().setUint32(countPtr, 0, true); view().setUint32(sizePtr, 0, true); return ok; },
      environ_get: () => ok,
      clock_time_get: (_id: number, _precision: bigint, outPtr: number) => { view().setBigUint64(outPtr, BigInt(Math.round(performance.now() * 1e6)), true); return ok; },
      fd_close: () => ok,
      fd_seek: () => 70, // ESPIPE
      fd_write: (_fd: number, iovs: number, n: number, outPtr: number) => {
        let total = 0;
        for (let i = 0; i < n; i++) total += view().getUint32(iovs + i * 8 + 4, true);
        view().setUint32(outPtr, total, true); // output is discarded
        return ok;
      },
      proc_exit: (code: number) => { throw new Error(`proc_exit(${code})`); },
    },
  };
}
