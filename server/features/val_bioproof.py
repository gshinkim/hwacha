"""BioProof adapter: exact verification of linear conservation laws.

Engine: exact rational arithmetic (fractions.Fraction) on the model's full stoichiometry matrix N.
A law c is "verified" only when c^T N = 0 holds exactly, re-checked by a second, separate routine,
and (when the BioProof CLI from $HWACHA_DAVIDSON/bioproof is built) BioProof's own
engine + checker agree. Any disagreement downgrades to "unknown". "disproven" means a reaction
with a non-zero exact residual c . N[:, j] exists (the witness is in the evidence).
"""
import json
import os
import subprocess
import sys
import tempfile
import time
from fractions import Fraction
from math import gcd, lcm
from user_paths import davidson_dir

TOOL = {"id": "bioproof", "name": "BioProof conservation proofs",
        "question": "Which linear conservation laws does the reaction network provably obey?",
        "inputs": ["model"], "status": "port"}

BIOPROOF_NAME = "bioproof.exe" if sys.platform == "win32" else "bioproof"
BIOPROOF_BIN = os.environ.get("BIOPROOF_BIN", str(davidson_dir() / "bioproof" / "target" / "release" / BIOPROOF_NAME))


def _frac(v):
    """Exact rational of a model number as written (decimal repr), not its binary float expansion."""
    if isinstance(v, str):
        return Fraction(v)
    return Fraction(repr(float(v)))


def _read_model(rr):
    m = rr.getFullStoichiometryMatrix()
    species, reactions = list(m.rownames), list(m.colnames)
    import numpy as np
    a = np.atleast_2d(np.asarray(m, dtype=float)) if species and reactions else []
    N = [[_frac(a[i][j]) for j in range(len(reactions))] for i in range(len(species))]
    init = {s: _frac(rr.getValue(f"init({s})")) for s in species}  # amounts: N acts on amounts
    vols = [float(v) for v in rr.getCompartmentVolumes()]
    ruled = set(rr.getRateRuleIds()) | set(rr.getAssignmentRuleIds())
    return {"species": species, "reactions": reactions, "N": N, "init": init,
            "boundary": list(rr.getBoundarySpeciesIds()), "events": int(rr.getNumEvents()),
            "ruled": ruled, "unitCompartments": all(v == 1.0 for v in vols)}


def _left_null_space(N, n_species, n_reactions):
    """Basis of {c : c^T N = 0} by exact RREF of N^T; each vector scaled to primitive integers."""
    rows = [[N[i][j] for i in range(n_species)] for j in range(n_reactions)]  # N^T
    pivots, r = [], 0
    for col in range(n_species):
        p = next((k for k in range(r, len(rows)) if rows[k][col] != 0), None)
        if p is None:
            continue
        rows[r], rows[p] = rows[p], rows[r]
        pv = rows[r][col]
        rows[r] = [x / pv for x in rows[r]]
        for k in range(len(rows)):
            if k != r and rows[k][col] != 0:
                f = rows[k][col]
                rows[k] = [x - f * y for x, y in zip(rows[k], rows[r])]
        pivots.append(col)
        r += 1
    basis = []
    for free in (c for c in range(n_species) if c not in pivots):
        v = [Fraction(0)] * n_species
        v[free] = Fraction(1)
        for k, pc in enumerate(pivots):
            v[pc] = -rows[k][free]
        basis.append(_primitive(v))
    return basis


def _primitive(v):
    d = lcm(*(x.denominator for x in v)) if v else 1
    ints = [int(x * d) for x in v]
    g = gcd(*ints) or 1
    if next((x for x in ints if x), 0) < 0:
        g = -g
    return [Fraction(x // g) for x in ints]


def _residuals(c, N, n_reactions):
    """Independent check: c . N[:, j] for every reaction, plain loop, no shared code with the RREF."""
    return [sum((c[i] * N[i][j] for i in range(len(c))), Fraction(0)) for j in range(n_reactions)]


def _law_text(coeffs):
    parts = []
    for s, k in coeffs.items():
        if k == 0:
            continue
        mag = abs(k)
        term = s if mag == 1 else f"{mag}*{s}"
        parts.append(("- " if k < 0 else "+ ") + term)
    t = " ".join(parts)
    return t[2:] if t.startswith("+ ") else ("-" + t[2:] if t else "0")


def _bioproof_cli(info, laws):
    """Cross-check with BioProof's own engine/checker on the stoichiometric skeleton of the model.
    Returns ({name: (status, statement_or_reason)}, note) or (None, why_unavailable)."""
    if not os.path.isfile(BIOPROOF_BIN):
        return None, f"BioProof CLI not built at {BIOPROOF_BIN}"
    sp, rx, N = info["species"], info["reactions"], info["N"]
    lines = ["model nitro_skeleton", "compartment cell = 1"]
    lines += [f"var {s} = {info['init'][s]}" for s in sp]
    for j, r in enumerate(rx):
        lines.append(f"const v_{j} = 1")
        side = lambda sign: " + ".join(f"{abs(N[i][j])} {sp[i]}" for i in range(len(sp)) if N[i][j] * sign > 0)
        lines.append(f"{r}: {side(-1)} -> {side(1)}; v_{j}")
    # integer coefficients only (scaling by a positive constant does not change whether c^T N = 0)
    laws = {n: {s: k * lcm(*(x.denominator for x in co.values())) for s, k in co.items()} for n, co in laws.items()}
    props = [f"conserved {name} = " + " ".join(f"{'-' if k < 0 else '+'} {abs(k)}*{s}" for s, k in co.items() if k != 0).lstrip("+ ")
             for name, co in laws.items()]
    with tempfile.TemporaryDirectory() as d:
        mp, pp = os.path.join(d, "m.ant"), os.path.join(d, "m.props")
        open(mp, "w").write("\n".join(lines) + "\n")
        open(pp, "w").write("\n".join(props) + "\n")
        try:
            out = subprocess.run([BIOPROOF_BIN, "verify", mp, "--properties", pp, "--json"],
                                 capture_output=True, text=True, timeout=30)
        except (OSError, subprocess.TimeoutExpired) as e:
            return None, f"BioProof CLI failed to run: {e}"
    if out.returncode != 0:
        return None, "BioProof CLI rejected the exported model: " + (out.stderr.strip().splitlines() or ["?"])[-1]
    res = {o["property"]["name"]: (o["status"], o.get("statement") or o.get("reason")) for o in json.loads(out.stdout)}
    return res, None


def _evaluate(info, name, coeffs):
    """coeffs {species: Fraction}. Returns (status, finding)."""
    sp, rx, N = info["species"], info["reactions"], info["N"]
    unknown_sp = [s for s in coeffs if s not in sp]
    text = _law_text(coeffs)
    if unknown_sp:
        why = ("boundary species (held constant, not in N)" if all(s in info["boundary"] for s in unknown_sp)
               else "not floating species of this model")
        return "unknown", {"severity": "warning", "where": None,
                           "message": f"{text}: unknown, {', '.join(unknown_sp)} {why}", "evidence": {"law": text}}
    c = [coeffs.get(s, Fraction(0)) for s in sp]
    res = _residuals(c, N, len(rx))
    total = sum((c[i] * info["init"][sp[i]] for i in range(len(sp))), Fraction(0))
    ev = {"law": text, "coefficients": {s: str(k) for s, k in coeffs.items() if k != 0},
          "residuals": {r: str(v) for r, v in zip(rx, res)}, "totalAmount": str(total),
          "check": "c . N[:, j] recomputed exactly (Fraction) for every reaction"}
    bad = [(r, v) for r, v in zip(rx, res) if v != 0]
    if bad:
        r, v = bad[0]
        return "disproven", {"severity": "error", "where": f"reaction {r}", "evidence": ev,
                             "message": f"{text} is not conserved: reaction {r} changes it by {v} per unit flux"}
    blockers = []
    if info["events"]:
        blockers.append(f"model has {info['events']} event(s), which may reassign species outside N")
    ruled = [s for s in coeffs if s in info["ruled"]]
    if ruled:
        blockers.append(f"{', '.join(ruled)} also set by a rule")
    if blockers:
        return "unknown", {"severity": "warning", "where": None, "evidence": ev,
                           "message": f"{text}: c . N = 0 exactly, but unknown overall: {'; '.join(blockers)}"}
    ev["certificate"] = {"c": [str(x) for x in c], "species": sp, "cTN": [str(v) for v in res]}
    return "verified", {"severity": "info", "where": None, "evidence": ev,
                        "message": f"{text} = {total} (amount) is invariant: c . N = 0 over all {len(rx)} reactions"}


def run(ctx, payload):
    t0 = time.time()
    rr = ctx.model()
    info = _read_model(rr)
    sp = info["species"]
    claims = payload.get("claims")
    discovered = not claims
    laws = {}
    if discovered:
        for k, v in enumerate(_left_null_space(info["N"], len(sp), len(info["reactions"]))):
            laws[f"law{k + 1}"] = {s: x for s, x in zip(sp, v) if x != 0}
    else:
        for k, cl in enumerate(claims):
            if cl.get("kind", "conserved") != "conserved":
                continue
            co = cl.get("coefficients") or {s: 1 for s in cl.get("species", [])}
            laws[cl.get("name") or f"claim{k + 1}"] = {s: _frac(str(x)) for s, x in co.items()}

    findings, statuses = [], {}
    for name, co in laws.items():
        statuses[name], f = _evaluate(info, name, co)
        f["evidence"]["name"] = name
        findings.append(f)
    skipped = [c for c in (claims or []) if c.get("kind", "conserved") != "conserved"]
    for c in skipped:
        statuses[f"skip{len(statuses)}"] = "unknown"
        findings.append({"severity": "warning", "where": None, "evidence": {"claim": c},
                         "message": f"claim kind {c.get('kind')!r} is not supported by this adapter: unknown"})

    limitations = ["Linear conservation laws only; rate laws are not used (c^T N = 0 depends only on N).",
                   "Laws are over species amounts; concentration sums are only conserved when compartments are equal."]
    if not info["unitCompartments"]:
        limitations.append("Model has non-unit compartment volumes: totals are amounts, not concentrations.")

    checkable = {n: laws[n] for n, s in statuses.items() if n in laws and s in ("verified", "disproven")
                 and all(x in sp for x in laws[n])}
    if checkable:
        cli, why = _bioproof_cli(info, checkable)
        if cli is None:
            limitations.append(f"Independent BioProof cross-check skipped: {why}.")
        else:
            limitations.append("BioProof cross-check runs on the model's stoichiometric skeleton (rate laws replaced by constants).")
            for f in findings:
                n = f["evidence"].get("name")
                if n not in checkable:
                    continue
                st, msg = cli.get(n, ("missing", "no result"))
                f["evidence"]["bioproof"] = {"status": st, "statement": msg}
                if st != statuses[n]:
                    f["severity"] = "warning"
                    f["message"] = f"engine disagreement (Fraction: {statuses[n]}, BioProof: {st}), downgraded to unknown: " + f["message"]
                    statuses[n] = "unknown"

    vals = list(statuses.values())
    if discovered:
        nv = vals.count("verified")
        verdict = "pass" if nv == len(vals) else "inconclusive"
        rank = len(sp) - len(laws)
        summary = (f"{len(laws)} independent conservation law(s) found (rank N = {rank}, {len(sp)} species); "
                   f"{nv} verified." if laws else f"No conservation laws: N has full row rank {rank} over {len(sp)} species.")
        findings.insert(0, {"severity": "info", "where": None, "message": f"rank(N) = {rank} computed exactly",
                            "evidence": {"species": sp, "reactions": info["reactions"], "rank": rank}})
    else:
        verdict = "fail" if "disproven" in vals else "pass" if vals and all(v == "verified" for v in vals) else "inconclusive"
        summary = f"{vals.count('verified')} verified, {vals.count('disproven')} disproven, {vals.count('unknown')} unknown of {len(vals)} claim(s)."
    return {"tool": "bioproof", "verdict": verdict, "summary": summary, "findings": findings,
            "limitations": limitations, "runtimeSec": round(time.time() - t0, 4)}


HANDLERS = {"val.bioproof.run": run}
