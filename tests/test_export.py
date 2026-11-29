"""Checks server/features/export.py. Run: python3 tests/test_export.py"""
import base64, io, pathlib, sys, zipfile, xml.etree.ElementTree as ET
ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "server"))
import tellurium_nitro as te
from features import export as X

SRC = "model m\n J1: S1 -> S2; k1*S1\n S1 = 10; S2 = 0; k1 = 0.3\nend\n"
class Ctx:
    source = SRC
    _rr = te.loada(SRC)
    model = lambda s: s._rr
ctx = Ctx()
tc = {"startTime": 0, "endTime": 5, "numberOfPoints": 51, "selections": ["S1", "S2", "J1"]}

# SBML
assert "<sbml" in X.sbml(ctx, {})["sbml"]

# SED-ML: well-formed L1V4, references model.xml, uniform time course matches settings, targets exist
s = X.sedml(ctx, tc)["sedml"]
root = ET.fromstring(s); ns = {"s": X.SEDML_NS}
assert root.get("level") == "1" and root.get("version") == "4"
assert root.find("s:listOfModels/s:model", ns).get("source") == "model.xml"
u = root.find("s:listOfSimulations/s:uniformTimeCourse", ns)
assert (u.get("outputEndTime"), u.get("numberOfSteps")) == ("5.0", "50"), u.attrib
assert len(root.findall(".//s:curve", ns)) == 3
assert "reaction[@id='J1']" in s and "urn:sedml:symbol:time" in s
try:
    import libsedml  # bundled with tellurium_nitro; schema-level check when present
    d = libsedml.readSedMLFromString(s)
    assert d.getNumErrors() == 0, [d.getError(i).getMessage() for i in range(d.getNumErrors())]
    assert d.getLevel() == 1 and d.getVersion() == 4
except ImportError:
    print("libsedml not installed; skipped schema check")
try: X.sedml(ctx, {**tc, "selections": ["nope"]}); raise AssertionError("bad selection accepted")
except ValueError: pass

# OMEX: zip with manifest pointing at both files, model.xml is the SBML
z = zipfile.ZipFile(io.BytesIO(base64.b64decode(X.omex(ctx, tc)["omex"])))
assert set(z.namelist()) == {"manifest.xml", "model.xml", "simulation.sedml"}
man = ET.fromstring(z.read("manifest.xml"))
locs = {c.get("location"): c.get("master") for c in man}
assert locs["./simulation.sedml"] == "true" and "./model.xml" in locs
import libcombine, tempfile, os  # libcombine must find the master SED-ML from the manifest
f = tempfile.NamedTemporaryFile(suffix=".omex", delete=False); f.write(base64.b64decode(X.omex(ctx, tc)["omex"])); f.close()
a = libcombine.CombineArchive(); a.initializeFromArchive(f.name)
assert libcombine.KnownFormats.isFormat("sed-ml", a.getMasterFile().getFormat()); a.cleanUp(); os.unlink(f.name)
ET.fromstring(z.read("model.xml")); ET.fromstring(z.read("simulation.sedml"))

# Python script runs and reproduces the time course shape
code = X.python(ctx, tc)["python"].replace("r.plot(result)", "")
g = {}; exec(code, g)
assert g["result"].shape == (51, 4), g["result"].shape

# Metadata: the reference demo file
demo = (ROOT / "reference/src/IridiumSimulator/MetadataDemo.ant").read_text()
md = X.parse_metadata(demo)
cmds = [(b["command"], b["name"]) for b in md["blocks"]]
assert cmds == [("meta", None), ("simulate", "wt"), ("plot", None), ("output", None), ("simulate", "slow"),
                ("plot", None), ("scan", "sweep"), ("plot", None), ("steadystate", "ss")], cmds
wt = md["blocks"][1]["properties"]; assert wt == {"timestart": 0, "timeend": 20, "points": 200}, wt
p = md["blocks"][2]["properties"]
assert p["y"] == ["A", "B", "C"] and p["gridy"] is True and p["series"]["A"] == {"color": "#1f77b4", "line_width": 3}
assert md["blocks"][6]["properties"]["start"] == 0.05 and md["blocks"][6]["properties"]["spacing"] == "log"
msgs = " | ".join(d["message"] for d in md["diagnostics"])
assert "@bifurcation is not supported" in msgs and "does not start with '@'" in msgs, msgs
# spec 2.0 '=' separators, time_start alias, line+marker identifier
sp = X.parse_metadata("/* @simulate: { time_start = 0, timeend = 50, solver = cvode }\n@plot: { type = line+marker, y = S1 } */")
assert sp["blocks"][0]["properties"] == {"timestart": 0, "timeend": 50, "solver": "cvode"}
assert sp["blocks"][1]["properties"]["type"] == "line+marker"
bad = X.parse_metadata("/* @simulate: { timeend: } */")
assert bad["blocks"] == [] and bad["diagnostics"][0]["severity"] == "error", bad
print("export OK")
