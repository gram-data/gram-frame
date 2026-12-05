// Shapes shared by the producers and the runner (the TypeScript counterpart of SPIKE-003's runner.py contract).
import type { Value } from "@gram-data/value";

/** A row: `props` is a `gram-value` map. */
export interface Row {
  id: string | null;
  labels: string[];
  props: Value;
  members: number[];
}
/** `[code, severity, start, end, line, column, help]`, offsets in UTF-8 bytes. */
export type Diag = [string, string, number, number, number, number, string];
export interface Lowered {
  rows: Row[];
  diags: Diag[];
}
export type Lower = (text: string) => Lowered;
