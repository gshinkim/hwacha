"""Fast structural checks on the editor's model: stoichiometry, reachability, flux, parameters, sign, stiffness.
Everything here is a heuristic screen, not a proof; each finding says what it measured."""
import re
import time

import numpy as np

TOOL = {"id": "structure", "name": "Structural checks",
        "question": "Are there dead species, dead reactions, unused parameters, negative values or stiffness?",
        "inputs": ["model"], "status": "prototype"}

LIMITATIONS = [
    "Reachability only follows reactants to products; a reaction gated to zero by a modifier is caught only by the flux check.",
    "Zero-flux and stiffness use the default initial state and one steady state (or the end of a simulation if the solver fails); other states may differ.",
    "Stiffness ratio uses Jacobian eigenvalues at t=0 and is a heuristic.",
    "Parameter use is read from the SBML math; parameters only referenced in comments or plots count as unused.",
]


def _f(severity, message, where=None, **evidence):
    return {"severity": severity, "message": message, "where": where, "evidence": evidence}


def stoichiometry(rr, out):
    """Floating species that are only consumed, only produced, or in no reaction."""
    S = rr.getFullStoichiometryMatrix()
    rows, cols = list(S.rownames), list(S.colnames)
    S = np.asarray(S, dtype=float).reshape(len(rows), len(cols))
    rated = set(rr.getRateRuleIds())
    for i, s in enumerate(rows):
        if s in rated:
            continue
        r = S[i]
        prod = [cols[j] for j in np.nonzero(r > 0)[0]]
        cons = [cols[j] for j in np.nonzero(r < 0)[0]]
        if not prod and not cons:
            out.append(_f("info", f"{s} takes part in no reaction (net stoichiometry 0); it stays constant.", f"species {s}"))
        elif not prod:
            out.append(_f("info", f"{s} is consumed but never produced; it can only deplete.", f"species {s}", consumedBy=cons))
        elif not cons:
            out.append(_f("warning", f"{s} is produced but never consumed; it can only accumulate.", f"species {s}", producedBy=prod))
    return rows, cols, S


def reachability(rr, rows, cols, S, init, out):
    """Species that start at 0 and no chain of firable reactions can produce."""
    have = {s for s, v in zip(rows, init) if v > 0} | set(rr.getBoundarySpeciesIds())
    fired, changed = set(), True
    while changed:
        changed = False
        for j, rid in enumerate(cols):
            if rid in fired:
                continue
            if all(rows[i] in have for i in np.nonzero(S[:, j] < 0)[0]):
                fired.add(rid)
                have |= {rows[i] for i in np.nonzero(S[:, j] > 0)[0]}
                changed = True
    dead = [s for s in rows if s not in have and s not in set(rr.getRateRuleIds())]
    for s in dead:
        out.append(_f("warning", f"{s} starts at 0 and no reaction chain from the initial state can produce it.", f"species {s}"))
    for rid in cols:
        if rid not in fired:
            out.append(_f("warning", f"Reaction {rid} can never fire: a reactant is unreachable.", f"reaction {rid}"))


def flux(rr, cols, out, t_end):
    rr.resetAll()
    try:
        rr.steadyState()
        where_from = "steady state"
    except Exception as e:  # solver failure is common (e.g. depleting species); say so and use a long run instead
        rr.resetAll()
        rr.simulate(0, t_end, 200)
        where_from = f"t={t_end:g} (no steady state found)"
        out.append(_f("info", f"Steady-state solver failed, flux read at t={t_end:g} instead.", None, error=str(e)))
    v = np.asarray(rr.getReactionRates(), dtype=float)
    if not len(v) or not np.all(np.isfinite(v)):
        out.append(_f("warning", f"Reaction rates at {where_from} are not finite.", None, rates=[float(x) for x in v]))
        return where_from
    tol = 1e-12 * max(1.0, float(np.max(np.abs(v))))
    for rid, x in zip(cols, v):
        if abs(x) <= tol:
            out.append(_f("info", f"Reaction {rid} carries zero flux at {where_from}.", f"reaction {rid}", rate=float(x)))
    return where_from


def unused_parameters(rr, out):
    sbml = rr.getCurrentSBML()
    for p in rr.getGlobalParameterIds():
        if not re.search(rf"<ci>\s*{re.escape(p)}\s*</ci>", sbml):
            out.append(_f("info", f"Parameter {p} is not used in any rate law, rule or event.", f"parameter {p}",
                          value=float(rr.getValue(p))))


def negativity(rr, out, t_end):
    rr.resetAll()
    res = rr.simulate(0, t_end, 200)
    names, a = list(res.colnames)[1:], np.asarray(res)
    for k, s in enumerate(names):
        col = a[:, k + 1]
        scale = max(1.0, float(np.max(np.abs(col))))
        if np.min(col) < -1e-8 * scale:
            i = int(np.argmin(col))
            out.append(_f("error", f"{s.strip('[]')} goes negative (min {col[i]:.3g} at t={a[i, 0]:.3g}).",
                          f"species {s.strip('[]')}", min=float(col[i]), time=float(a[i, 0])))


def stiffness(rr, out):
    rr.resetAll()
    if not rr.getNumFloatingSpecies():
        return
    ev = np.atleast_1d(np.asarray(rr.getFullEigenValues())).astype(complex)
    re_ = np.abs(ev.real[np.abs(ev.real) > 1e-12])
    if len(re_) >= 2:
        ratio = float(re_.max() / re_.min())
        if ratio > 1e3:
            out.append(_f("warning", f"Stiff at t=0 (heuristic): eigenvalue real-part ratio {ratio:.2g}. Use an implicit solver (CVODE).",
                          None, ratio=ratio, eigenvalues=[[float(z.real), float(z.imag)] for z in ev]))


def run(ctx, payload):
    t0, out = time.perf_counter(), []
    t_end = float(payload.get("timeEnd") or 100)
    try:
        rr = ctx.fresh_model()
        rr.resetAll()
        init = list(rr.getFloatingSpeciesConcentrations())
        rows, cols, S = stoichiometry(rr, out)
        reachability(rr, rows, cols, S, init, out)
        unused_parameters(rr, out)
        negativity(rr, out, t_end)
        stiffness(rr, out)
        where_from = flux(rr, cols, out, 10 * t_end)
    except Exception as e:
        return {"tool": "structure", "verdict": "error", "summary": f"{type(e).__name__}: {e}", "findings": out,
                "limitations": LIMITATIONS, "runtimeSec": time.perf_counter() - t0}
    n = {s: sum(f["severity"] == s for f in out) for s in ("error", "warning", "info")}
    verdict = "fail" if n["error"] else "pass"
    return {"tool": "structure", "verdict": verdict,
            "summary": f"{n['error']} errors, {n['warning']} warnings, {n['info']} notes (flux read at {where_from}).",
            "findings": out, "limitations": LIMITATIONS, "runtimeSec": time.perf_counter() - t0}


HANDLERS = {"val.structure.run": run}
