"""Annotation search against public REST APIs (EBI OLS4 for ChEBI/GO, UniProt REST).

Only the query text leaves the machine. Network failures return {"results": [], "offline": True}; nothing is invented.
Results are normalized to identifiers.org URIs, e.g. http://identifiers.org/CHEBI:17234.
"""
import json
import re
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from functools import lru_cache

TIMEOUT = 6  # seconds per request
OLS = "https://www.ebi.ac.uk/ols4/api/search?"
UNIPROT = "https://rest.uniprot.org/uniprotkb/search?"


def fetch(url):
    """GET a JSON document. Tests monkeypatch this."""
    req = urllib.request.Request(url, headers={"Accept": "application/json", "User-Agent": "hwacha"})
    with urllib.request.urlopen(req, timeout=TIMEOUT) as r:
        return json.loads(r.read().decode())


def normalize(db, ident):
    """identifiers.org URI for a raw id from OLS/UniProt (CHEBI_17234, CHEBI:17234, GO:0006096, P12345)."""
    ident = ident.strip()
    if db in ("chebi", "go"):
        m = re.fullmatch(rf"(?i)({db})[_:](\d+)", ident)
        if not m:
            raise ValueError(f"not a {db} id: {ident!r}")
        return f"http://identifiers.org/{m.group(1).upper()}:{m.group(2)}"
    if db == "uniprot":
        if not re.fullmatch(r"[A-Z0-9]{6,10}", ident):
            raise ValueError(f"not a UniProt accession: {ident!r}")
        return f"http://identifiers.org/uniprot:{ident}"
    raise ValueError(f"unknown db {db!r}")


def _ols(db, query):
    data = fetch(OLS + urllib.parse.urlencode({"q": query, "ontology": db, "rows": 10, "type": "class"}))
    out = []
    for d in data.get("response", {}).get("docs", []):
        try:
            uri = normalize(db, d.get("obo_id") or d.get("short_form") or "")
        except ValueError:
            continue  # cross-ontology terms OLS sometimes returns
        syn = (d.get("exact_synonyms") or []) + (d.get("related_synonyms") or [])
        out.append({"uri": uri, "label": d.get("label", ""), "db": db, "synonyms": syn[:20]})
    return out


def _uniprot(query):
    data = fetch(UNIPROT + urllib.parse.urlencode(
        {"query": query, "format": "json", "size": 10, "fields": "accession,protein_name,gene_names,organism_name"}))
    out = []
    for r in data.get("results", []):
        pd = r.get("proteinDescription", {})
        name = (pd.get("recommendedName") or (pd.get("submissionNames") or [{}])[0]).get("fullName", {}).get("value", "")
        org = r.get("organism", {}).get("scientificName", "")
        out.append({"uri": normalize("uniprot", r["primaryAccession"]), "label": f"{name} ({org})" if org else name,
                    "db": "uniprot"})
    return out


@lru_cache(maxsize=512)  # ponytail: process-wide cache, no expiry; restart server to refresh
def _search(db, query):
    return _uniprot(query) if db == "uniprot" else _ols(db, query)


def search(query, db="chebi"):
    query, db = (query or "").strip(), (db or "chebi").lower()
    if db not in ("chebi", "go", "uniprot"):
        raise ValueError(f"db must be chebi, go or uniprot, got {db!r}")
    if not query:
        return {"results": [], "offline": False}
    try:
        return {"results": _search(db, query), "offline": False}
    except Exception as e:  # network, HTTP or JSON failure: report, never fabricate
        return {"results": [], "offline": True, "error": f"{type(e).__name__}: {e}"}


def search_annotation(ctx, payload):
    r = search(payload.get("query"), payload.get("db") or "chebi")
    for x in r["results"]:
        x.pop("synonyms", None)
    return r


def _species_names(ctx):
    """[(id, name)] for every species; name from the SBML when set, else the id."""
    rr = ctx.model()
    ids = list(rr.getFloatingSpeciesIds()) + list(rr.getBoundarySpeciesIds())
    names = {}
    try:
        for tag in re.findall(r"<species\b[^>]*>", rr.getSBML()):
            i, n = re.search(r'\bid="([^"]*)"', tag), re.search(r'\bname="([^"]*)"', tag)
            if i and n:
                names[i.group(1)] = n.group(1)
    except Exception:
        pass
    return [(i, names.get(i) or i) for i in ids]


GENERIC = re.compile(r"(?i)[a-z]{1,2}_?\d*|species_?\d+|s\d+")  # S1, X0, A, species_3: not chemical names


def confidence(name, cand, rank):
    """Heuristic 0..1: exact label match > synonym match > prefix > search rank only."""
    norm = lambda t: re.sub(r"[_\s-]+", " ", t).strip().lower()
    n, label = norm(name), norm(cand["label"])
    syns = {norm(s) for s in cand.get("synonyms", [])}
    if n == label:
        base, why = 0.9, "exact label match"
    elif n in syns:
        base, why = 0.75, "exact synonym match"
    elif label.startswith(n) or n.startswith(label):
        base, why = 0.5, "label prefix match"
    else:
        base, why = 0.25, "search rank only"
    return round(base * (1 - 0.05 * rank), 3), why


def suggest_annotations(ctx, payload):
    species = _species_names(ctx)
    todo = [(i, n) for i, n in species if not GENERIC.fullmatch(n)]
    with ThreadPoolExecutor(max_workers=8) as ex:
        found = dict(zip([i for i, _ in todo], ex.map(lambda t: search(t[1], "chebi"), todo)))
    out, offline = [], False
    for sid, name in species:
        if sid not in found:
            out.append({"species": sid, "name": name, "candidates": [], "note": "generic id, not searched"})
            continue
        r = found[sid]
        offline |= r["offline"]
        cands = []
        for k, c in enumerate(r["results"][:3]):
            conf, why = confidence(name, c, k)
            cands.append({"uri": c["uri"], "label": c["label"], "db": "chebi", "confidence": conf, "reason": why})
        cands.sort(key=lambda c: -c["confidence"])
        out.append({"species": sid, "name": name, "candidates": cands, **({"note": r["error"]} if r["offline"] else {})})
    return {"suggestions": out, "offline": offline,
            "method": "heuristic: ChEBI text search on species name, confidence from string match, not curated"}


HANDLERS = {"pathway.searchAnnotation": search_annotation, "pathway.suggestAnnotations": suggest_annotations}
