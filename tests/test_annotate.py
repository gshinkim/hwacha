"""Checks server/features/annotate.py. Run: python3 tests/test_annotate.py (live part skipped without network)."""
import pathlib, socket, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "server"))
from features import annotate as A

# URI normalization
assert A.normalize("chebi", "CHEBI_17234") == "http://identifiers.org/CHEBI:17234"
assert A.normalize("go", "GO:0006096") == "http://identifiers.org/GO:0006096"
assert A.normalize("uniprot", "P19367") == "http://identifiers.org/uniprot:P19367"
for bad in [("chebi", "GO:1"), ("uniprot", "p1")]:
    try: A.normalize(*bad); raise AssertionError(bad)
    except ValueError: pass

# Offline parsing with a fake fetch; record URLs to prove only the query is sent
sent = []
def fake(url):
    sent.append(url)
    if "uniprot" in url:
        return {"results": [{"primaryAccession": "P19367", "organism": {"scientificName": "Homo sapiens"},
                             "proteinDescription": {"recommendedName": {"fullName": {"value": "Hexokinase-1"}}}}]}
    return {"response": {"docs": [{"obo_id": "CHEBI:17234", "label": "glucose", "exact_synonyms": ["Glc"]},
                                  {"obo_id": "GO:0000001", "label": "stray"}]}}
A.fetch = fake; A._search.cache_clear()
r = A.search_annotation(None, {"query": "glucose", "db": "chebi"})
assert r == {"results": [{"uri": "http://identifiers.org/CHEBI:17234", "label": "glucose", "db": "chebi"}], "offline": False}, r
A.search_annotation(None, {"query": "glucose", "db": "chebi"}); assert len(sent) == 1  # cached
u = A.search_annotation(None, {"query": "hexokinase", "db": "uniprot"})
assert u["results"][0] == {"uri": "http://identifiers.org/uniprot:P19367", "label": "Hexokinase-1 (Homo sapiens)", "db": "uniprot"}

# Network failure -> offline, empty, no invented rows
def down(url): raise OSError("no route")
A.fetch = down; A._search.cache_clear()
r = A.search_annotation(None, {"query": "atp"}); assert r["results"] == [] and r["offline"] is True, r

# suggestAnnotations with a fake model
class RR:
    getFloatingSpeciesIds = lambda s: ["glucose", "S1"]
    getBoundarySpeciesIds = lambda s: ["Glc_ext"]
    getSBML = lambda s: '<species id="glucose" compartment="c"/><species id="S1"/><species name="Glc" id="Glc_ext"/>'
class Ctx: model = lambda s: RR()
A.fetch = fake; A._search.cache_clear(); sent.clear()
s = A.suggest_annotations(Ctx(), {})
by = {x["species"]: x for x in s["suggestions"]}
assert by["S1"]["candidates"] == [] and "generic" in by["S1"]["note"]
assert by["glucose"]["candidates"][0]["confidence"] == 0.9 and by["glucose"]["candidates"][0]["reason"] == "exact label match"
assert by["Glc_ext"]["name"] == "Glc" and by["Glc_ext"]["candidates"][0]["reason"] == "exact synonym match"
assert "heuristic" in s["method"] and not s["offline"]
assert sorted(A.urllib.parse.parse_qs(A.urllib.parse.urlsplit(x).query)["q"][0] for x in sent) == ["Glc", "glucose"]
print("annotate offline OK")

# One live call, only when EBI is reachable
try:
    socket.create_connection(("www.ebi.ac.uk", 443), timeout=3).close(); online = True
except OSError:
    online = False
if online:
    import importlib; importlib.reload(A)
    r = A.search_annotation(None, {"query": "glucose", "db": "chebi"})
    assert not r["offline"] and "http://identifiers.org/CHEBI:17234" in [x["uri"] for x in r["results"]], r
    print("annotate live OK")
else:
    print("annotate live SKIPPED (no network)")
