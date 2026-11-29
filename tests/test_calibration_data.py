"""Checks calib.parseData / calib.suggestMapping with a fake ctx. Run: python3 tests/test_calibration_data.py"""
import base64, io, json, pathlib, sys, zipfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "server"))
from features import HANDLERS
from features.calibration_data import parse_data, suggest_mapping


class RR:
    def getFloatingSpeciesIds(self): return ["S1", "S2", "ATP", "ADP"]
    def getBoundarySpeciesIds(self): return ["X0"]
    def getReactionIds(self): return ["J1"]
    def getGlobalParameterIds(self): return ["k1", "Total"]
    def getAssignmentRuleIds(self): return ("Total",)


class Ctx:
    def __init__(self, rr=RR()): self.rr = rr
    def model(self):
        if self.rr is None: raise RuntimeError("No model loaded.")
        return self.rr


ctx = Ctx()
assert "calib.parseData" in HANDLERS and "calib.suggestMapping" in HANDLERS

# CSV wide, units, sd forms, missing kept
r = parse_data(ctx, {"text": "Time (min),S1 (uM),S1_sd,SD(S2),S2,[ATP] sem\n0,1.0,0.1,0.2,2,\n1,NA,0.1,0.2,3,0.5\n", "filename": "a.csv"})
assert r["layout"] == "wide" and r["timeColumn"] == "Time (min)", r
assert r["rows"][1][1] is None and r["rows"][0][5] is None and len(r["rows"]) == 2, r["rows"]
info = {c["name"]: c for c in r["columnInfo"]}
assert info["Time (min)"]["unit"] == "min" and info["S1 (uM)"]["unit"] == "uM" and info["S1 (uM)"]["base"] == "S1"
assert info["S1_sd"]["role"] == "sd" and info["S1_sd"]["of"] == "S1"
assert info["SD(S2)"]["role"] == "sd" and info["SD(S2)"]["of"] == "S2"
assert info["[ATP] sem"]["role"] == "se" and info["[ATP] sem"]["of"] == "ATP", info["[ATP] sem"]
assert any("1 missing" in n and "S1 (uM)" in n for n in r["notes"]), r["notes"]

# a text cell in a numeric column comes back null (ParsedData rows are numbers or null), with a note
r = parse_data(ctx, {"text": "time,B (mM)\n0,1\n1,abc\n2,3\n"})
assert r["rows"] == [[0.0, 1.0], [1.0, None], [2.0, 3.0]], r["rows"]
assert "Column 'B (mM)': 1 non-numeric value(s) (e.g. \"abc\") treated as missing." in r["notes"], r["notes"]
info = {c["name"]: c for c in r["columnInfo"]}
assert info["B (mM)"]["base"] == "B" and info["B (mM)"]["unit"] == "mM"

# TSV + replicates
r = parse_data(ctx, {"text": "t\tS1_rep1\tS1_rep2\n0\t1\t1.1\n1\t2\t2.2\n", "filename": "a.tsv"})
assert r["timeColumn"] == "t" and [c.get("replicate") for c in r["columnInfo"]] == [None, 1, 2], r["columnInfo"]

# semicolon + decimal comma
r = parse_data(ctx, {"text": "time;S1;S2\n0;1,5;2\n0,5;2,25;-\n"})
assert r["rows"] == [[0.0, 1.5, 2.0], [0.5, 2.25, None]], r["rows"]
assert any("Decimal commas" in n for n in r["notes"]) and any("semicolon" in n for n in r["notes"])

# JSON records and columns
r = parse_data(ctx, {"text": json.dumps([{"time": 0, "S1": 1}, {"time": 1, "S1": None}]), "filename": "d.json"})
assert r["columns"] == ["time", "S1"] and r["rows"] == [[0.0, 1.0], [1.0, None]], r
r = parse_data(ctx, {"text": json.dumps({"time": [0, 1, 2], "S2": [3, 4, 5]})})
assert r["rows"][2] == [2.0, 5.0] and r["timeColumn"] == "time"

# PEtab long
pet = ("observableId\tsimulationConditionId\ttime\tmeasurement\tnoiseParameters\n"
       "obs_S1\tc0\t0\t1.0\t0.1\nobs_S1\tc0\t1\t2.0\t0.1\nobs_S2\tc1\t0\t\t0.1\n")
r = parse_data(ctx, {"text": pet, "filename": "m.tsv"})
assert r["layout"] == "long" and r["long"]["petab"] and r["long"]["observables"] == ["obs_S1", "obs_S2"], r["long"]
assert r["long"]["sdColumn"] == "noiseParameters" and r["long"]["conditionColumn"] == "simulationConditionId"
assert r["rows"][2][3] is None and r["timeColumn"] == "time"

# XLSX built by hand: shared strings, inline numbers, two sheets
def xlsx():
    b = io.BytesIO(); z = zipfile.ZipFile(b, "w")
    ns = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"'
    rns = 'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
    z.writestr("xl/workbook.xml", f'<workbook {ns} {rns}><sheets><sheet name="Notes" sheetId="1" r:id="rId1"/>'
               f'<sheet name="Data" sheetId="2" r:id="rId2"/></sheets></workbook>')
    z.writestr("xl/_rels/workbook.xml.rels", '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
               '<Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="worksheets/sheet2.xml"/></Relationships>')
    z.writestr("xl/sharedStrings.xml", f'<sst {ns}><si><t>time</t></si><si><t>S1 (nM)</t></si><si><t>hello</t></si></sst>')
    z.writestr("xl/worksheets/sheet1.xml", f'<worksheet {ns}><sheetData><row r="1"><c r="A1" t="s"><v>2</v></c></row></sheetData></worksheet>')
    z.writestr("xl/worksheets/sheet2.xml", f'<worksheet {ns}><sheetData>'
               '<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row>'
               '<row r="2"><c r="A2"><v>0</v></c><c r="B2"><v>1.5</v></c></row>'
               '<row r="3"><c r="A3"><v>2</v></c></row></sheetData></worksheet>')
    z.close(); return base64.b64encode(b.getvalue()).decode()
r = parse_data(ctx, {"base64": xlsx(), "filename": "w.xlsx", "sheet": "Data"})
assert r["sheets"] == ["Notes", "Data"] and r["columns"] == ["time", "S1 (nM)"], r
assert r["rows"] == [[0.0, 1.5], [2.0, None]], r["rows"]
assert any("Notes" in n and "Data" in n for n in r["notes"])
assert parse_data(ctx, {"base64": xlsx()})["columns"] == ["hello"]  # default first sheet, sniffed from PK bytes

# XLSX time column formatted hh:mm -> raw day fractions, with a note naming the column
def xlsx_time():
    b = io.BytesIO(); z = zipfile.ZipFile(b, "w")
    ns = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"'
    rns = 'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
    z.writestr("xl/workbook.xml", f'<workbook {ns} {rns}><sheets><sheet name="D" sheetId="1" r:id="rId1"/></sheets></workbook>')
    z.writestr("xl/_rels/workbook.xml.rels", '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
               '<Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>')
    z.writestr("xl/styles.xml", f'<styleSheet {ns}><numFmts count="1"><numFmt numFmtId="164" formatCode="hh:mm"/></numFmts>'
               '<cellXfs count="3"><xf numFmtId="0"/><xf numFmtId="164"/><xf numFmtId="2"/></cellXfs></styleSheet>')
    z.writestr("xl/worksheets/sheet1.xml", f'<worksheet {ns}><sheetData>'
               '<row r="1"><c r="A1" t="inlineStr"><is><t>t</t></is></c><c r="B1" t="inlineStr"><is><t>S1</t></is></c></row>'
               '<row r="2"><c r="A2" s="1"><v>0.0208333333</v></c><c r="B2" s="2"><v>1.5</v></c></row></sheetData></worksheet>')
    z.close(); return base64.b64encode(b.getvalue()).decode()
r = parse_data(ctx, {"base64": xlsx_time(), "filename": "t.xlsx"})
tn = [n for n in r["notes"] if "date/time" in n]
assert len(tn) == 1 and "'t'" in tn[0] and "hh:mm" in tn[0], r["notes"]

# mapping
m = {x["column"]: x for x in suggest_mapping(ctx, {"columns": ["time", "S1", "[S2] (uM)", "atp", "ADP_sd", "total",
                                                               "J1", "AP", "XO", "GFP fluorescence", "zzz"]})["mappings"]}
assert m["time"]["target"] == "time"
assert m["S1"]["target"] == "S1" and m["S1"]["confidence"] == 1.0
assert m["[S2] (uM)"]["target"] == "S2" and m["[S2] (uM)"]["confidence"] == 0.95
assert m["atp"]["target"] == "ATP" and m["atp"]["confidence"] == 0.85
assert m["ADP_sd"]["target"] == "ADP" and "standard deviation" in m["ADP_sd"]["reason"]
assert m["total"]["target"] == "Total" and m["total"]["targetKind"] == "assignment"
assert m["J1"]["targetKind"] == "reaction"
assert m["AP"]["target"] is None and "ATP" in m["AP"]["reason"] and "ADP" in m["AP"]["reason"], m["AP"]  # ambiguous
assert m["XO"]["target"] is None or m["XO"]["confidence"] < 0.7, m["XO"]
assert m["GFP fluorescence"]["target"] is None and m["zzz"]["target"] is None
# columnInfo input + no model
cols = parse_data(ctx, {"text": "time,S1,S1_sd,label\n0,1,0.1,a\n"})["columnInfo"]
mm = suggest_mapping(ctx, {"columns": cols})["mappings"]
assert [x["target"] for x in mm] == ["time", "S1", "S1", None], mm
assert suggest_mapping(ctx, {"columns": ["Total"]})["mappings"][0]["target"] == "Total"
assert suggest_mapping(Ctx(None), {"columns": ["S1"]})["mappings"][0]["target"] is None
print("test_calibration_data: all checks passed")
