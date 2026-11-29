"""SBML Layout geometry and Render styling shared by Pathway and SBML export."""
import base64
import binascii
from collections import defaultdict, deque
import math
import re
import xml.etree.ElementTree as ET

LAYOUT = "http://www.sbml.org/sbml/level3/version1/layout/version1"
RENDER = "http://www.sbml.org/sbml/level3/version1/render/version1"
OLD_LAYOUT = "http://projects.eml.org/bcb/sbml/level2"
OLD_RENDER = "http://projects.eml.org/bcb/sbml/render/level2"
XSI = "http://www.w3.org/2001/XMLSchema-instance"
COMMENT = re.compile(r"/\*\s*@sbml-layout\s+([A-Za-z0-9+/=]+)\s*\*/")

for prefix, uri in (("layout", LAYOUT), ("render", RENDER), ("xsi", XSI),
                    ("math", "http://www.w3.org/1998/Math/MathML"),
                    ("rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#")):
    ET.register_namespace(prefix, uri)

SIDES = {"listOfReactants": "reactant", "listOfProducts": "product", "listOfModifiers": "modifier"}
ROLES = {"reactant": "substrate", "product": "product", "modifier": "modifier"}
LAYOUT_ROLES = {"substrate": "reactant", "sidesubstrate": "reactant", "product": "product",
                "sideproduct": "product", "modifier": "modifier", "activator": "modifier", "inhibitor": "modifier"}


def name(tag):
    return tag.rsplit("}", 1)[-1]


def attr(el, key, default=None):
    if el is None:
        return default
    return next((v for k, v in el.attrib.items() if name(k) == key), default)


def child(el, key):
    return next((e for e in el if name(e.tag) == key), None) if el is not None else None


def items(el, key):
    container = child(el, key)
    return list(container) if container is not None else []


def model_of(root):
    return child(root, "model")


def _element(parent, tag, namespace=LAYOUT, **attrs):
    return ET.SubElement(parent, f"{{{namespace}}}{tag}",
                         {f"{{{namespace}}}{k}": str(v) for k, v in attrs.items()})


def _container(parent, tag):
    existing = child(parent, tag)
    return existing if existing is not None else _element(parent, tag)


def _layout_list(model):
    for parent in (model, child(model, "annotation")):
        for uri in (LAYOUT, OLD_LAYOUT):
            result = parent.find(f"{{{uri}}}listOfLayouts") if parent is not None else None
            if result is not None:
                return result


def _encode(layouts):
    content = base64.b64encode(ET.tostring(layouts, encoding="utf-8")).decode("ascii")
    return f"/* @sbml-layout {content} */"


def _stored(source):
    match = COMMENT.search(source or "")
    if match:
        try:
            layouts = ET.fromstring(base64.b64decode(match.group(1), validate=True))
            if layouts.tag in {f"{{{uri}}}listOfLayouts" for uri in (LAYOUT, OLD_LAYOUT)}:
                return layouts
        except (ET.ParseError, binascii.Error, ValueError):
            pass


def preserve(source, sbml):
    layouts = _layout_list(model_of(ET.fromstring(sbml)))
    if layouts is None or child(layouts, "layout") is None:
        return source
    return source.rstrip() + "\n\n" + _encode(layouts) + "\n"


def rename_species(source, old, new):
    layouts = _stored(source)
    if layouts is None:
        return source
    for el in layouts.iter():
        keys = ("species",) if name(el.tag) == "speciesGlyph" else ("originOfText",)
        for key in el.attrib:
            if name(key) in keys and el.attrib[key] == old:
                el.set(key, new)
    return COMMENT.sub(lambda _: _encode(layouts), source, count=1)


def _upgrade(el):
    """Move the Level 2 annotation form to the Level 3 package namespaces."""
    if el.tag.startswith(("{"+OLD_LAYOUT+"}", "{"+OLD_RENDER+"}")):
        uri = LAYOUT if el.tag.startswith("{"+OLD_LAYOUT+"}") else RENDER
        el.tag = f"{{{uri}}}{name(el.tag)}"
        for k in list(el.attrib):
            if k not in {"metaid", "sboTerm"} and (
                not k.startswith("{") or k.startswith(("{"+OLD_LAYOUT+"}", "{"+OLD_RENDER+"}"))
            ):
                el.set(f"{{{uri}}}{name(k)}", el.attrib.pop(k))
    role = f"{{{OLD_RENDER}}}objectRole"
    if role in el.attrib:
        el.set(f"{{{RENDER}}}objectRole", el.attrib.pop(role))
    xsi_type = f"{{{XSI}}}type"
    if xsi_type in el.attrib:
        el.set(xsi_type, el.attrib[xsi_type].rsplit(":", 1)[-1])
    for sub in list(el):
        _upgrade(sub)
        if name(sub.tag) == "annotation":
            for entry in list(sub):
                if entry.tag.startswith(f"{{{RENDER}}}listOf"):
                    sub.remove(entry)
                    el.append(entry)
            if not len(sub):
                el.remove(sub)


def _num(v, default=0.0):
    try:
        f = float(v)
        return f if math.isfinite(f) else default
    except (TypeError, ValueError):
        return default


def _point(el):
    return {"x": _num(attr(el, "x")), "y": _num(attr(el, "y"))}


def box(el):
    bbox = child(el, "boundingBox")
    if bbox is None:
        return None
    dims = child(bbox, "dimensions")
    width, height = max(0, _num(attr(dims, "width"))), max(0, _num(attr(dims, "height")))
    return {**_point(child(bbox, "position")), "width": width, "height": height}


def _center(bounds):
    return {"x": bounds["x"] + bounds["width"] / 2, "y": bounds["y"] + bounds["height"] / 2}


def _set_xy(point, x, y):
    point.set(f"{{{LAYOUT}}}x", str(x))
    point.set(f"{{{LAYOUT}}}y", str(y))


def _box_at(glyph, x, y, width, height):
    bbox = _element(glyph, "boundingBox")
    glyph.remove(bbox)
    glyph.insert(0, bbox)
    _element(bbox, "position", x=x, y=y)
    _element(bbox, "dimensions", width=width, height=height)


def _move_box(glyph, dx, dy):
    position = child(child(glyph, "boundingBox"), "position")
    if position is not None:
        p = _point(position)
        _set_xy(position, p["x"] + dx, p["y"] + dy)


def curve(glyph):
    return [{name(el.tag): _point(el) for el in segment
             if name(el.tag) in {"start", "end", "basePoint1", "basePoint2"}}
            for segment in items(child(glyph, "curve"), "listOfCurveSegments")
            if child(segment, "start") is not None and child(segment, "end") is not None]


def _curve_center(segments):
    ends = [p for s in segments for p in (s["start"], s["end"])]
    return {k: (min(p[k] for p in ends) + max(p[k] for p in ends)) / 2 for k in ("x", "y")}


def _move_curve(glyph, start, end):
    segments = items(child(glyph, "curve"), "listOfCurveSegments")
    for i, segment in enumerate(segments):
        for key, step in (("start", 0), ("basePoint1", 1/3), ("basePoint2", 2/3), ("end", 1)):
            el = child(segment, key)
            if el is None:
                continue
            t = (i + step) / len(segments)
            p = _point(el)
            delta = {k: (1 - t) * start[k] + t * end[k] for k in ("x", "y")}
            _set_xy(el, p["x"] + delta["x"], p["y"] + delta["y"])


def _zero():
    return {"x": 0, "y": 0}


def _references(reactions):
    refs = defaultdict(deque)
    for rid, reaction in reactions.items():
        for lst in reaction:
            role = SIDES.get(name(lst.tag))
            if role:
                for ref in lst:
                    refs[rid, ref.get("species"), role].append(ref)
    return refs


def _auto_positions(species, reactions, refs):
    """Layer each connected group left to right, ignoring edges that would make a cycle."""
    sides = {r: ([], []) for r in reactions}
    for rid, sid, role in refs:
        if sid in species and role in ("reactant", "product"):
            sides[rid][role == "product"].append(sid)
    out, inc = {s: {} for s in species}, {s: {} for s in species}
    for reactants, products in sides.values():
        for a in reactants:
            for b in products:
                if a != b:
                    out[a][b] = None
                    inc[b][a] = None
    level, pos = dict.fromkeys(species, 0), {}
    unseen = set(species)
    top = 80
    for sid in species:
        if sid not in unseen:
            continue
        unseen.remove(sid)
        group = [sid]
        for s in group:
            for n in (*out[s], *inc[s]):
                if n in unseen:
                    unseen.remove(n)
                    group.append(n)
        # Prefer sources, then remove a node with the most remaining outgoing edges to break cycles.
        pending = set(group)
        columns = defaultdict(list)
        sources = deque(s for s in group if not inc[s])
        indegree = {s: len(inc[s]) for s in group}
        while pending:
            s = sources.popleft() if sources else min(pending, key=lambda n: (-len(out[n]), n))
            pending.remove(s)
            columns[level[s]].append(s)
            for n in out[s]:
                if n not in pending:
                    continue
                level[n] = max(level[n], level[s] + 1)
                indegree[n] -= 1
                if not indegree[n]:
                    sources.append(n)
        rows = max(map(len, columns.values()))
        for column, entries in columns.items():
            for i, s in enumerate(sorted(entries)):
                pos[s] = {"x": 120 + 164 * column, "y": top + 96 * (i + (rows - len(entries)) / 2)}
        top += 96 * rows + 76
    stacks = defaultdict(list)
    for r, (reactants, products) in sides.items():
        a, b = [level[s] for s in reactants], [level[s] for s in products]
        column = (min(a) + max(b)) / 2 if a and b else max(a) + .5 if a else min(b) - .5 if b else 0
        ys = [pos[s]["y"] for s in reactants + products]
        x, y = 120 + 164 * column, sum(ys) / len(ys) if ys else top
        if a and b and len(set(reactants + products)) == 1:
            y += 46
        pos[r] = {"x": x, "y": y}
        stacks[round(x / 160), round(y / 40)].append(r)
    for entries in stacks.values():
        for i, rid in enumerate(sorted(entries)):
            pos[rid]["y"] += (i - (len(entries) - 1) / 2) * 34
    return pos


def _line(glyph, a, b, rank, count):
    dx, dy = b["x"] - a["x"], b["y"] - a["y"]
    length = math.hypot(dx, dy) or 1
    ux, uy = dx / length, dy / length
    offset = (rank - (count - 1) / 2) * 7

    def inset(bounds):
        if not (bounds["width"] and bounds["height"]):
            return 0
        return 1 / (math.hypot(2 * ux / bounds["width"], 2 * uy / bounds["height"]) or 1)

    start = {"x": a["x"] + ux * (inset(a) + 1.5) - uy * offset,
             "y": a["y"] + uy * (inset(a) + 1.5) + ux * offset}
    end = {"x": b["x"] - ux * (inset(b) + 3.5) - uy * offset,
           "y": b["y"] - uy * (inset(b) + 3.5) + ux * offset}
    path = _container(_container(glyph, "curve"), "listOfCurveSegments")
    segment = _element(path, "curveSegment")
    segment.set(f"{{{XSI}}}type", "LineSegment")
    _element(segment, "start", **start)
    _element(segment, "end", **end)


def _default_render(layouts, layout, identifier, glyphs):
    if not glyphs:
        return
    parent = child(layout, "listOfRenderInformation")
    if parent is None:
        parent = child(layout, "listOfLocalRenderInformation")
    if parent is None:
        parent = _element(layout, "listOfRenderInformation", RENDER)
    info = child(parent, "renderInformation")
    if info is None:
        global_info = child(child(layouts, "listOfGlobalRenderInformation"), "renderInformation")
        inherited = attr(global_info, "id")
        attrs = {"referenceRenderInformation": inherited} if inherited else {}
        info = _element(parent, "renderInformation", RENDER, id=identifier("render"), **attrs)
    styles = child(info, "listOfStyles")
    if styles is None:
        styles = _element(info, "listOfStyles", RENDER)
    endings = child(info, "listOfLineEndings")
    if endings is None:
        endings = _element(info, "listOfLineEndings", RENDER)
        info.remove(endings)
        info.insert(list(info).index(styles), endings)
    arrow = identifier("arrow")
    marker = _element(endings, "lineEnding", RENDER, id=arrow)
    _box_at(marker, -8, -4, 8, 8)
    group = _element(marker, "g", RENDER)
    line = _element(group, "curve", RENDER, stroke="#637084", **{"stroke-width": "1.5"})
    points = _element(line, "listOfElements", RENDER)
    for x, y in ((0, 0), (8, 4), (0, 8)):
        point = _element(points, "element", RENDER, x=x, y=y)
        point.set(f"{{{XSI}}}type", "RenderPoint")
    for kind, ids in glyphs.items():
        if not ids:
            continue
        style = _element(styles, "style", RENDER, id=identifier(kind + "_style"), idList=" ".join(ids))
        group = _element(style, "g", RENDER)
        if kind == "reaction":
            _element(group, "rectangle", RENDER, x=0, y=0, width="100%", height="100%",
                     rx=1, ry=1, fill="#344054")
        elif kind in ("species", "boundary", "compartment"):
            attrs = {"stroke-dasharray": "3, 2"} if kind == "boundary" else {}
            fill = "none" if kind == "compartment" else "#f7f9fc"
            _element(group, "ellipse", RENDER, cx="50%", cy="50%", rx="50%", ry="50%",
                     fill=fill, stroke="#69788a", **{"stroke-width": "1.5", **attrs})
        elif kind.endswith("_text") or kind == "text":
            _element_value(group, **{"stroke": "#344054", "font-family": "monospace",
                                     "font-size": 9.5 if kind == "reaction_text" else 11,
                                     "text-anchor": "middle", "vtext-anchor": "middle" if kind == "text" else "bottom"})
        elif kind == "reaction_curve":
            _element_value(group, stroke="#637084", **{"stroke-width": "1.4"})
        else:
            attrs = {"stroke-dasharray": "3, 3"} if kind == "modifier" else {"endHead": arrow}
            _element_value(group, stroke="#637084", **{"stroke-width": "1.4", **attrs})


def _element_value(el, **attrs):
    for k, v in attrs.items():
        el.set(f"{{{RENDER}}}{k}", str(v))


def prepare(root, source, overrides):
    """Return a complete Layout package and its first drawing, in the current model's IDs."""
    model = model_of(root)
    species = {s.get("id"): s for s in items(model, "listOfSpecies")}
    reactions = {r.get("id"): r for r in items(model, "listOfReactions")}
    compartments = {c.get("id") for c in items(model, "listOfCompartments")}
    layouts = _stored(source)
    if layouts is None:
        layouts = _layout_list(model)
    if layouts is None:
        layouts = ET.Element(f"{{{LAYOUT}}}listOfLayouts")
    _upgrade(layouts)
    layout = child(layouts, "layout")
    used = {attr(el, "id") for el in layouts.iter()} | {el.get("id") for el in root.iter()}

    def identifier(label):
        base = "_hwacha_" + label
        new, i = base, 1
        while new in used:
            i += 1
            new = f"{base}_{i}"
        used.add(new)
        return new

    generated = defaultdict(list)
    if layout is None:
        layout = _element(layouts, "layout", id=identifier("layout"))
    has_render = any(e.tag == f"{{{RENDER}}}renderInformation" for parent in (layouts, layout)
                     for element in parent if name(element.tag) in {
                         "listOfRenderInformation", "listOfLocalRenderInformation", "listOfGlobalRenderInformation"}
                     for e in element)
    refs = _references(reactions)
    refs_by_reaction = defaultdict(list)
    for key in refs:
        refs_by_reaction[key[0]].append(key)
    positions = _auto_positions(species, reactions, refs)
    glyphs, centers, original, moved, species_ids, added = {}, {}, {}, {}, {}, set()
    for kind, values in (("Species", species), ("Reaction", reactions)):
        list_name = f"listOf{kind}Glyphs"
        parent = child(layout, list_name)
        for glyph in items(layout, list_name):
            sid, gid = attr(glyph, kind.lower()), attr(glyph, "id")
            if sid in values and gid:
                glyphs.setdefault(sid, glyph)
                if kind == "Species":
                    species_ids[gid] = sid
            else:
                parent.remove(glyph)
        for sid, entity in values.items():
            glyph = glyphs.get(sid)
            node_kind = ("boundary" if entity.get("boundaryCondition") == "true" else "species") if kind == "Species" else "reaction"
            width = 26 if kind == "Species" else 9
            if glyph is None:
                gid = identifier(sid + "_glyph")
                glyph = _element(_container(layout, list_name), kind.lower()+"Glyph", id=gid, **{kind.lower(): sid})
                glyphs[sid] = glyph
                if kind == "Species":
                    species_ids[gid] = sid
                added.add(sid)
            gid = attr(glyph, "id")
            bounds, segments = box(glyph), curve(glyph)
            if sid in added or not has_render:
                generated["reaction_curve" if segments and kind == "Reaction" else node_kind].append(gid)
            if bounds is None or (segments and not (bounds["width"] or bounds["height"])):
                center = _curve_center(segments) if segments else positions[sid]
            else:
                center = _center(bounds)
            desired = overrides.get(sid)
            if not isinstance(desired, dict):
                desired = {}
            target = {k: _num(desired.get(k), center[k]) for k in ("x", "y")}
            delta = {k: target[k] - center[k] for k in ("x", "y")}
            original[sid], moved[gid] = center, delta
            if bounds is None and not segments:
                _box_at(glyph, center["x"] - width / 2, center["y"] - width / 2, width, width)
            _move_box(glyph, delta["x"], delta["y"])
            _move_curve(glyph, delta, delta)
            bounds = box(glyph) or {"width": 0, "height": 0}
            centers[sid] = {**target, "width": bounds["width"], "height": bounds["height"]}

    edge_glyphs = defaultdict(list)
    for rid in reactions:
        glyph = glyphs[rid]
        list_name = "listOfSpeciesReferenceGlyphs"
        parent = child(glyph, list_name)
        seen = defaultdict(int)
        for srg in items(glyph, list_name):
            sgid = attr(srg, "speciesGlyph")
            sid = species_ids.get(sgid)
            role = LAYOUT_ROLES.get(attr(srg, "role"))
            if role is None:
                link = attr(srg, "speciesReference")
                role = next((role for role in SIDES.values()
                             if link and any(ref.get("id") == link for ref in refs.get((rid, sid, role), ()))), None)
                role = role or next((role for role in SIDES.values() if (rid, sid, role) in refs), None)
            key = (rid, sid, role)
            candidates = refs.get(key, ())
            i = seen[key]
            if i >= len(candidates):
                parent.remove(srg)
                continue
            if not attr(srg, "id"):
                srg.set(f"{{{LAYOUT}}}id", identifier(rid + "_" + sid + "_edge"))
            seen[key] += 1
            srg.attrib.pop(f"{{{LAYOUT}}}speciesReference", None)
            if candidates[i].get("id"):
                srg.set(f"{{{LAYOUT}}}speciesReference", candidates[i].get("id"))
            if not attr(srg, "role") or attr(srg, "role") == "undefined":
                srg.set(f"{{{LAYOUT}}}role", ROLES[role])
            segments = curve(srg)
            if segments:
                a, b = segments[0]["start"], segments[-1]["end"]
                rx, sp = original[rid], original[sid]
                distance = lambda x, y: math.hypot(x["x"] - y["x"], x["y"] - y["y"])
                starts_at_species = distance(a, sp) + distance(b, rx) <= distance(b, sp) + distance(a, rx)
                da, db = moved.get(sgid, _zero()), moved[attr(glyph, "id")]
                _move_curve(srg, da if starts_at_species else db, db if starts_at_species else da)
            if not has_render:
                generated[role].append(attr(srg, "id"))
            edge_glyphs[key].append(srg)

        related = defaultdict(list)
        for key in refs_by_reaction[rid]:
            if key[1] in species:
                related[key[1]].extend(key for _ in refs[key])
        for sid, keys in related.items():
            seen.clear()
            for i, key in enumerate(keys):
                role = key[2]
                index = seen[key]
                seen[key] += 1
                if index < len(edge_glyphs[key]):
                    srg = edge_glyphs[key][index]
                else:
                    gid = identifier(rid + "_" + sid + "_edge")
                    srg = _element(_container(glyph, list_name), "speciesReferenceGlyph", id=gid,
                                   speciesGlyph=attr(glyphs[sid], "id"), role=ROLES[role])
                    if refs[key][index].get("id"):
                        srg.set(f"{{{LAYOUT}}}speciesReference", refs[key][index].get("id"))
                    generated[role].append(gid)
                    edge_glyphs[key].append(srg)
                if not curve(srg):
                    a, b = centers[sid], centers[rid]
                    _line(srg, b if role == "product" else a, a if role == "product" else b, i, len(keys))

    all_objects = {attr(g, "id") for g in glyphs.values()} | set(species_ids)
    comp_parent = child(layout, "listOfCompartmentGlyphs")
    for c in items(layout, "listOfCompartmentGlyphs"):
        if attr(c, "compartment") in compartments or not attr(c, "compartment"):
            all_objects.add(attr(c, "id"))
            if not has_render and attr(c, "id"):
                generated["compartment"].append(attr(c, "id"))
        else:
            comp_parent.remove(c)
    for lst in ("listOfAdditionalGraphicalObjects", "listOfGeneralGlyphs"):
        all_objects.update(attr(g, "id") for g in items(layout, lst))
    label_parent = child(layout, "listOfTextGlyphs")
    for glyph in items(layout, "listOfTextGlyphs"):
        linked = attr(glyph, "graphicalObject")
        if linked and linked not in all_objects:
            label_parent.remove(glyph)
        else:
            delta = moved.get(linked, _zero())
            _move_box(glyph, delta["x"], delta["y"])
            if not has_render and attr(glyph, "id"):
                generated["text"].append(attr(glyph, "id"))

    for sid in sorted(added):
        glyph = glyphs[sid]
        is_rx = sid in reactions
        gid = identifier(sid + "_text")
        label = _element(_container(layout, "listOfTextGlyphs"), "textGlyph", id=gid,
                         graphicalObject=attr(glyph, "id"), originOfText=sid)
        p = centers[sid]
        _box_at(label, p["x"] - 45, p["y"] - 26 if is_rx else p["y"] + 16, 90, 13)
        generated["reaction_text" if is_rx else "species_text"].append(gid)

    _default_render(layouts, layout, identifier, generated)
    if child(layout, "dimensions") is None:
        width = max((p["x"] + p["width"] / 2 + 50 for p in centers.values()), default=100)
        height = max((p["y"] + p["height"] / 2 + 50 for p in centers.values()), default=100)
        layout.insert(0, ET.Element(f"{{{LAYOUT}}}dimensions", {f"{{{LAYOUT}}}width": str(max(1, width)),
                                                            f"{{{LAYOUT}}}height": str(max(1, height))}))
    for el in layout.iter():
        for sub in list(el):
            if name(sub.tag).startswith("listOf") and not len(sub):
                el.remove(sub)
    # Layout children occur in SBML's package order, even when editing an imported partial layout.
    order = ["notes", "annotation", "dimensions", "listOfCompartmentGlyphs", "listOfSpeciesGlyphs",
             "listOfReactionGlyphs", "listOfTextGlyphs", "listOfAdditionalGraphicalObjects"]
    layout[:] = sorted(layout, key=lambda el: order.index(name(el.tag)) if name(el.tag) in order else len(order))
    return layouts, layout, glyphs, centers, edge_glyphs


def write_sbml(root, layouts):
    model = model_of(root)
    for existing in list(model):
        if existing.tag == f"{{{LAYOUT}}}listOfLayouts":
            model.remove(existing)
    model.append(layouts)
    root.set(f"{{{LAYOUT}}}required", "false")
    if any(el.tag.startswith(f"{{{RENDER}}}") for el in layouts.iter()):
        root.set(f"{{{RENDER}}}required", "false")
    # Keep the core namespace as the default for clipboard consumers and external editors.
    core = root.tag.split("}")[0][1:]
    ET.register_namespace("", core)
    return ET.tostring(root, encoding="unicode", xml_declaration=True)
