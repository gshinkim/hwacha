/** SVG pathway board ported from pathway_annotator: species circles, reaction squares, arrows, drag, pan, wheel zoom. */
import { useEffect, useRef, useState } from "react";
import styles from "./PathwayWorkspace.module.css";
import { clamp, reactionOf, speciesOf, type PathwayGraph, type Pos, type View } from "./logic";

export type { View };

const R_SP = 13;
const R_RX = 5.5;

const segment = (from: Pos, to: Pos, off: number, ra: number, rb: number) => {
  let dx = to.x - from.x, dy = to.y - from.y;
  let d = Math.hypot(dx, dy);
  if (d < 1) { dx = 1; dy = 0; d = 1; }
  const ux = dx / d, uy = dy / d, px = -uy * off, py = ux * off;
  const a = ra + 1.5, b = rb + 3.5;
  if (d - a - b < 4) return null;
  const x1 = from.x + px + ux * a, y1 = from.y + py + uy * a;
  const x2 = to.x + px - ux * b, y2 = to.y + py - uy * b;
  return { d: `M${x1.toFixed(1)} ${y1.toFixed(1)} L${x2.toFixed(1)} ${y2.toFixed(1)}`, mx: (x1 + x2) / 2, my: (y1 + y2) / 2 };
};

export interface BoardProps {
  graph: PathwayGraph;
  pos: Map<string, Pos>;
  view: View;
  setView: (v: View) => void;
  selection: string[];
  /** Species waiting to become a reactant while drawing a reaction. */
  armed: string | null;
  placing: boolean;
  onDrag: (id: string, p: Pos) => void;
  onDrop: (id: string, p: Pos) => void;
  onNodeClick: (id: string, additive: boolean) => void;
  onBoardClick: (p: Pos) => void;
  svgRef: React.RefObject<SVGSVGElement | null>;
}

type Gesture =
  | { kind: "node"; id: string; cx: number; cy: number; start: Pos; moved: boolean; additive: boolean }
  | { kind: "pan"; cx: number; cy: number; start: View; moved: boolean };

const Board = ({ graph, pos, view, setView, selection, armed, placing, onDrag, onDrop, onNodeClick, onBoardClick, svgRef }: BoardProps) => {
  const gesture = useRef<Gesture | null>(null);
  const [panning, setPanning] = useState(false);
  const viewRef = useRef(view);
  useEffect(() => { viewRef.current = view; }, [view]);

  // React's onWheel is passive, so preventDefault needs a native listener.
  useEffect(() => {
    const svg = svgRef.current;
    if (!svg) return;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = svg.getBoundingClientRect();
      const v = viewRef.current;
      const sx = e.clientX - r.left, sy = e.clientY - r.top;
      const k = clamp(v.k * Math.exp(-e.deltaY * 0.0015), 0.15, 4);
      setView({ k, x: sx - ((sx - v.x) / v.k) * k, y: sy - ((sy - v.y) / v.k) * k });
    };
    svg.addEventListener("wheel", wheel, { passive: false });
    return () => svg.removeEventListener("wheel", wheel);
  }, [svgRef, setView]);

  const toModel = (e: React.PointerEvent): Pos => {
    const r = svgRef.current!.getBoundingClientRect();
    return { x: (e.clientX - r.left - view.x) / view.k, y: (e.clientY - r.top - view.y) / view.k };
  };

  const down = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    const id = (e.target as Element).closest("[data-id]")?.getAttribute("data-id");
    svgRef.current!.setPointerCapture(e.pointerId);
    gesture.current = id
      ? { kind: "node", id, cx: e.clientX, cy: e.clientY, start: pos.get(id)!, moved: false, additive: e.shiftKey || e.metaKey }
      : { kind: "pan", cx: e.clientX, cy: e.clientY, start: view, moved: false };
  };

  const move = (e: React.PointerEvent) => {
    const g = gesture.current;
    if (!g) return;
    const dx = e.clientX - g.cx, dy = e.clientY - g.cy;
    if (!g.moved && Math.hypot(dx, dy) < 3) return;
    g.moved = true;
    if (g.kind === "node") onDrag(g.id, { x: g.start.x + dx / view.k, y: g.start.y + dy / view.k });
    else { setPanning(true); setView({ ...g.start, x: g.start.x + dx, y: g.start.y + dy }); }
  };

  const up = (e: React.PointerEvent) => {
    const g = gesture.current;
    gesture.current = null;
    setPanning(false);
    if (!g) return;
    if (g.kind === "node") {
      if (g.moved) onDrop(g.id, pos.get(g.id)!);
      else onNodeClick(g.id, g.additive);
    } else if (!g.moved) onBoardClick(toModel(e));
  };

  // focus: a selected species highlights its reactions and their partners
  const sel = new Set(selection);
  const focusR = new Set<string>(), focusS = new Set<string>();
  if (sel.size) {
    for (const e of graph.edges) if (sel.has(speciesOf(e)) || sel.has(reactionOf(e))) focusR.add(reactionOf(e));
    for (const e of graph.edges) if (focusR.has(reactionOf(e))) focusS.add(speciesOf(e));
    for (const id of sel) focusS.add(id);
  }
  const dim = (id: string, isRx: boolean) => sel.size > 0 && !(isRx ? focusR.has(id) : focusS.has(id));

  const groups = new Map<string, typeof graph.edges>();
  for (const e of graph.edges) {
    const key = speciesOf(e) + "\u0000" + reactionOf(e);
    groups.set(key, [...(groups.get(key) ?? []), e]);
  }
  const edgeEls: React.ReactNode[] = [];
  for (const [key, list] of groups)
    list.forEach((e, i) => {
      const s = pos.get(speciesOf(e)), r = pos.get(reactionOf(e));
      if (!s || !r) return;
      const off = list.length > 1 ? (i - (list.length - 1) / 2) * 7 : 0;
      const geo = e.role === "product" ? segment(r, s, off, R_RX, R_SP) : segment(s, r, off, R_SP, R_RX);
      if (!geo) return;
      const mod = e.role === "modifier";
      const cls = [styles.edge, mod && styles.edgeMod, sel.size > 0 && (focusR.has(reactionOf(e)) ? styles.hot : styles.dim)]
        .filter(Boolean).join(" ");
      edgeEls.push(
        <g key={key + i}>
          <path className={cls} d={geo.d} markerEnd={mod ? undefined : "url(#pw-arrow)"} />
          {!mod && e.stoich !== 1 && (
            <text className={styles.stoich} x={geo.mx} y={geo.my - 4}>{e.stoich}×</text>
          )}
        </g>,
      );
    });

  return (
    <svg
      ref={svgRef}
      className={styles.board}
      data-tool={placing ? "place" : panning ? "pan" : undefined}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={() => { gesture.current = null; setPanning(false); }}
      style={{ backgroundSize: `${24 * view.k}px ${24 * view.k}px`, backgroundPosition: `${view.x}px ${view.y}px` }}
    >
      <defs>
        <marker id="pw-arrow" viewBox="0 0 10 10" refX="8.4" refY="5" markerWidth="8.8" markerHeight="8.8" orient="auto" markerUnits="userSpaceOnUse">
          <path d="M1 1.4 L8.6 5 L1 8.6" fill="none" className={styles.arrowHead} strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
        </marker>
      </defs>
      <g transform={`translate(${view.x} ${view.y}) scale(${view.k})`}>
        {edgeEls}
        {graph.nodes.map((n) => {
          const p = pos.get(n.id);
          if (!p) return null;
          const isSel = sel.has(n.id);
          // keyboard: Tab to a node, Enter/Space selects it (Shift adds to the selection), like a click
          const keys = {
            tabIndex: 0,
            role: "button",
            "aria-pressed": isSel,
            onKeyDown: (e: React.KeyboardEvent) => {
              if (e.key !== "Enter" && e.key !== " ") return;
              e.preventDefault();
              onNodeClick(n.id, e.shiftKey);
            },
          };
          const cls = [styles.node, dim(n.id, n.kind === "reaction") && styles.dim, armed === n.id && styles.armed].filter(Boolean).join(" ");
          return n.kind === "reaction" ? (
            <g key={n.id} className={cls} data-id={n.id} transform={`translate(${p.x} ${p.y})`} aria-label={`Reaction ${n.id}`} {...keys}>
              <title>{`Reaction ${n.id}`}</title>
              {isSel && <rect className={styles.selRing} x={-13} y={-13} width={26} height={26} rx={1} />}
              <rect className={styles.rxBox} x={-4.5} y={-4.5} width={9} height={9} rx={1} />
              <rect x={-13} y={-13} width={26} height={26} fill="transparent" />
              <text className={styles.rxLabel} y={-13}>{n.label || n.id}</text>
            </g>
          ) : (
            <g key={n.id} className={cls} data-id={n.id} transform={`translate(${p.x} ${p.y})`} aria-label={`Species ${n.id}`} {...keys}>
              <title>{`${n.kind === "boundary" ? "Boundary species" : "Species"} ${n.id}${n.compartment ? ` in ${n.compartment}` : ""}`}</title>
              {isSel && <circle className={styles.selRing} r={20} />}
              <circle className={styles.spCircle} r={R_SP} strokeDasharray={n.kind === "boundary" ? "3 2.5" : undefined} />
              <circle r={18} fill="transparent" />
              {n.annotations.length > 0 && <circle className={styles.annDot} cx={10} cy={-10} r={2.5} />}
              <text className={styles.spLabel} y={29}>{n.label || n.id}</text>
            </g>
          );
        })}
      </g>
    </svg>
  );
};

export default Board;
