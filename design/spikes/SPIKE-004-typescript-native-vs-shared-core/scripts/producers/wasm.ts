// Candidate B: the Rust library as a WASI module (scripts/wasm-core), called through a C-style function that returns JSON.
import { unwrap, integer, array, map, string, boolean, range, measurement, tagged, bigDecimal, decimal, type Value } from "@gram-data/value";
import type { Lower, Row, Diag } from "../common.ts";

interface Exports {
  memory: WebAssembly.Memory;
  gf_alloc(n: number): number;
  gf_free(p: number, n: number): void;
  gf_lower(p: number, n: number): number;
  gf_result_len(): number;
  _initialize?: () => void;
}

/** The JSON a module returns, as `gram-value` values. */
export function toValue(j: any): Value {
  switch (j.k) {
    case "integer": return integer(BigInt(j.v));
    case "big_integer": return integer(BigInt(j.v));
    case "decimal": return unwrap(decimal(j.v));
    case "big_decimal": return unwrap(bigDecimal(j.v));
    case "boolean": return boolean(j.v);
    case "string": return unwrap(string(j.v));
    case "tagged": return unwrap(tagged(j.tag, j.content));
    case "range": return unwrap(range(j.lower ? toValue(j.lower) : undefined, j.upper ? toValue(j.upper) : undefined));
    case "measurement": return unwrap(measurement(toValue(j.magnitude), j.unit));
    case "array": return array(j.items.map(toValue));
    case "map": return unwrap(map(j.entries.map(([k, v]: [string, any]) => [k, toValue(v)] as const)));
  }
  throw new Error(`unknown kind ${j.k}`);
}

export const wasmPath = new URL("../wasm-core/target/wasm32-wasip1/release/gram_frame_wasm.wasm", import.meta.url);

type Api = { lower: Lower; raw: (text: string) => string };

function wrap(x: Exports): Api {
  const enc = new TextEncoder();
  const dec = new TextDecoder();
  const raw = (text: string): string => {
    const input = enc.encode(text);
    const p = x.gf_alloc(input.length);
    new Uint8Array(x.memory.buffer, p, input.length).set(input);
    const q = x.gf_lower(p, input.length);
    const n = x.gf_result_len();
    const out = dec.decode(new Uint8Array(x.memory.buffer, q, n));
    x.gf_free(q, n);
    x.gf_free(p, input.length);
    return out;
  };
  const lower: Lower = (text) => {
    const j = JSON.parse(raw(text));
    const rows: Row[] = j.rows.map((r: any) => ({ id: r.id, labels: r.labels, props: toValue(r.props), members: r.members }));
    return { rows, diags: j.diags as Diag[] };
  };
  return { lower, raw };
}

export async function load(bytes?: Uint8Array): Promise<Api> {
  const { readFileSync } = await import("node:fs");
  const { WASI } = await import("node:wasi");
  const wasi = new WASI({ version: "preview1" });
  const { instance } = await WebAssembly.instantiate(bytes ?? readFileSync(wasmPath), wasi.getImportObject() as WebAssembly.Imports);
  wasi.initialize(instance as any);
  return wrap(instance.exports as unknown as Exports);
}

/** In a browser: the eight WASI functions the module imports, written out (`wasi-shim.ts`), no other dependency. */
export async function loadWeb(url: string): Promise<Api> {
  const { wasiImports } = await import("./wasi-shim.ts");
  let memory: WebAssembly.Memory;
  const { instance } = await WebAssembly.instantiateStreaming(fetch(url), wasiImports(() => memory));
  memory = (instance.exports as any).memory;
  (instance.exports as any)._initialize?.();
  return wrap(instance.exports as unknown as Exports);
}
