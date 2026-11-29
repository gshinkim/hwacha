/** Pure helpers for the validation workspace: pasted-data parsing and finding to editor location. */

export interface ValTool {
  id: string;
  name: string;
  question: string;
  inputs: string[];
  status: "prototype" | "proposed" | "port";
}

export interface Finding {
  severity: "error" | "warning" | "info";
  message: string;
  where: string | null;
  evidence: unknown;
}

export interface Report {
  tool: string;
  verdict: "pass" | "fail" | "inconclusive" | "error";
  summary: string;
  findings: Finding[];
  limitations: string[];
  runtimeSec: number;
}

/** The one data shape the val.runAll collector accepts (null = missing value). */
export interface ValData {
  time: number[];
  series: Record<string, (number | null)[]>;
  sd?: Record<string, (number | null)[]>;
}

const SD = [/^(.+)[_ ]sd$/i, /^sd[_ (](.+?)\)?$/i];

/**
 * Wide CSV/TSV with a header row. Time column is "time"/"t" (else the first column).
 * Columns named X_sd, "X sd", sd_X or sd(X) are standard deviations of X. Empty cells are missing.
 */
export const parseData = (text: string): ValData => {
  const lines = text.split(/\r?\n/).filter((l) => l.trim() && !l.trim().startsWith("#"));
  if (lines.length < 2) throw new Error("Need a header row and at least one data row.");
  const delim = ["\t", ",", ";"].find((d) => lines[0].includes(d)) ?? /\s+/;
  const cells = lines.map((l) => l.split(delim).map((c) => c.trim().replace(/^"|"$/g, "")));
  const header = cells[0];
  const ti = Math.max(0, header.findIndex((h) => /^(time|t)$/i.test(h)));
  const num = (s: string | undefined, r: number, c: number) => {
    if (s === undefined || s === "" || /^(na|nan|null)$/i.test(s)) return null;
    const v = Number(s);
    if (!Number.isFinite(v)) throw new Error(`Row ${r + 1}, column "${header[c]}": "${s}" is not a number.`);
    return v;
  };
  const rows = cells.slice(1);
  const data: ValData = { time: [], series: {} };
  rows.forEach((row, r) => {
    const t = num(row[ti], r + 1, ti);
    if (t === null) throw new Error(`Row ${r + 2} has no time value.`);
    data.time.push(t);
  });
  header.forEach((h, c) => {
    if (c === ti) return;
    const col = rows.map((row, r) => num(row[c], r + 1, c));
    const m = SD.map((re) => h.match(re)).find(Boolean);
    if (m) (data.sd ??= {})[m[1].trim()] = col;
    else data.series[h] = col;
  });
  if (!Object.keys(data.series).length) throw new Error("No measurement columns besides time.");
  for (const k of Object.keys(data.sd ?? {}))
    if (!(k in data.series)) throw new Error(`sd column for "${k}" has no matching value column.`);
  return data;
};

/** 1-based line and columns of the identifier a finding's `where` names ("reaction J1", "species S1", "k1"). */
export const locate = (source: string, where: string | null) => {
  const id = where?.trim().split(/\s+/).pop();
  if (!id) return null;
  const esc = id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const lines = source.split("\n");
  const tries = [new RegExp(`^\\s*${esc}\\s*:`), new RegExp(`\\b${esc}\\s*=`), new RegExp(`\\b${esc}\\b`)];
  for (const re of tries)
    for (let i = 0; i < lines.length; i++) {
      if (lines[i].trimStart().startsWith("//")) continue;
      const m = lines[i].match(new RegExp(`\\b${esc}\\b`));
      if (re.test(lines[i]) && m?.index !== undefined)
        return { line: i + 1, startCol: m.index + 1, endCol: m.index + 1 + id.length };
    }
  return null;
};
