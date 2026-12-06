// @gram-data/frame: the Rust library `gram-frame` as a WebAssembly (WASI) module, for Node and browsers (ADR-008, ADR-011).
// No semantics live here: the module lowers the document, this file moves text in and the frame out.
import { unwrap, integer, array, map, string, boolean, range, measurement, tagged, bigDecimal, decimal, type Value } from "@gram-data/value";
import { wasiImports } from "./wasi-shim.js";

/** One row of the frame. `props` is a `@gram-data/value` map; `members` are row indexes; row 0 is the frame row. */
export interface Row {
  id: string | null;
  labels: string[];
  props: Value;
  members: number[];
}

/** `[code, severity, start, end, line, column, help]`; `start` and `end` are offsets in UTF-8 bytes. */
export type Diagnostic = [code: string, severity: "error" | "warning", start: number, end: number, line: number, column: number, help: string];

export interface Lowered {
  rows: Row[];
  diagnostics: Diagnostic[];
}

export interface Frame {
  /**
   * Lower gram text to the frame and its diagnostics. Throws a `TypeError` if `text` contains a lone surrogate
   * (a JavaScript string can hold one; gram text is Unicode and cannot).
   */
  lower(text: string): Lowered;
}

interface Exports {
  memory: WebAssembly.Memory;
  gf_alloc(n: number): number;
  gf_free(p: number, n: number): void;
  gf_lower(p: number, n: number): number;
  gf_result_len(): number;
  _initialize?: () => void;
}

/** The JSON the module returns, as `@gram-data/value` values. */
function toValue(j: any): Value {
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
  throw new Error(`unknown value kind ${j.k}`);
}

function hasLoneSurrogate(text: string): boolean {
  const s = text as string & { isWellFormed?: () => boolean };
  if (typeof s.isWellFormed === "function") return !s.isWellFormed();
  return /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/.test(text);
}

function wrap(x: Exports): Frame {
  const enc = new TextEncoder();
  const dec = new TextDecoder();
  return {
    lower(text) {
      if (hasLoneSurrogate(text)) throw new TypeError("gram text must not contain a lone surrogate");
      const input = enc.encode(text);
      const p = x.gf_alloc(input.length);
      new Uint8Array(x.memory.buffer, p, input.length).set(input);
      const q = x.gf_lower(p, input.length);
      const n = x.gf_result_len();
      const json = dec.decode(new Uint8Array(x.memory.buffer, q, n));
      x.gf_free(q, n);
      x.gf_free(p, input.length);
      const j = JSON.parse(json);
      const rows: Row[] = j.rows.map((r: any) => ({ id: r.id, labels: r.labels, props: toValue(r.props), members: r.members }));
      return { rows, diagnostics: j.diags as Diagnostic[] };
    },
  };
}

/** Where the module is, next to this file. */
const wasmUrl = new URL("./gram_frame.wasm", import.meta.url);

/**
 * Load the module and return the frame API. Call once and reuse the result.
 *
 * In Node the module is read from the package and run with `node:wasi`. In a browser it is fetched from `url`
 * (default: next to this file) and run with a small WASI shim, so no other dependency is needed.
 * Node prints an experimental-WASI warning on first use (ADR-008 4).
 */
export async function init(url: URL | string = wasmUrl): Promise<Frame> {
  if (typeof process !== "undefined" && process.versions?.node) {
    const { readFile } = await import("node:fs/promises");
    const { WASI } = await import("node:wasi");
    const wasi = new WASI({ version: "preview1" });
    const bytes = await readFile(url instanceof URL ? url : new URL(url, import.meta.url));
    const { instance } = await WebAssembly.instantiate(bytes, wasi.getImportObject() as WebAssembly.Imports);
    wasi.initialize(instance as any);
    return wrap(instance.exports as unknown as Exports);
  }
  let memory: WebAssembly.Memory;
  const { instance } = await WebAssembly.instantiateStreaming(fetch(url), wasiImports(() => memory));
  memory = (instance.exports as any).memory;
  (instance.exports as any)._initialize?.();
  return wrap(instance.exports as unknown as Exports);
}
