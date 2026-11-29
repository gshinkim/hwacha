"""Resolve SBML Render styles into safe SVG drawing primitives for the pathway board."""
import re

from .pathway_layout import _num, attr, box, child, curve, items, model_of, name

_HEX = re.compile(r"#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?")
_ID = re.compile(r"[A-Za-z_][A-Za-z_0-9]*")
_NUMBER = r"(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?"
_RELATIVE = re.compile(rf"([+-]?{_NUMBER})?([+-]?{_NUMBER})%")
_MATRIX = re.compile(r"[\d.eE,+\-\s]+")
_LIST = re.compile(r"[,\s]+")
_STYLES = {"stroke-width": "strokeWidth", "font-family": "fontFamily", "font-weight": "fontWeight",
           "font-style": "fontStyle", "text-anchor": "textAnchor", "vtext-anchor": "verticalAnchor",
           "fill-rule": "fillRule"}


def _relative(value, total, default="0"):
    value = (value or default).replace(" ", "")
    if value.endswith("%"):
        try:
            return _num(float(value[:-1]) * total / 100)
        except ValueError:
            pass
    match = _RELATIVE.fullmatch(value)
    if match:
        absolute, percentage = match.groups()
        if absolute is None or percentage.startswith(("+", "-")):
            return _num(absolute) + _num(percentage) * total / 100
    return _num(value)


def _transform(el):
    value = attr(el, "transform", "")
    if _MATRIX.fullmatch(value):
        values = list(map(_num, _LIST.split(value.strip())))
        if len(values) == 6:
            return "matrix(" + " ".join(map(str, values)) + ")"


def _sources(layouts, layout):
    global_infos = items(layouts, "listOfGlobalRenderInformation")
    local_infos = items(layout, "listOfRenderInformation") or items(layout, "listOfLocalRenderInformation")
    by_id = {attr(el, "id"): el for el in global_infos + local_infos}
    active = next(iter(local_infos or global_infos), None)
    chain, seen = [], set()
    while active is not None and active not in seen:
        chain.append(active)
        seen.add(active)
        active = by_id.get(attr(active, "referenceRenderInformation", ""))
    return chain


class Renderer:
    def __init__(self, layouts, layout):
        self.sources = _sources(layouts, layout)
        self.colors = {}
        self.gradients = {}
        self.endings = {}
        self.styles = []
        for info in reversed(self.sources):
            self.colors.update((attr(e, "id"), attr(e, "value")) for e in items(info, "listOfColorDefinitions"))
            for definitions, target in (("listOfGradientDefinitions", self.gradients), ("listOfLineEndings", self.endings)):
                target.update((identifier, e) for e in items(info, definitions)
                              if _ID.fullmatch(identifier := attr(e, "id", "")))
        for index, info in enumerate(self.sources):
            for style in items(info, "listOfStyles"):
                ids = set(_LIST.split(attr(style, "idList", "").strip())) - {""}
                roles = set(_LIST.split(attr(style, "roleList", "").strip())) - {""}
                types = set(_LIST.split(attr(style, "typeList", "").strip().upper())) - {""}
                self.styles.append((index, ids, roles, types, child(style, "g")))

    def paint(self, value, gradients=True):
        if value is None:
            return None
        resolved = self.colors.get(value, value)
        if resolved and (resolved == "none" or _HEX.fullmatch(resolved)):
            return resolved
        if gradients and value in self.gradients:
            return {"gradient": value}
        return None

    def group(self, glyph):
        gid = attr(glyph, "id")
        kind = name(glyph.tag).upper()
        role = attr(glyph, "objectRole", attr(glyph, "role", ""))
        candidates = []
        for index, ids, roles, types, group in self.styles:
            score = 3 if gid in ids else 2 if role in roles else 1 if kind in types or "ANY" in types else 0
            if score and group is not None:
                candidates.append(((score, score == 1 and len(types) == 1 and "ANY" not in types, -index), group))
        return max(candidates, key=lambda x: x[0])[1] if candidates else None

    def style(self, el, dimensions, parent=None):
        style = dict(parent or {})
        for key in ("stroke", "fill"):
            color = self.paint(attr(el, key))
            if color is not None:
                style[key] = color
        for key, field in _STYLES.items():
            value = attr(el, key)
            if value is not None:
                style[field] = max(0, _num(value)) if key == "stroke-width" else value
        if attr(el, "stroke-dasharray") is not None:
            values = re.split(r"[\s,]+", attr(el, "stroke-dasharray").strip())
            style["strokeDasharray"] = [max(0, _num(el)) for el in values if el]
        if attr(el, "font-size") is not None:
            style["fontSize"] = max(0, _relative(attr(el, "font-size"), dimensions["height"]))
        for key in ("startHead", "endHead"):
            value = attr(el, key)
            if value in self.endings or value == "none":
                style[key] = value
        return style

    def primitives(self, group, dimensions, inherited=None):
        shapes = list(self._primitives(group, dimensions, inherited))
        transform = _transform(group)
        if transform and shapes:
            return [{"kind": "g", "style": {}, "transform": transform, "children": shapes}]
        return shapes

    def _primitives(self, group, dimensions, inherited=None):
        if group is None:
            return []
        group_style = self.style(group, dimensions, inherited)
        width, height = dimensions["width"], dimensions["height"]
        for el in group:
            kind = name(el.tag)
            content = {"kind": kind, "style": self.style(el, dimensions, group_style)}
            transform = _transform(el)
            if transform:
                content["transform"] = transform

            def x(key, default="0"):
                return _relative(attr(el, key), width, default)

            def y(key, default="0"):
                return _relative(attr(el, key), height, default)

            if kind == "g":
                content["children"] = list(self._primitives(el, dimensions, group_style))
            elif kind == "rectangle":
                rx, ry = x("rx"), y("ry")
                content["attrs"] = {"x": x("x"), "y": y("y"), "width": max(0, x("width", "100%")),
                                    "height": max(0, y("height", "100%")), "rx": max(0, rx or ry), "ry": max(0, ry or rx)}
            elif kind == "ellipse":
                rx, ry = x("rx"), y("ry")
                content["attrs"] = {"cx": x("cx", "50%"), "cy": y("cy", "50%"),
                                    "rx": max(0, rx or ry), "ry": max(0, ry or rx)}
            elif kind in ("polygon", "curve"):
                points = items(el, "listOfElements")
                if not points:
                    continue
                path = []
                for i, point in enumerate(points):
                    px, py = _relative(attr(point, "x"), width), _relative(attr(point, "y"), height)
                    if not i:
                        path.append(f"M{px} {py}")
                    elif attr(point, "basePoint1_x") is not None:
                        controls = [_relative(attr(point, f"basePoint{n}_{axis}"), total)
                                    for n in (1, 2) for axis, total in (("x", width), ("y", height))]
                        path.append("C" + " ".join(map(str, [*controls, px, py])))
                    else:
                        path.append(f"L{px} {py}")
                if kind == "polygon":
                    path.append("Z")
                content["attrs"] = {"d": " ".join(path)}
            elif kind == "text":
                content["attrs"] = {"x": x("x"), "y": y("y")}
                content["text"] = el.text or ""
            else:
                continue
            yield content

    def geometry(self, glyph):
        bounds = box(glyph)
        group = self.group(glyph)
        return {
            **({"box": bounds} if bounds else {}),
            **({"curve": curve(glyph)} if curve(glyph) else {}),
            **({"style": self.style(group, bounds or {"width": 0, "height": 0})} if group is not None else {}),
            **({"shapes": self.primitives(group, bounds)} if bounds and group is not None else {}),
        }

    def definitions(self):
        defs = {}
        for key, el in self.gradients.items():
            radial = name(el.tag) == "radialGradient"
            defaults = ({"cx": "50%", "cy": "50%", "r": "50%", "fx": attr(el, "cx", "50%"), "fy": attr(el, "cy", "50%")}
                        if radial else {"x1": "0%", "y1": "0%", "x2": "100%", "y2": "100%"})
            stops = [s for s in el if name(s.tag) == "stop"] or items(el, "listOfGradientStops")
            defs[key] = {
                "kind": "radial" if radial else "linear",
                "attrs": {k: _relative(attr(el, k), 1, v) for k, v in defaults.items()},
                "spread": attr(el, "spreadMethod", "pad"),
                "stops": [{"offset": _relative(attr(s, "offset"), 1), "color": self.paint(attr(s, "stop-color"), False) or "#000000"}
                          for s in stops],
            }
        return defs

    def markers(self):
        result = {}
        for key, el in self.endings.items():
            bounds = box(el)
            if bounds and bounds["width"] and bounds["height"]:
                group = child(el, "g")
                shapes = self.primitives(group, bounds)
                result[key] = {"box": bounds, "shapes": shapes,
                               "rotate": attr(el, "enableRotationalMapping", "true") not in ("false", "0")}
        return result


def drawing(root, layouts, layout, glyphs, edge_glyphs, edges):
    renderer = Renderer(layouts, layout)
    nodes = {sid: renderer.geometry(glyph) for sid, glyph in glyphs.items()}
    entity_names = {el.get("id"): el.get("name") or el.get("id") for el in model_of(root).iter() if el.get("id")}
    graphic_entities = {attr(g, "id"): sid for sid, g in glyphs.items()}
    labels = []
    for g in items(layout, "listOfTextGlyphs"):
        bounds = box(g)
        origin = attr(g, "originOfText")
        value = attr(g, "text", entity_names.get(origin, origin))
        if bounds and value is not None:
            labels.append({**renderer.geometry(g), "text": value, "node": graphic_entities.get(attr(g, "graphicalObject"))})
    matched = {key: iter(values) for key, values in edge_glyphs.items()}
    edge_geometries = []
    for edge in edges:
        a, b, role = edge["source"], edge["target"], edge["role"]
        key = (a, b, role) if role == "product" else (b, a, role)
        g = next(matched.get(key, iter(())), None)
        edge_geometries.append(renderer.geometry(g) if g is not None else {})
    compartments = [renderer.geometry(g) for g in items(layout, "listOfCompartmentGlyphs") if box(g)]
    background = next((attr(info, "backgroundColor") for info in renderer.sources if attr(info, "backgroundColor")), None)
    return {"nodes": nodes, "edges": edge_geometries, "labels": labels, "compartments": compartments,
            "gradients": renderer.definitions(), "markers": renderer.markers(), "background": renderer.paint(background, False)}
