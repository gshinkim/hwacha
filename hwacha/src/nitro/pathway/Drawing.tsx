import type { CSSProperties } from "react";
import type { Box, CurveSegment, Geometry, Paint, Pos, RenderShape, RenderStyle } from "./logic";

export const paint = (color: Paint | undefined, prefix: string) => typeof color === "object"
  ? `url(#${prefix}-gradient-${color.gradient})` : color;

export const svgStyle = (style: RenderStyle | undefined, prefix: string): CSSProperties => {
  const { fill, stroke, strokeWidth, strokeDasharray, fontFamily, fontSize, fontWeight, fontStyle,
    textAnchor, verticalAnchor, fillRule } = style ?? {};
  const baselines = { top: "hanging", middle: "central", bottom: "auto", baseline: "alphabetic" } as const;
  return {
    fill: paint(fill, prefix), stroke: paint(stroke, prefix), strokeWidth, strokeDasharray: strokeDasharray?.join(" "),
    fontFamily, fontSize, fontWeight: fontWeight as CSSProperties["fontWeight"], fontStyle: fontStyle as CSSProperties["fontStyle"],
    textAnchor: textAnchor as CSSProperties["textAnchor"], fillRule: fillRule as CSSProperties["fillRule"],
    dominantBaseline: baselines[verticalAnchor as keyof typeof baselines],
  };
};

export const marker = (id: string | undefined, prefix: string) => id && id !== "none"
  ? `url(#${prefix}-marker-${id})` : undefined;

export const Shapes = ({ shapes, prefix }: { shapes: RenderShape[]; prefix: string }) => shapes.map((shape, i) => {
  const attrs = { ...shape.attrs, transform: shape.transform, style: svgStyle(shape.style, prefix) };
  switch (shape.kind) {
    case "g": return <g key={i} {...attrs}><Shapes shapes={shape.children ?? []} prefix={prefix} /></g>;
    case "rectangle": return <rect key={i} {...attrs} />;
    case "ellipse": return <ellipse key={i} {...attrs} />;
    case "polygon": return <path key={i} {...attrs} />;
    case "curve": return <path key={i} fill="none" {...attrs}
      markerStart={marker(shape.style.startHead, prefix)} markerEnd={marker(shape.style.endHead, prefix)} />;
    case "text": return <text key={i} {...attrs} style={{ ...attrs.style, fill: attrs.style.stroke ?? attrs.style.fill, stroke: "none" }}>{shape.text}</text>;
  }
});

const zero = { x: 0, y: 0 };
export const curvePath = (curve: CurveSegment[], start = zero, end = start) => {
  const point = (p: Pos, i: number) => {
    const t = i / curve.length;
    return `${p.x + start.x * (1 - t) + end.x * t} ${p.y + start.y * (1 - t) + end.y * t}`;
  };
  let prior: Pos | undefined;
  return curve.map((segment, i) => {
    const { start, end, basePoint1, basePoint2 } = segment;
    const move = prior?.x === start.x && prior?.y === start.y ? "" : `M${point(start, i)} `;
    prior = end;
    const arc = basePoint1 && basePoint2
      ? `C${point(basePoint1, i + 1 / 3)} ${point(basePoint2, i + 2 / 3)}`
      : "L";
    return `${move}${arc} ${point(end, i + 1)}`;
  }).join(" ");
};

const distance = (a: Pos, b: Pos) => Math.hypot(a.x - b.x, a.y - b.y);

export const edgePath = (segments: CurveSegment[], source: Pos, target: Pos, from: Pos, to: Pos) => {
  const a = segments[0].start;
  const b = segments[segments.length - 1].end;
  const sourceFirst = distance(a, source) + distance(b, target) <= distance(b, source) + distance(a, target);
  const da = { x: from.x - source.x, y: from.y - source.y };
  const db = { x: to.x - target.x, y: to.y - target.y };
  return curvePath(segments, sourceFirst ? da : db, sourceFirst ? db : da);
};

export const BoxShapes = ({ geometry, bounds, prefix, className, ellipse }: {
  geometry?: Geometry; bounds: Box; prefix: string; className?: string; ellipse?: boolean;
}) => {
  const { x, y, width, height } = bounds;
  if (geometry?.shapes?.length) {
    return <g transform={`translate(${x} ${y})`}><Shapes shapes={geometry.shapes} prefix={prefix} /></g>;
  }
  const style = svgStyle(geometry?.style, prefix);
  return ellipse
    ? <ellipse className={className} cx={x + width / 2} cy={y + height / 2} rx={width / 2} ry={height / 2} style={style} />
    : <rect className={className} x={x} y={y} width={width} height={height} rx={1} style={style} />;
};
