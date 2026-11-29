"""Desktop-Iridium export parity: SBML, tellurium_nitro script, SED-ML L1V4, COMBINE archive, and the
@simulate/@scan/@plot metadata parser (AntimonyMetadataSpec 2.0 + MetadataDemo.ant conventions).

Time-course payload shared by python/sedml/omex: {startTime=0, endTime=20, numberOfPoints=200, selections?:[ids]}.
selections default to the floating species. SED-ML targets the SBML produced by export.sbml, so the
archive's model.xml and simulation.sedml always agree.
"""
import base64
import io
import re
import zipfile
from xml.sax.saxutils import escape, quoteattr

from .pathway import export_sbml

SEDML_NS = "http://sed-ml.org/sed-ml/level1/version4"
SBML_FMT = "http://identifiers.org/combine.specifications/sbml"  # unversioned: what libcombine KnownFormats matches
SEDML_FMT = "http://identifiers.org/combine.specifications/sed-ml"
CVODE = "KISAO:0000019"


def _tc(rr, p):
    start, end, n = float(p.get("startTime", 0)), float(p.get("endTime", 20)), int(p.get("numberOfPoints", 200))
    if n < 2 or end <= start:
        raise ValueError("Time course needs numberOfPoints >= 2 and endTime > startTime.")
    sel = [s for s in (p.get("selections") or rr.getFloatingSpeciesIds()) if s != "time"]
    return start, end, n, sel


def sbml(ctx, payload):
    return {"sbml": export_sbml(ctx.model().getSBML(), ctx.source)}


def python(ctx, payload):
    rr = ctx.model()
    start, end, n, sel = _tc(rr, payload)
    src = (ctx.source or "").replace('"""', '\\"\\"\\"')
    cols = ["time"] + [f"[{s}]" if s in rr.getFloatingSpeciesIds() or s in rr.getBoundarySpeciesIds() else s for s in sel]
    code = f'''"""Exported from Hwacha: reproduces the current time course."""
import tellurium_nitro as te

model = """
{src}
"""

r = te.loada(model)
r.timeCourseSelections = {cols!r}
result = r.simulate({start!r}, {end!r}, {n})
r.plot(result)
'''
    return {"python": code}


def _target(rr, s):
    kinds = [(rr.getFloatingSpeciesIds() + rr.getBoundarySpeciesIds(), "listOfSpecies/sbml:species"),
             (rr.getGlobalParameterIds(), "listOfParameters/sbml:parameter"),
             (rr.getReactionIds(), "listOfReactions/sbml:reaction"),
             (rr.getCompartmentIds(), "listOfCompartments/sbml:compartment")]
    for ids, path in kinds:
        if s in ids:
            return f"/sbml:sbml/sbml:model/sbml:{path}[@id='{s}']"
    raise ValueError(f"{s!r} is not a species, parameter, reaction or compartment; SED-ML cannot target it.")


def _sedml(rr, payload, source="model.xml"):
    start, end, n, sel = _tc(rr, payload)
    dgs, curves = [], []
    for i, (var, tgt) in enumerate([("time", None)] + [(s, _target(rr, s)) for s in sel]):
        ref = 'symbol="urn:sedml:symbol:time"' if tgt is None else f"target={quoteattr(tgt)}"
        dgs.append(f'''    <dataGenerator id="dg_{var}" name={quoteattr(var)}>
      <listOfVariables><variable id="v_{var}" {ref} taskReference="task1" modelReference="model1"/></listOfVariables>
      <math xmlns="http://www.w3.org/1998/Math/MathML"><ci>v_{var}</ci></math>
    </dataGenerator>''')
        if i:
            curves.append(f'      <curve id="c_{var}" name={quoteattr(var)} xDataReference="dg_time" '
                          f'yDataReference="dg_{var}" type="points"/>')
    return f'''<?xml version="1.0" encoding="UTF-8"?>
<sedML xmlns="{SEDML_NS}" xmlns:sbml="http://www.sbml.org/sbml/level3/version2/core" level="1" version="4">
  <listOfModels>
    <model id="model1" language="urn:sedml:language:sbml.level-3.version-2" source={quoteattr(source)}/>
  </listOfModels>
  <listOfSimulations>
    <uniformTimeCourse id="sim1" initialTime="{start!r}" outputStartTime="{start!r}" outputEndTime="{end!r}" numberOfSteps="{n - 1}">
      <algorithm kisaoID="{CVODE}"/>
    </uniformTimeCourse>
  </listOfSimulations>
  <listOfTasks>
    <task id="task1" modelReference="model1" simulationReference="sim1"/>
  </listOfTasks>
  <listOfDataGenerators>
{chr(10).join(dgs)}
  </listOfDataGenerators>
  <listOfOutputs>
    <plot2D id="plot1" name="Time course">
      <listOfCurves>
{chr(10).join(curves)}
      </listOfCurves>
    </plot2D>
  </listOfOutputs>
</sedML>
'''


def sedml(ctx, payload):
    return {"sedml": _sedml(ctx.model(), payload)}


def omex(ctx, payload):
    rr = ctx.model()
    manifest = f'''<?xml version="1.0" encoding="UTF-8"?>
<omexManifest xmlns="http://identifiers.org/combine.specifications/omex-manifest">
  <content location="." format="http://identifiers.org/combine.specifications/omex"/>
  <content location="./model.xml" format="{SBML_FMT}"/>
  <content location="./simulation.sedml" format="{SEDML_FMT}" master="true"/>
</omexManifest>
'''
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("manifest.xml", manifest)
        z.writestr("model.xml", export_sbml(rr.getSBML(), ctx.source))
        z.writestr("simulation.sedml", _sedml(rr, payload))
    return {"omex": base64.b64encode(buf.getvalue()).decode("ascii"), "files": ["manifest.xml", "model.xml", "simulation.sedml"]}


# ---------- metadata (@simulate / @scan / @plot ...) ----------

KNOWN = {"simulate", "scan", "plot", "meta", "output", "steadystate"}
_TOKEN = re.compile(r'''\s+|//[^\n]*|"(?P<dq>[^"]*)"|'(?P<sq>[^']*)'|(?P<num>-?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?(?![\w+]))'''
                    r'''|(?P<hex>\#[0-9a-fA-F]{8}|\#[0-9a-fA-F]{6})|(?P<id>[A-Za-z_][\w+]*)|(?P<p>[{}\[\]:=,@])|(?P<bad>.)''')


def _tokens(text):
    out = []
    for m in _TOKEN.finditer(text):
        k = m.lastgroup
        if k is None:
            continue  # whitespace / line comment
        if k == "bad":
            raise ValueError(f"unexpected character {m.group()!r}")
        v = m.group(k)
        if k in ("dq", "sq"):
            k = "str"
        out.append((k, v))
    return out


def _value(t, i):
    k, v = t[i]
    if v == "{" and k == "p":
        return _object(t, i)
    if v == "[" and k == "p":
        items, i = [], i + 1
        while t[i][1] != "]":
            x, i = _value(t, i)
            items.append(x)
            if t[i][1] == ",":
                i += 1
        return items, i + 1
    if k == "num":
        f = float(v)
        return (int(f) if re.fullmatch(r"-?\d+", v) else f), i + 1
    if k == "id" and v.lower() in ("true", "false"):
        return v.lower() == "true", i + 1
    if k in ("str", "id", "hex"):
        return v, i + 1
    raise ValueError(f"unexpected {v!r}")


def _object(t, i):
    obj, i = {}, i + 1  # past '{'
    while t[i][1] != "}":
        key = t[i][1]
        if t[i][0] != "id" or t[i + 1][1] not in (":", "="):
            raise ValueError(f"expected 'key:' near {key!r}")
        obj[key], i = _value(t, i + 2)
        if t[i][1] == ",":
            i += 1
    return obj, i + 1


def _norm(d):
    """time_start and timestart are the same key (spec 3.2); applied to the top level only so series ids survive."""
    return {k.replace("_", "").lower(): v for k, v in d.items()}


def parse_metadata(text):
    blocks, diagnostics = [], []
    for m in re.finditer(r"/\*(.*?)\*/", text, re.S):
        body, line = m.group(1), text.count("\n", 0, m.start()) + 1
        if re.match(r"\s*@(?:sbml-layout|layout)(?=\s)", body):
            continue
        if not body.lstrip().startswith("@"):
            if re.search(r"^\s*@\w+", body, re.M):
                diagnostics.append({"severity": "warning", "line": line,
                                    "message": "Comment contains @commands but does not start with '@', so it is not metadata."})
            continue
        try:
            t, i = _tokens(body), 0
            t.append(("end", ""))
            while t[i][0] != "end":
                if t[i][1] != "@" or t[i + 1][0] != "id":
                    raise ValueError(f"expected '@command' near {t[i][1]!r}")
                cmd, i = t[i + 1][1].lower(), i + 2
                name = None
                if t[i][0] == "id":
                    name, i = t[i][1], i + 1
                if t[i][1] != ":":
                    raise ValueError(f"expected ':' after @{cmd}")
                if t[i + 1][1] != "{":
                    raise ValueError(f"expected '{{' after @{cmd}:")
                obj, i = _object(t, i + 1)
                if cmd not in KNOWN:
                    diagnostics.append({"severity": "warning", "line": line, "message": f"@{cmd} is not supported; skipped."})
                    continue
                blocks.append({"command": cmd, "name": name, "properties": _norm(obj), "line": line})
        except (ValueError, IndexError) as e:
            msg = str(e) if isinstance(e, ValueError) else "unexpected end of block"
            diagnostics.append({"severity": "error", "line": line, "message": f"Metadata block not parsed: {msg}"})
    return {"blocks": blocks, "diagnostics": diagnostics}


def metadata_parse(ctx, payload):
    return parse_metadata(payload.get("text", ctx.source or ""))


HANDLERS = {"export.sbml": sbml, "export.python": python, "export.sedml": sedml, "export.omex": omex,
            "export.metadataParse": metadata_parse}
