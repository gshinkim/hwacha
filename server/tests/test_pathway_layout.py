"""Exercise the SBML drawing through Pathway, editing, and the public export handler."""
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import tellurium_nitro as te
from features import export, pathway
from features.pathway_layout import LAYOUT, RENDER, preserve
from mcp_server import Server

# SBML fixtures from PathwayAnnotator crates/sbml-io/tests/data (MIT OR Apache-2.0).
FIXTURES = Path(__file__).resolve().parent / "data"


class Context:
    def __init__(self, source):
        self.source = source

    def model(self):
        return te.loada(self.source)


def diagram(source):
    return pathway.graph(Context(source), {})


def positions(graph):
    return {n["id"]: (n["x"], n["y"]) for n in graph["nodes"]}


def load_sbml(sbml):
    return preserve(te.sbmlToAntimony(sbml), sbml)


def exported_drawing(source):
    sbml = export.sbml(Context(source), {})["sbml"]
    root = ET.fromstring(sbml)
    assert root.get(f"{{{LAYOUT}}}required") == "false"
    assert root.get(f"{{{RENDER}}}required") == "false"
    assert root.find(f".//{{{LAYOUT}}}listOfLayouts/{{{LAYOUT}}}layout") is not None
    assert root.find(f".//{{{RENDER}}}renderInformation") is not None
    return diagram(load_sbml(sbml))


@pytest.mark.parametrize("fixture", ["render-l3v1.xml", "render-l2v4.xml"])
def test_import_move_and_export_styled_layout(fixture):
    source = load_sbml((FIXTURES / fixture).read_text())
    before = diagram(source)
    assert positions(before) == {"S": (50, 135), "P": (330, 135), "E": (190, 35), "J0": (190, 135)}
    drawing = before["drawing"]
    assert drawing["nodes"]["S"]["box"] == {"x": 20, "y": 120, "width": 60, "height": 30}
    shape = drawing["nodes"]["S"]["shapes"][0]
    assert shape["kind"] == "rectangle"
    assert shape["style"]["fill"] == "#eef6ff"
    assert shape["style"]["fontWeight"] == "bold"
    assert shape["style"]["strokeDasharray"] == [5, 4]
    assert drawing["nodes"]["P"]["shapes"][0]["style"]["fill"] == {"gradient": "lin"}
    assert "C" in drawing["nodes"]["P"]["shapes"][0]["attrs"]["d"]
    assert drawing["edges"][2]["style"]["endHead"] == "dot"
    assert drawing["background"] == "#F8F9FAFF"
    assert drawing["compartments"]
    assert any(label["text"] == "A note" for label in drawing["labels"])

    edited = pathway.apply_ops(source, [{"op": "setLayout", "positions": {"S": {"x": 70, "y": 180}}}])
    current = diagram(edited)
    assert positions(current)["S"] == (70, 180)
    edge = current["drawing"]["edges"][0]["curve"][0]
    assert edge == {"start": {"x": 190, "y": 135}, "end": {"x": 70, "y": 180}}
    label = next(label for label in current["drawing"]["labels"] if label["node"] == "S")
    assert (label["box"]["x"], label["box"]["y"]) == (40, 165)
    assert exported_drawing(edited) == current


def test_layout_only_keeps_cubic_curves_and_gets_render_defaults():
    source = load_sbml((FIXTURES / "layout-l3v1.xml").read_text())
    current = diagram(source)
    assert positions(current)["Glc"] == (50, 35)
    assert "basePoint1" in current["drawing"]["edges"][0]["curve"][0]
    assert current["drawing"]["nodes"]["Glc"]["shapes"][0]["kind"] == "ellipse"
    assert exported_drawing(source) == current


def test_generated_drawing_round_trips_without_opening_pathway():
    source = "J: A -> B; k*A; A = 1; B = 0; k = 0.2"
    graph = exported_drawing(source)
    assert positions(graph)["A"][0] < positions(graph)["J"][0] < positions(graph)["B"][0]
    assert graph == diagram(source)


def test_generated_self_reaction_and_boundary_styles():
    source = "J: A -> A; k*A; A = 1; k = 0.2; const A"
    graph = exported_drawing(source)
    assert positions(graph)["A"] != positions(graph)["J"]
    assert graph["drawing"]["nodes"]["A"]["shapes"][0]["style"]["strokeDasharray"] == [3, 2]
    assert all(g["curve"][0]["start"] != g["curve"][0]["end"] for g in graph["drawing"]["edges"])


def test_mcp_load_preserves_styled_layout():
    server = Server(FIXTURES)
    server.t_load({"path": "render-l3v1.xml"}, None)
    graph = diagram(server.t_get({}, None)["antimony"])
    assert positions(graph)["S"] == (50, 135)
    assert graph["drawing"]["nodes"]["S"]["shapes"][0]["style"]["fill"] == "#eef6ff"


def test_import_applies_top_level_render_group_transform():
    root = ET.fromstring((FIXTURES / "render-l3v1.xml").read_text())
    group = root.find(f".//{{{RENDER}}}style[@{{{RENDER}}}id='species']/{{{RENDER}}}g")
    group.set(f"{{{RENDER}}}transform", "1, 0, 0, 1, 8, 6")
    source = load_sbml(ET.tostring(root, encoding="unicode"))
    shape = diagram(source)["drawing"]["nodes"]["S"]["shapes"][0]
    assert shape["transform"] == "matrix(1.0 0.0 0.0 1.0 8.0 6.0)"
    assert shape["children"][0]["kind"] == "rectangle"
