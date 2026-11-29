/** Pure helpers for the pathway editor: types, auto layout (ported from pathway_annotator), line diff, antimony lookups. */

export interface Annotation {
  qualifier: string;
  uri: string;
}

export interface PathwayNode {
  id: string;
  kind: "species" | "boundary" | "reaction";
  label: string;
  compartment: string | null;
  annotations: Annotation[];
  x?: number;
  y?: number;
  /** Optional extras; read from the antimony text when the server leaves them out. */
  value?: number | string | null;
  rateLaw?: string | null;
}

export interface PathwayEdge {
  source: string;
  target: string;
  role: "reactant" | "product" | "modifier";
  stoich: number;
}

export interface PathwayGraph {
  nodes: PathwayNode[];
  edges: PathwayEdge[];
  drawing?: {
    nodes: Record<string, Geometry>;
    edges: Geometry[];
    labels: (Geometry & { text: string; node: string | null })[];
    compartments: Geometry[];
    gradients: Record<string, { kind: "linear" | "radial"; attrs: Record<string, number>; spread: "pad" | "reflect" | "repeat"; stops: { offset: number; color: string }[] }>;
    markers: Record<string, { box: Box; shapes: RenderShape[]; rotate: boolean }>;
    background: string | null;
  };
}

export type Box = Pos & { width: number; height: number };
export type CurveSegment = { start: Pos; end: Pos; basePoint1?: Pos; basePoint2?: Pos };
export type Paint = string | { gradient: string };
export interface RenderStyle {
  stroke?: Paint;
  fill?: Paint;
  strokeWidth?: number;
  strokeDasharray?: number[];
  fontFamily?: string;
  fontSize?: number;
  fontWeight?: string;
  fontStyle?: string;
  textAnchor?: string;
  verticalAnchor?: string;
  fillRule?: string;
  startHead?: string;
  endHead?: string;
}
export interface RenderShape {
  kind: "g" | "rectangle" | "ellipse" | "polygon" | "curve" | "text";
  style: RenderStyle;
  transform?: string;
  attrs?: Record<string, number | string>;
  text?: string;
  children?: RenderShape[];
}
export interface Geometry {
  box?: Box;
  curve?: CurveSegment[];
  style?: RenderStyle;
  shapes?: RenderShape[];
}

export interface Finding {
  severity: "error" | "warning" | "info";
  message: string;
  where: string | null;
}

export interface Report {
  tool: string;
  verdict: "pass" | "fail" | "inconclusive" | "error";
  summary: string;
  findings: Finding[];
  limitations: string[];
  runtimeSec?: number;
}

export interface EditResult {
  antimony: string;
  diff: unknown[];
  validation: Report;
}

export type Op = { op: string } & Record<string, unknown>;
export type Pos = { x: number; y: number };

/** Species → reaction for reactants/modifiers, reaction → species for products. */
export const speciesOf = (e: PathwayEdge) => (e.role === "product" ? e.target : e.source);
export const reactionOf = (e: PathwayEdge) => (e.role === "product" ? e.source : e.target);

// Eades–Lin–Smyth greedy ordering, keeps most edges pointing forward in a cyclic graph.
const eadesOrder = (ids: string[], out: Map<string, Set<string>>, inn: Map<string, Set<string>>) => {
  const left = new Set(ids);
  const head: string[] = [];
  const tail: string[] = [];
  const alive = (v: string) => [...out.get(v)!].filter((x) => left.has(x)).length;
  const incoming = (v: string) => [...inn.get(v)!].filter((x) => left.has(x)).length;
  while (left.size) {
    let moved = true;
    while (moved) {
      moved = false;
      for (const v of [...left]) {
        if (alive(v) === 0) { tail.unshift(v); left.delete(v); moved = true; }
        else if (incoming(v) === 0) { head.push(v); left.delete(v); moved = true; }
      }
    }
    if (!left.size) break;
    const best = [...left].sort((a, b) => alive(b) - incoming(b) - (alive(a) - incoming(a)) || a.localeCompare(b))[0];
    head.push(best);
    left.delete(best);
  }
  return head.concat(tail);
};

/** Layered left-to-right layout: species in columns by flow depth, reactions between their species. */
export const autoLayout = (g: PathwayGraph): Map<string, Pos> => {
  const pos = new Map<string, Pos>();
  const species = g.nodes.filter((n) => n.kind !== "reaction").map((n) => n.id);
  const reactions = g.nodes.filter((n) => n.kind === "reaction").map((n) => n.id);
  const rx = new Map(reactions.map((r) => [r, { reactants: [] as string[], products: [] as string[] }]));
  for (const e of g.edges) {
    const r = rx.get(reactionOf(e));
    if (!r) continue;
    if (e.role === "reactant") r.reactants.push(speciesOf(e));
    if (e.role === "product") r.products.push(speciesOf(e));
  }
  const out = new Map(species.map((s) => [s, new Set<string>()]));
  const inn = new Map(species.map((s) => [s, new Set<string>()]));
  for (const { reactants, products } of rx.values())
    for (const a of reactants)
      for (const b of products) {
        if (a === b || !out.has(a) || !out.has(b)) continue;
        out.get(a)!.add(b);
        inn.get(b)!.add(a);
      }

  const group = new Map<string, number>();
  let groups = 0;
  for (const s of species) {
    if (group.has(s)) continue;
    const stack = [s];
    group.set(s, groups);
    while (stack.length) {
      const v = stack.pop()!;
      for (const w of [...out.get(v)!, ...inn.get(v)!]) {
        if (group.has(w)) continue;
        group.set(w, groups);
        stack.push(w);
      }
    }
    groups += 1;
  }

  const level = new Map(species.map((s) => [s, 0]));
  for (let gi = 0; gi < groups; gi += 1) {
    const order = eadesOrder(species.filter((s) => group.get(s) === gi), out, inn);
    const rank = new Map(order.map((id, i) => [id, i]));
    for (const id of order)
      for (const to of out.get(id)!)
        if (rank.get(to)! > rank.get(id)!) level.set(to, Math.max(level.get(to)!, level.get(id)! + 1));
  }

  const colW = 164, rowH = 96, bandGap = 76, left = 120;
  let top = 80;
  for (let gi = 0; gi < groups; gi += 1) {
    const cols = new Map<number, string[]>();
    for (const s of species.filter((x) => group.get(x) === gi)) {
      const L = level.get(s)!;
      cols.set(L, [...(cols.get(L) ?? []), s]);
    }
    const rows = Math.max(...[...cols.values()].map((c) => c.length));
    const mid = top + ((rows - 1) * rowH) / 2;
    const slot = new Map<string, number | null>();
    for (const [L, list] of [...cols.entries()].sort((a, b) => a[0] - b[0])) {
      for (const s of list) {
        const nb = [...inn.get(s)!].map((v) => slot.get(v)).filter((v): v is number => v != null);
        slot.set(s, nb.length ? nb.reduce((a, b) => a + b, 0) / nb.length : null);
      }
      list.sort((a, b) => {
        const sa = slot.get(a), sb = slot.get(b);
        if (sa == null && sb == null) return a.localeCompare(b);
        if (sa == null) return 1;
        if (sb == null) return -1;
        return sa - sb;
      });
      list.forEach((s, i) => {
        slot.set(s, (i - (list.length - 1) / 2) * rowH);
        pos.set(s, { x: left + L * colW, y: mid + slot.get(s)! });
      });
    }
    top += (rows - 1) * rowH + rowH + bandGap;
  }

  for (const id of reactions) {
    const { reactants, products } = rx.get(id)!;
    const inL = reactants.map((x) => level.get(x)).filter((v): v is number => v != null);
    const outL = products.map((x) => level.get(x)).filter((v): v is number => v != null);
    let L = 0;
    if (inL.length && outL.length) L = (Math.min(...inL) + Math.max(...outL)) / 2;
    else if (inL.length) L = Math.max(...inL) + 0.5;
    else if (outL.length) L = Math.min(...outL) - 0.5;
    const ys = [...reactants, ...products].map((s) => pos.get(s)?.y).filter((v): v is number => v != null);
    pos.set(id, { x: left + L * colW, y: ys.length ? ys.reduce((a, b) => a + b, 0) / ys.length : top });
  }

  // two reactions between the same species would sit on top of each other
  const stacks = new Map<string, string[]>();
  for (const id of reactions) {
    const p = pos.get(id)!;
    const k = Math.round(p.x / 160) + ":" + Math.round(p.y / 40);
    stacks.set(k, [...(stacks.get(k) ?? []), id]);
  }
  for (const list of stacks.values()) {
    if (list.length < 2) continue;
    list.sort().forEach((id, i) => { pos.get(id)!.y += (i - (list.length - 1) / 2) * 34; });
  }
  return pos;
};

/** Server positions where given, auto layout for the rest. */
export const placeNodes = (g: PathwayGraph): Map<string, Pos> => {
  const auto = g.nodes.some((n) => n.x == null || n.y == null) ? autoLayout(g) : undefined;
  return new Map(
    g.nodes.map((n) => [n.id, n.x != null && n.y != null ? { x: n.x, y: n.y } : auto?.get(n.id) ?? { x: 0, y: 0 }]),
  );
};

export type DiffLine = { kind: " " | "+" | "-"; text: string };

/** Line diff via LCS. ponytail: O(n·m) memory, fine for models of a few thousand lines. */
export const lineDiff = (before: string, after: string): DiffLine[] => {
  const a = before.split("\n"), b = after.split("\n");
  const n = a.length, m = b.length;
  const L = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--) L[i][j] = a[i] === b[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
  const out: DiffLine[] = [];
  let i = 0, j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) { out.push({ kind: " ", text: a[i] }); i++; j++; }
    else if (L[i + 1][j] >= L[i][j + 1]) out.push({ kind: "-", text: a[i++] });
    else out.push({ kind: "+", text: b[j++] });
  }
  while (i < n) out.push({ kind: "-", text: a[i++] });
  while (j < m) out.push({ kind: "+", text: b[j++] });
  return out;
};

const escRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Last `id = expr;` assignment in the model (Antimony lets later ones win). */
export const findValue = (antimony: string, id: string): string | null => {
  const re = new RegExp(`(?:^|[;\\n])\\s*(?:(?:const|var|species|compartment)\\s+)?${escRe(id)}\\s*=\\s*([^;\\n]+)`, "g");
  let last: string | null = null;
  for (const m of antimony.matchAll(re)) last = m[1].trim();
  return last;
};

/** Rate law of reaction `id: A -> B; rate`. */
export const findRateLaw = (antimony: string, id: string): string | null => {
  const m = new RegExp(`(?:^|\\n)\\s*\\$?${escRe(id)}\\s*:[^;\\n]*(?:->|=>)[^;\\n]*;\\s*([^;\\n]+)`).exec(antimony);
  return m ? m[1].trim() : null;
};

/** First id of the form prefix+N not already taken. */
export const nextId = (prefix: string, taken: Iterable<string>) => {
  const set = new Set(taken);
  let i = 1;
  while (set.has(prefix + i)) i++;
  return prefix + i;
};

export type View = { x: number; y: number; k: number };

export const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));

export const fitView = (pos: Map<string, Pos>, w: number, h: number, drawing?: PathwayGraph["drawing"]): View => {
  const pts = [...pos.values()];
  if (drawing) {
    const add = (geometry: Geometry, dx = 0, dy = 0) => {
      if (geometry.box) {
        const { x, y, width, height } = geometry.box;
        pts.push({ x: x + dx, y: y + dy }, { x: x + dx + width, y: y + dy + height });
      }
      for (const segment of geometry.curve ?? []) {
        for (const p of [segment.start, segment.end, segment.basePoint1, segment.basePoint2]) {
          if (p) pts.push({ x: p.x + dx, y: p.y + dy });
        }
      }
    };
    for (const [id, geometry] of Object.entries(drawing.nodes)) {
      const p = pos.get(id);
      const b = geometry.box;
      add(geometry, b && p ? p.x - b.x - b.width / 2 : 0, b && p ? p.y - b.y - b.height / 2 : 0);
    }
    for (const geometry of [...drawing.edges, ...drawing.labels, ...drawing.compartments]) add(geometry);
  }
  if (!pts.length) return { x: w / 2, y: h / 2, k: 1 };
  const xs = pts.map((p) => p.x), ys = pts.map((p) => p.y);
  const minX = Math.min(...xs) - 50, maxX = Math.max(...xs) + 50, minY = Math.min(...ys) - 50, maxY = Math.max(...ys) + 50;
  const k = clamp(Math.min(w / (maxX - minX), h / (maxY - minY), 1.4), 0.15, 1.4);
  return { k, x: w / 2 - ((minX + maxX) / 2) * k, y: h / 2 - ((minY + maxY) / 2) * k };
};
