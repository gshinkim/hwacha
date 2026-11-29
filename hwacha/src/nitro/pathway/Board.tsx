/** SVG pathway board ported from pathway_annotator: species circles, reaction squares, arrows, drag, pan, wheel zoom. */
import { useEffect, useId, useRef, useState } from "react";
import styles from "./PathwayWorkspace.module.css";
import { clamp, reactionOf, speciesOf, type PathwayGraph, type Pos, type View } from "./logic";
import { BoxShapes, Shapes, curvePath, edgePath, marker, svgStyle } from "./Drawing";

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
  busy: boolean;
  onDrag: (id: string, p: Pos) => void;
  onDragCancel: (id: string) => void;
  onDrop: (id: string, p: Pos) => void;
  onNodeClick: (id: string, additive: boolean) => void;
  onBoardClick: (p: Pos) => void;
  svgRef: React.RefObject<SVGSVGElement | null>;
}

type Gesture =
  | { kind: "node"; id: string; cx: number; cy: number; start: Pos; moved: boolean; additive: boolean }
  | { kind: "pan"; cx: number; cy: number; start: View; moved: boolean };

const Board = ({ graph, pos, view, setView, selection, armed, placing, busy, onDrag, onDragCancel, onDrop, onNodeClick, onBoardClick, svgRef }: BoardProps) => {
  const gesture = useRef<Gesture | null>(null);
  const [panning, setPanning] = useState(false);
  const prefix = useId();
  const drawing = graph.drawing;
  const reactions = new Set(graph.nodes.filter((n) => n.kind === "reaction").map((n) => n.id));
  const savedPositions = new Map(graph.nodes.map((n) => [n.id, { x: n.x ?? 0, y: n.y ?? 0 }]));
  const nodeOffset = (id: string | null) => {
    const saved = id ? savedPositions.get(id) : undefined;
    const current = id ? pos.get(id) : undefined;
    return saved && current ? { x: current.x - saved.x, y: current.y - saved.y } : { x: 0, y: 0 };
  };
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
    if (g.kind === "node" && !busy) onDrag(g.id, { x: g.start.x + dx / view.k, y: g.start.y + dy / view.k });
    if (g.kind === "pan") { setPanning(true); setView({ ...g.start, x: g.start.x + dx, y: g.start.y + dy }); }
  };

  const up = (e: React.PointerEvent) => {
    const g = gesture.current;
    gesture.current = null;
    setPanning(false);
    if (!g) return;
    if (g.kind === "node") {
      if (g.moved && !busy) onDrop(g.id, { x: g.start.x + (e.clientX - g.cx) / view.k, y: g.start.y + (e.clientY - g.cy) / view.k });
      else if (g.moved) onDragCancel(g.id);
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

  const groups = new Map<string, { e: PathwayGraph["edges"][number]; index: number }[]>();
  graph.edges.forEach((e, index) => {
    const key = speciesOf(e) + "\u0000" + reactionOf(e);
    groups.set(key, [...(groups.get(key) ?? []), { e, index }]);
  });
  const edgeEls: React.ReactNode[] = [];
  for (const [key, list] of groups)
    list.forEach(({ e, index }, i) => {
      const s = pos.get(speciesOf(e)), r = pos.get(reactionOf(e));
      if (!s || !r) return;
      const off = list.length > 1 ? (i - (list.length - 1) / 2) * 7 : 0;
      const rendered = drawing?.edges[index];
      const segments = rendered?.curve;
      const geo = segments?.length ? {
        d: edgePath(segments, savedPositions.get(e.source)!, savedPositions.get(e.target)!, pos.get(e.source)!, pos.get(e.target)!),
        mx: (s.x + r.x) / 2, my: (s.y + r.y) / 2,
      } : e.role === "product" ? segment(r, s, off, R_RX, R_SP) : segment(s, r, off, R_SP, R_RX);
      if (!geo) return;
      const mod = e.role === "modifier";
      const cls = [styles.edge, !rendered?.style && mod && styles.edgeMod,
        sel.size > 0 && (focusR.has(reactionOf(e)) ? !rendered?.style && styles.hot : styles.dim)]
        .filter(Boolean).join(" ");
      edgeEls.push(
        <g key={key + i}>
          <path className={cls} d={geo.d} style={svgStyle(rendered?.style, prefix)}
            markerStart={marker(rendered?.style?.startHead, prefix)}
            markerEnd={drawing ? marker(rendered?.style?.endHead, prefix) : mod ? undefined : `url(#${prefix}-arrow)`} />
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
      onPointerCancel={() => {
        const g = gesture.current;
        gesture.current = null;
        if (g?.kind === "node" && g.moved) onDragCancel(g.id);
        setPanning(false);
      }}
      style={{ backgroundSize: `${24 * view.k}px ${24 * view.k}px`, backgroundPosition: `${view.x}px ${view.y}px`,
        backgroundColor: drawing?.background ?? undefined, backgroundImage: drawing?.background ? "none" : undefined }}
    >
      <defs>
        <marker id={`${prefix}-arrow`} viewBox="0 0 10 10" refX="8.4" refY="5" markerWidth="8.8" markerHeight="8.8" orient="auto" markerUnits="userSpaceOnUse">
          <path d="M1 1.4 L8.6 5 L1 8.6" fill="none" className={styles.arrowHead} strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
        </marker>
        {Object.entries(drawing?.gradients ?? {}).map(([id, gradient]) => {
          const Gradient = gradient.kind === "linear" ? "linearGradient" : "radialGradient";
          return <Gradient key={id} id={`${prefix}-gradient-${id}`} {...gradient.attrs} spreadMethod={gradient.spread}>
            {gradient.stops.map((stop, i) => <stop key={i} offset={stop.offset} stopColor={stop.color} />)}
          </Gradient>;
        })}
        {Object.entries(drawing?.markers ?? {}).map(([id, { box, shapes, rotate }]) => (
          <marker key={id} id={`${prefix}-marker-${id}`} refX={-box.x} refY={-box.y}
            markerWidth={box.width} markerHeight={box.height} orient={rotate ? "auto" : 0} markerUnits="userSpaceOnUse"
            overflow="visible">
            <Shapes shapes={shapes} prefix={prefix} />
          </marker>
        ))}
      </defs>
      <g transform={`translate(${view.x} ${view.y}) scale(${view.k})`}>
        {drawing?.compartments.map((geometry, i) => geometry.box && (
          <BoxShapes key={i} geometry={geometry} bounds={geometry.box} prefix={prefix} className={styles.compartment} />
        ))}
        {edgeEls}
        {graph.nodes.map((n) => {
          const p = pos.get(n.id);
          if (!p) return null;
          const isSel = sel.has(n.id);
          const geometry = drawing?.nodes[n.id];
          const bounds = geometry?.box?.width && geometry.box.height ? geometry.box : undefined;
          const offset = nodeOffset(n.id);
          const radius = n.kind === "reaction" ? 4.5 : R_SP;
          const width = bounds?.width || 2 * radius;
          const height = bounds?.height || 2 * radius;
          const localBox = { x: bounds ? bounds.x + offset.x - p.x : -radius,
            y: bounds ? bounds.y + offset.y - p.y : -radius, width, height };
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
              {isSel && <rect className={styles.selRing} x={localBox.x - 8} y={localBox.y - 8} width={width + 16} height={height + 16} rx={1} />}
              {geometry?.curve?.length
                ? <path className={styles.edge} d={curvePath(geometry.curve, { x: offset.x - p.x, y: offset.y - p.y })}
                    style={svgStyle(geometry.style, prefix)} markerStart={marker(geometry.style?.startHead, prefix)}
                    markerEnd={marker(geometry.style?.endHead, prefix)} />
                : <BoxShapes geometry={geometry} bounds={localBox} prefix={prefix} className={styles.rxBox} />}
              <rect x={localBox.x - 8} y={localBox.y - 8} width={width + 16} height={height + 16} fill="transparent" />
              {!drawing && <text className={styles.rxLabel} y={-13}>{n.label || n.id}</text>}
            </g>
          ) : (
            <g key={n.id} className={cls} data-id={n.id} transform={`translate(${p.x} ${p.y})`} aria-label={`Species ${n.id}`} {...keys}>
              <title>{`${n.kind === "boundary" ? "Boundary species" : "Species"} ${n.id}${n.compartment ? ` in ${n.compartment}` : ""}`}</title>
              {(isSel || (drawing && armed === n.id)) &&
                <rect className={styles.selRing} x={localBox.x - 5} y={localBox.y - 5} width={width + 10} height={height + 10} rx={5} />}
              {drawing ? <BoxShapes geometry={geometry} bounds={localBox} prefix={prefix} className={styles.spCircle} ellipse />
                : <circle className={styles.spCircle} r={R_SP} strokeDasharray={n.kind === "boundary" ? "3 2.5" : undefined} />}
              <rect x={localBox.x - 5} y={localBox.y - 5} width={width + 10} height={height + 10} fill="transparent" />
              {n.annotations.length > 0 && <circle className={styles.annDot} cx={localBox.x + width - 3} cy={localBox.y + 3} r={2.5} />}
              {!drawing && <text className={styles.spLabel} y={29}>{n.label || n.id}</text>}
            </g>
          );
        })}
        <g pointerEvents="none">
          {drawing?.labels.map((label, i) => {
            if (!label.box) return null;
            const { x, y, width, height } = label.box;
            const offset = nodeOffset(label.node);
            const labelDimmed = label.node && dim(label.node, reactions.has(label.node));
            if (label.shapes?.length) {
              return <g key={i} className={labelDimmed ? styles.dim : undefined} transform={`translate(${x + offset.x} ${y + offset.y})`}>
                <Shapes shapes={label.shapes} prefix={prefix} />
              </g>;
            }
            const style = svgStyle(label.style, prefix);
            const anchor = style.textAnchor ?? "middle";
            const vertical = label.style?.verticalAnchor ?? "middle";
            return <text key={i} className={labelDimmed ? `${styles.spLabel} ${styles.dim}` : styles.spLabel}
              x={x + offset.x + (anchor === "start" ? 0 : anchor === "end" ? width : width / 2)}
              y={y + offset.y + (vertical === "top" ? 0 : vertical === "middle" ? height / 2 : height)}
              style={{ ...style, fill: style.stroke ?? style.fill, stroke: "none",
                textAnchor: anchor, dominantBaseline: style.dominantBaseline ?? "central" }}>{label.text}</text>;
          })}
        </g>
      </g>
    </svg>
  );
};

export default Board;
