"""Calibration data ingestion: calib.parseData (CSV/TSV/semicolon+decimal-comma/JSON/PEtab/XLSX) and
calib.suggestMapping (column -> model id). Values are never dropped or altered: missing cells become null and
are reported in notes. XLSX is read with zipfile + xml.etree because openpyxl is not available."""
import base64
import csv
import difflib
import io
import json
import math
import re
import zipfile
import xml.etree.ElementTree as ET

MISSING = {"", "na", "n/a", "nan", "null", "none", "-", ".", "#n/a", "#value!", "#div/0!", "?", "missing"}
TIME_NAMES = {"time": None, "t": None, "times": None, "timepoint": None, "time_point": None, "time point": None,
              "hours": "h", "hour": "h", "hrs": "h", "hr": "h", "h": "h", "min": "min", "mins": "min",
              "minutes": "min", "minute": "min", "sec": "s", "secs": "s", "seconds": "s", "s": "s",
              "days": "d", "day": "d"}
SD_WORDS = {"sd": "sd", "std": "sd", "stdev": "sd", "stddev": "sd", "sigma": "sd", "error": "sd", "err": "sd",
            "se": "se", "sem": "se", "stderr": "se"}
LONG_ID = ["observableid", "observable", "species", "variable", "analyte", "readout", "measured", "target"]
LONG_VALUE = ["measurement", "value", "measuredvalue", "concentration", "signal", "y"]
LONG_COND = ["simulationconditionid", "conditionid", "condition", "experiment", "experimentid", "dataset", "datasetid"]
LONG_REP = ["replicateid", "replicate", "rep"]
LONG_SD = ["noiseparameters", "sd", "std", "stdev", "sigma", "error", "se", "sem"]
ARBITRARY = re.compile(r"(fluor|gfp|rfp|yfp|mcherry|\ba\.?u\.?\b|rfu|relative|fold|expression|normali[sz]ed|intensity|od\d*)", re.I)
_NUM_COMMA = re.compile(r"^[+-]?\d{1,3}(\.\d{3})*,\d+([eE][+-]?\d+)?$|^[+-]?\d+,\d+([eE][+-]?\d+)?$")


def _norm(s):
    return re.sub(r"[^a-z0-9]", "", str(s).lower())


# ---------- header analysis ----------

def split_header(h):
    """'S1 (uM)' -> ('S1','uM'); '[S1] (uM)' -> ('S1','uM'); '[S1]' -> ('S1', None); 'S1 [nM]' -> ('S1','nM')."""
    h = str(h).strip()
    unit = None
    m = re.match(r"^(.*\S)\s*[\(\[]\s*([^\)\]]*?)\s*[\)\]]$", h)
    if m and not re.fullmatch(r"\[[^\]]+\]", h):
        base, inner = m.group(1).strip(), m.group(2)
        # 'SD(S1)' is an sd marker, not a unit: leave it for sd detection
        if _norm(base) not in SD_WORDS:
            h, unit = base, inner or None
    b = re.fullmatch(r"\[\s*([^\]]+?)\s*\]", h)
    if b:
        h = b.group(1)
    return h, unit


def sd_of(base):
    """'S1_sd' / 'SD(S1)' / 'S1 sem' / 'sd_S1' -> ('S1','sd'|'se'), else None."""
    m = re.fullmatch(r"(?i)(sd|se|sem|std|stdev|stddev|stderr|sigma|error|err)\s*[\(\[]\s*(.+?)\s*[\)\]]", base)
    if m:
        return split_header(m.group(2))[0], SD_WORDS[m.group(1).lower()]
    m = re.fullmatch(r"(?i)(.+?)[\s_.\-]+(sd|se|sem|std|stdev|stddev|stderr|sigma|error|err)", base)
    if m:
        return split_header(m.group(1))[0], SD_WORDS[m.group(2).lower()]
    m = re.fullmatch(r"(?i)(sd|se|sem|std|stdev|stddev|stderr|sigma)[\s_.\-]+(.+)", base)
    if m:
        return split_header(m.group(2))[0], SD_WORDS[m.group(1).lower()]
    return None


def replicate_of(base):
    """'S1_rep2' / 'S1 replicate 2' / 'S1_r2' / 'S1.2' (pandas-style duplicate) -> ('S1', 2)."""
    m = re.fullmatch(r"(?i)(.+?)[\s_.\-]*(?:replicate|rep|r)[\s_.\-]*(\d+)", base)
    if m and m.group(1):
        return m.group(1), int(m.group(2))
    return None


# ---------- cell coercion ----------

def _cell(v, decimal_comma):
    """-> (value, is_missing, used_decimal_comma)."""
    if v is None:
        return None, True, False
    if isinstance(v, bool):
        return float(v), False, False
    if isinstance(v, (int, float)):
        return (float(v), False, False) if math.isfinite(v) else (None, True, False)
    s = str(v).strip()
    if s.lower() in MISSING:
        return None, True, False
    try:
        f = float(s)
        return (f, False, False) if math.isfinite(f) else (None, True, False)
    except ValueError:
        pass
    if decimal_comma and _NUM_COMMA.match(s):
        return float(s.replace(".", "").replace(",", ".")), False, True
    return s, False, False


# ---------- readers -> raw grid (list of rows, first row header) ----------

def _read_delimited(text, fmt, notes):
    lines = [ln for ln in text.splitlines()]
    comments = [ln for ln in lines if ln.lstrip().startswith("#")]
    if comments:
        notes.append(f"Skipped {len(comments)} comment line(s) starting with '#'.")
    body = "\n".join(ln for ln in lines if not ln.lstrip().startswith("#"))
    sample = [ln for ln in body.splitlines() if ln.strip()][:20]
    if fmt == "tsv":
        delim = "\t"
    elif fmt == "csv" and not any(";" in ln for ln in sample):
        delim = ","
    else:
        counts = {d: sum(ln.count(d) for ln in sample) for d in ("\t", ";", ",")}
        delim = max(counts, key=counts.get) if any(counts.values()) else ","
    grid = [r for r in csv.reader(io.StringIO(body), delimiter=delim)]
    name = {"\t": "tab", ";": "semicolon", ",": "comma"}[delim]
    notes.append(f"Delimiter: {name}.")
    return grid, delim != ","  # decimal commas are only possible when comma is not the delimiter


def _read_json(text, notes):
    d = json.loads(text)
    if isinstance(d, dict) and isinstance(d.get("columns"), list) and isinstance(d.get("rows"), list):
        return [list(d["columns"])] + [list(r) for r in d["rows"]]
    if isinstance(d, dict):
        for key in ("data", "records", "measurements"):
            if isinstance(d.get(key), list):
                d = d[key]
                break
    if isinstance(d, list):
        if not all(isinstance(r, dict) for r in d):
            raise ValueError("JSON array must contain objects (records).")
        cols = []
        for r in d:
            cols += [k for k in r if k not in cols]
        notes.append("JSON records format.")
        return [cols] + [[r.get(c) for c in cols] for r in d]
    if isinstance(d, dict) and d and all(isinstance(v, list) for v in d.values()):
        cols = list(d)
        n = max(len(v) for v in d.values())
        if any(len(v) != n for v in d.values()):
            notes.append(f"JSON columns have unequal lengths; short columns padded with null (to {n} rows).")
        notes.append("JSON columns format.")
        return [cols] + [[d[c][i] if i < len(d[c]) else None for c in cols] for i in range(n)]
    raise ValueError("Unrecognised JSON layout: expected records [{...}], columns {col:[...]}, or {columns, rows}.")


_NS = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
_REL = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id"


def _col_index(ref):
    n = 0
    for ch in re.match(r"[A-Z]+", ref).group(0):
        n = n * 26 + ord(ch) - 64
    return n - 1


def xlsx_sheets(raw):
    """-> (zipfile, [(name, path)])."""
    z = zipfile.ZipFile(io.BytesIO(raw))
    wb = ET.fromstring(z.read("xl/workbook.xml"))
    rels = ET.fromstring(z.read("xl/_rels/workbook.xml.rels"))
    target = {r.get("Id"): r.get("Target") for r in rels}
    out = []
    for s in wb.find("m:sheets", _NS):
        t = target[s.get(_REL)].lstrip("/")
        out.append((s.get("name"), t if t.startswith("xl/") else "xl/" + t))
    return z, out


_DATE_FMT_IDS = set(range(14, 23)) | {45, 46, 47}  # built-in date/time number formats


def _date_styles(z):
    """Style indices (cell s attribute) whose number format is a date or time -> format code."""
    if "xl/styles.xml" not in z.namelist():
        return {}
    st = ET.fromstring(z.read("xl/styles.xml"))
    custom = {int(f.get("numFmtId")): f.get("formatCode") or "" for f in st.iter(f"{{{_NS['m']}}}numFmt")}
    xfs = st.find("m:cellXfs", _NS)
    out = {}
    for i, xf in enumerate(xfs if xfs is not None else []):
        fid = int(xf.get("numFmtId", 0))
        code = custom.get(fid, "")
        bare = re.sub(r'"[^"]*"|\\.|\[[^\]]*\]', "", code).lower()  # drop literals and [colors]/[h]
        if fid in _DATE_FMT_IDS or (fid in custom and re.search(r"[dmyhs]", bare)):
            out[i] = code or f"built-in format {fid}"
    return out


def _read_xlsx(raw, sheet, notes):
    z, sheets = xlsx_sheets(raw)
    names = [n for n, _ in sheets]
    if sheet is None:
        pick = 0
    elif isinstance(sheet, int) or (isinstance(sheet, str) and sheet.isdigit() and sheet not in names):
        pick = int(sheet)
    elif sheet in names:
        pick = names.index(sheet)
    else:
        raise ValueError(f"Sheet {sheet!r} not found; sheets: {names}")
    if not 0 <= pick < len(sheets):
        raise ValueError(f"Sheet index {pick} out of range; sheets: {names}")
    notes.append(f"Workbook sheets: {', '.join(names)}; reading '{names[pick]}'.")
    shared = []
    if "xl/sharedStrings.xml" in z.namelist():
        for si in ET.fromstring(z.read("xl/sharedStrings.xml")).findall("m:si", _NS):
            shared.append("".join(t.text or "" for t in si.iter(f"{{{_NS['m']}}}t")))
    root = ET.fromstring(z.read(sheets[pick][1]))
    grid, formulas = {}, 0
    date_styles, date_cols = _date_styles(z), {}
    for row in root.iter(f"{{{_NS['m']}}}row"):
        for i, c in enumerate(row.findall("m:c", _NS)):
            ref, t = c.get("r"), c.get("t", "n")
            r = int(re.search(r"\d+", ref).group(0)) - 1 if ref else int(row.get("r")) - 1
            ci = _col_index(ref) if ref else i
            v = c.find("m:v", _NS)
            if c.find("m:f", _NS) is not None:
                formulas += 1
            if t == "s" and v is not None:
                val = shared[int(v.text)]
            elif t == "inlineStr":
                val = "".join(x.text or "" for x in c.iter(f"{{{_NS['m']}}}t"))
            elif t == "b" and v is not None:
                val = float(v.text)
            elif t == "e":
                val = None
            elif v is not None and v.text is not None:
                val = v.text if t == "str" else float(v.text)
                if t == "n" and int(c.get("s", 0)) in date_styles:
                    date_cols.setdefault(ci, date_styles[int(c.get("s", 0))])
            else:
                val = None
            grid.setdefault(r, {})[ci] = val
    if formulas:
        notes.append(f"{formulas} formula cell(s): using the cached values saved by the spreadsheet program.")
    if not grid:
        return [], names
    width = max(max(r) for r in grid.values()) + 1
    first = min(grid)
    for ci, code in sorted(date_cols.items()):
        h = grid.get(first, {}).get(ci)
        name = f"'{h}'" if isinstance(h, str) and h.strip() else f"column {ci + 1}"
        notes.append(f"{name} has cells formatted as date/time ({code}); read as raw Excel day numbers "
                     "(1 = 1 day: multiply by 24 for hours, 1440 for minutes). Convert or re-export as plain numbers.")
    return [[grid.get(r, {}).get(c) for c in range(width)] for r in range(first, max(grid) + 1)], names


# ---------- analysis ----------

def _pick(cols, wanted):
    norm = {_norm(split_header(c)[0]): c for c in cols}
    for w in wanted:
        if w in norm:
            return norm[w]
    return None


def parse_data(ctx, payload):
    notes, sheets = [], None
    fmt = (payload.get("format") or "").lower() or None
    fname = (payload.get("filename") or "").lower()
    raw = base64.b64decode(payload["base64"]) if payload.get("base64") else None
    text = payload.get("text")
    if fmt is None:
        ext = fname.rsplit(".", 1)[-1] if "." in fname else ""
        fmt = {"csv": "csv", "tsv": "tsv", "tab": "tsv", "txt": None, "json": "json", "xlsx": "xlsx", "xlsm": "xlsx"}.get(ext)
    if fmt is None and raw is not None and raw[:2] == b"PK":
        fmt = "xlsx"
    if fmt == "xls" or fname.endswith(".xls"):
        raise ValueError("Legacy .xls (BIFF) is not supported; save as .xlsx or CSV.")
    if fmt == "xlsx":
        if raw is None:
            raise ValueError("XLSX needs the file bytes in payload.base64.")
        grid, sheets = _read_xlsx(raw, payload.get("sheet"), notes)
        decimal_comma = True  # text cells like '1,5' in a workbook are decimal commas, not delimiters
    else:
        if text is None:
            if raw is None:
                raise ValueError("payload needs text or base64.")
            text = raw.decode("utf-8-sig", errors="replace")
        text = text.lstrip("﻿")
        if fmt is None and text.lstrip()[:1] in "[{" and text.strip():
            fmt = "json"
        if fmt == "json":
            grid, decimal_comma = _read_json(text, notes), False
        else:
            grid, decimal_comma = _read_delimited(text, fmt, notes)

    n0 = len(grid)
    grid = [r for r in grid if any(c is not None and str(c).strip() != "" for c in r)]
    if len(grid) < n0:
        notes.append(f"Ignored {n0 - len(grid)} completely empty row(s).")
    if not grid:
        return {"columns": [], "rows": [], "layout": "wide", "timeColumn": None, "notes": notes + ["No data found."],
                "columnInfo": [], "sheets": sheets}
    width = max(len(r) for r in grid)
    grid = [list(r) + [None] * (width - len(r)) for r in grid]

    header = grid[0]
    if all(_cell(h, decimal_comma)[0].__class__ is float for h in header if h is not None and str(h).strip()):
        notes.append("First row is numeric, so the file has no header; columns named col1..colN.")
        header, body = [f"col{i + 1}" for i in range(width)], grid
    else:
        body = grid[1:]
    columns, seen = [], {}
    for i, h in enumerate(header):
        h = str(h).strip() if h is not None and str(h).strip() else f"col{i + 1}"
        if h in seen:
            seen[h] += 1
            new = f"{h}.{seen[h]}"
            notes.append(f"Duplicate column '{h}' renamed '{new}' (treated as a replicate).")
            h = new
        else:
            seen[h] = 1
        columns.append(h)

    rows, missing, comma_used = [], [0] * width, False
    for r in body:
        out = []
        for j, v in enumerate(r):
            val, miss, dc = _cell(v, decimal_comma)
            missing[j] += miss
            comma_used |= dc
            out.append(val)
        rows.append(out)
    if comma_used:
        notes.append("Decimal commas (e.g. 1,5) read as decimal points.")
    for j, n in enumerate(missing):
        if n:
            notes.append(f"Column '{columns[j]}': {n} missing value(s) kept as null.")

    numeric = [all(isinstance(r[j], float) for r in rows if r[j] is not None) and any(r[j] is not None for r in rows)
               for j in range(width)]
    info = []
    for j, c in enumerate(columns):
        base, unit = split_header(c)
        info.append({"name": c, "base": base, "unit": unit, "role": "measurement" if numeric[j] else "label",
                     "numeric": numeric[j], "missing": missing[j]})

    # time column
    time_col = None
    for ci in info:
        key = ci["base"].strip().lower()
        if key in TIME_NAMES or key.startswith("time"):
            time_col = ci["name"]
            ci["role"] = "time"
            ci["unit"] = ci["unit"] or TIME_NAMES.get(key)
            break
    if time_col is None and info and numeric[0]:
        vals = [r[0] for r in rows if r[0] is not None]
        if len(vals) > 1 and all(a <= b for a, b in zip(vals, vals[1:])):
            time_col = info[0]["name"]
            info[0]["role"] = "time"
            notes.append(f"Heuristic: no column named time; using '{time_col}' because it is first and non-decreasing.")
    if time_col is None:
        notes.append("No time column found (steady-state or dose-response data?).")

    # long vs wide
    cols = columns
    id_col, val_col = _pick(cols, LONG_ID), _pick(cols, LONG_VALUE)
    petab = _pick(cols, ["observableid"]) and _pick(cols, ["measurement"])
    long = None
    if id_col and val_col and not numeric[cols.index(id_col)] and numeric[cols.index(val_col)]:
        cond = _pick(cols, LONG_COND)
        rep = _pick(cols, LONG_REP)
        sd = next((c for c in cols if _norm(split_header(c)[0]) in LONG_SD and c not in (id_col, val_col)), None)
        observables = []
        for r in rows:
            v = r[cols.index(id_col)]
            if v is not None and v not in observables:
                observables.append(v)
        long = {"observableColumn": id_col, "valueColumn": val_col, "conditionColumn": cond, "replicateColumn": rep,
                "sdColumn": sd, "observables": observables, "petab": bool(petab)}
        roles = {id_col: "observableId", val_col: "measurement", cond: "condition", rep: "replicate", sd: "sd"}
        for ci in info:
            if ci["name"] in roles and ci["role"] != "time":
                ci["role"] = roles[ci["name"]]
            elif ci["role"] == "label":
                ci["role"] = "condition" if _norm(ci["base"]) in LONG_COND else "label"
        if petab:
            notes.append("PEtab measurement table detected (observableId, simulationConditionId, time, measurement).")
            if sd and any(isinstance(r[cols.index(sd)], str) for r in rows):
                notes.append("Some noiseParameters are symbolic (parameter ids); they are not numeric SDs.")
        notes.append(f"Long layout: {len(observables)} observable(s) in '{id_col}', values in '{val_col}'.")
    else:
        bases = {ci["base"] for ci in info if ci["role"] == "measurement"}
        for ci in info:
            if ci["role"] not in ("measurement",):
                continue
            s = sd_of(ci["base"])
            if s and (s[0] in bases or not ci["base"].lower() in SD_WORDS):
                ci["role"], ci["of"], ci["kind"] = ("se" if s[1] == "se" else "sd"), s[0], s[1]
                if s[0] not in bases:
                    notes.append(f"'{ci['name']}' looks like an error column but no '{s[0]}' column exists.")
                continue
            dup = re.fullmatch(r"(.+)\.(\d+)", ci["name"])
            rp = replicate_of(ci["base"]) or ((dup.group(1), int(dup.group(2))) if dup and dup.group(1) in columns else None)
            if rp:
                ci["base"], ci["replicate"] = split_header(rp[0])[0], rp[1]
        reps = sorted({ci["base"] for ci in info if "replicate" in ci})
        if reps:
            notes.append(f"Replicate columns detected for: {', '.join(reps)}.")
        errs = [ci["name"] for ci in info if ci["role"] in ("sd", "se")]
        if errs:
            notes.append(f"Error columns: {', '.join(errs)}.")

    for ci in info:
        if ci["role"] in ("measurement", "observableId") and ARBITRARY.search(ci["name"]):
            notes.append(f"'{ci['name']}' looks like arbitrary units (fluorescence/relative); map it through an "
                         "observable with scale/offset, not directly to a concentration.")
    # rows carry numbers or null (ParsedData contract); text cells were only needed for the analysis above
    for j, c in enumerate(columns):
        bad = [r[j] for r in rows if isinstance(r[j], str)]
        if bad:
            notes.append(f"Column '{c}': {len(bad)} non-numeric value(s) (e.g. \"{bad[0]}\") treated as missing.")
    rows = [[v if v is None or isinstance(v, float) else None for v in r] for r in rows]
    return {"columns": columns, "rows": rows, "layout": "long" if long else "wide", "timeColumn": time_col,
            "notes": notes, "columnInfo": info, "long": long, "sheets": sheets}


# ---------- mapping ----------

def model_targets(rr):
    out = {}
    for kind, fn in (("floating", "getFloatingSpeciesIds"), ("boundary", "getBoundarySpeciesIds"),
                     ("reaction", "getReactionIds"), ("parameter", "getGlobalParameterIds"),
                     ("assignment", "getAssignmentRuleIds")):
        f = getattr(rr, fn, None)
        for i in (f() if f else []):
            out[i] = kind  # later kinds win: an assignment-rule id is also listed as a global parameter
    return out


def map_one(col, targets, role=None):
    key = split_header(col)[0].strip().lower()
    # bare 's'/'h' are only trusted as time inside a parsed header (role), not as free column names: species S, H exist
    if role == "time" or (role is None and key in TIME_NAMES and key not in ("s", "h")
                           and split_header(col)[0] not in targets):  # a model id named T beats the time guess
        return {"column": col, "target": "time", "confidence": 1.0, "reason": "time column"}
    base = split_header(col)[0]
    err = sd_of(base) if role in (None, "sd", "se") else None
    suffix = ""
    if err:
        base, suffix = err[0], f" ({'standard error' if err[1] == 'se' else 'standard deviation'} column)"
    rep = replicate_of(base)
    if rep:
        base, suffix = split_header(rep[0])[0], suffix + f" (replicate {rep[1]})"
    ids = list(targets)
    arb = " Looks like arbitrary units: define an observable with scale/offset." if ARBITRARY.search(col) else ""

    def hit(t, conf, why):
        k = targets[t]
        conf = round(conf * (0.6 if arb else 1.0), 3)
        return {"column": col, "target": t, "targetKind": k, "confidence": conf, "reason": why + suffix + arb}

    if col in targets:
        return hit(col, 1.0, "exact id match")
    if base in targets:
        return hit(base, 0.95, "exact id after stripping units/brackets")
    ci = [t for t in ids if t.lower() == base.lower()]
    if len(ci) == 1:
        return hit(ci[0], 0.85, "case-insensitive id match")
    nb = _norm(base)
    nm = [t for t in ids if _norm(t) == nb] if nb else []
    if len(ci) > 1 or len(nm) > 1:
        c = ci if len(ci) > 1 else nm
        return {"column": col, "target": None, "confidence": 0.0, "reason": f"ambiguous: candidates {', '.join(c)}"}
    if len(nm) == 1:
        return hit(nm[0], 0.75, "match ignoring case and punctuation")
    scored = sorted(((difflib.SequenceMatcher(None, nb, _norm(t)).ratio(), t) for t in ids if _norm(t)), reverse=True)
    scored = [(s, t) for s, t in scored if s >= 0.7]
    if not scored:
        return {"column": col, "target": None, "confidence": 0.0, "reason": "no model id resembles this column" + suffix}
    if len(scored) > 1 and scored[0][0] - scored[1][0] < 0.05:
        c = [t for s, t in scored[:4]]
        return {"column": col, "target": None, "confidence": 0.0,
                "reason": f"ambiguous fuzzy match: candidates {', '.join(c)}"}
    s, t = scored[0]
    return hit(t, 0.7 * s, f"heuristic fuzzy match (similarity {s:.2f})")


def suggest_mapping(ctx, payload):
    try:
        targets = model_targets(ctx.model())
    except Exception as e:  # no model loaded: say so instead of guessing
        cols = [c["name"] if isinstance(c, dict) else c for c in payload.get("columns", [])]
        return {"mappings": [{"column": c, "target": None, "confidence": 0.0, "reason": f"no model: {e}"} for c in cols]}
    out = []
    for c in payload.get("columns", []):
        if isinstance(c, dict):  # columnInfo from parseData
            if c.get("role") in ("label", "condition", "replicate"):
                out.append({"column": c["name"], "target": None, "confidence": 0.0, "reason": f"{c['role']} column, not a model quantity"})
                continue
            out.append(map_one(c["name"], targets, c.get("role") if c.get("role") in ("time", "sd", "se") else None))
        else:
            out.append(map_one(str(c), targets))
    return {"mappings": out}


HANDLERS = {"calib.parseData": parse_data, "calib.suggestMapping": suggest_mapping}
