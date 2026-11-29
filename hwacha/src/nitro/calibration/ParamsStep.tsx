/** Parameters step: which parameters to fit, start values, bounds and scale. Suggestions come from calib.suggestParameters. */
import { useEffect, useState } from "react";
import { useAtom, useAtomValue } from "jotai";
import clsx from "clsx";
import { nitroCall } from "@/nitro/engine";
import { editorContentAtom } from "@/globals/model";
import Checkbox from "@/components/input/Checkbox";
import NumberBox from "@/components/input/NumberBox";
import Select from "@/components/input/Select";
import buttonStyles from "@/components/Button.module.css";
import styles from "./ParamsStep.module.css";
import { problemAtom } from "./state";
import type { FitParameter } from "./types";

/** Local, instant checks for one row. The server's calib.validate is the authority; these only flag typos early. */
export const rowIssues = (p: FitParameter): string[] => {
  const out: string[] = [];
  if (!(p.lower < p.upper)) out.push("lower must be below upper");
  if (p.value < p.lower || p.value > p.upper) out.push("start value is outside the bounds");
  if (p.scale === "log10" && p.lower <= 0) out.push("log10 scale needs lower > 0");
  return out;
};

/** Editing a bound makes it the user's; editing only the start value or fit flag keeps the bound source. */
export const editParam = (p: FitParameter, patch: Partial<FitParameter>): FitParameter => ({
  ...p,
  ...patch,
  boundSource: "lower" in patch || "upper" in patch ? "user" : p.boundSource,
});

interface Validation { ok: boolean; errors: string[]; warnings: string[] }

const ParamsStep = () => {
  const [problem, setProblem] = useAtom(problemAtom);
  const model = useAtomValue(editorContentAtom);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [validation, setValidation] = useState<Validation | null>(null);
  const params = problem.parameters;

  const suggest = async () => {
    setLoading(true);
    setError(null);
    try {
      const r = await nitroCall<{ parameters: FitParameter[] }>("calib.suggestParameters", {}, { model });
      setProblem((p) => ({ ...p, parameters: r.parameters }));
    } catch (e) {
      setError(`Could not get parameter suggestions: ${(e as Error).message}`);
    } finally {
      setLoading(false);
    }
  };

  // First visit with no parameters yet: ask the server once.
  useEffect(() => {
    if (params.length === 0) void suggest();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Server validation, debounced so typing in a bound does not flood the socket.
  useEffect(() => {
    if (params.length === 0) return;
    let stale = false;
    const t = setTimeout(() => {
      nitroCall<Validation>("calib.validate", { problem }, { model })
        .then((v) => !stale && setValidation(v))
        .catch((e: Error) => !stale && setValidation({ ok: false, errors: [`Validation failed to run: ${e.message}`], warnings: [] }));
    }, 300);
    return () => {
      stale = true;
      clearTimeout(t);
    };
  }, [problem, model, params.length]);

  const update = (i: number, patch: Partial<FitParameter>) =>
    setProblem((p) => ({ ...p, parameters: p.parameters.map((q, j) => (j === i ? editParam(q, patch) : q)) }));
  const setAllFit = (fit: boolean) =>
    setProblem((p) => ({ ...p, parameters: p.parameters.map((q) => ({ ...q, fit })) }));

  const nFit = params.filter((p) => p.fit).length;
  const allState = nFit === 0 ? false : nFit === params.length ? true : "indeterminate";

  return (
    <div className={styles.step}>
      <div className={styles.toolbar}>
        <span>
          {nFit} of {params.length} parameters will be fitted
        </span>
        <span className={styles.spacer} />
        <button
          className={buttonStyles.default}
          onClick={() => void suggest()}
          disabled={loading}
          title="Replace the table with the server's suggested values and heuristic bounds (discards your edits)"
        >
          {loading ? "Suggesting..." : "Reset to suggested"}
        </button>
      </div>

      {error && <div className={styles.error}>{error}</div>}

      {params.length > 0 && (
        <div className={styles.scroll}>
          <table className={styles.table}>
            <thead>
              <tr>
                <th className={styles.fitCol} title="Fit all / none">
                  <Checkbox name="calib-fit-all" value={allState} onChange={() => setAllFit(allState !== true)} />
                </th>
                <th>Parameter</th>
                <th>Start value</th>
                <th>Lower</th>
                <th>Upper</th>
                <th>Scale</th>
                <th title="heuristic: suggested from the model value, not from data. user: you set it.">Bounds</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {params.map((p, i) => {
                const issues = rowIssues(p);
                return (
                  <tr key={p.id} className={clsx(!p.fit && styles.fixed, issues.length > 0 && styles.bad)}>
                    <td className={styles.fitCol}>
                      <Checkbox name={`calib-fit-${p.id}`} value={p.fit} onChange={(fit) => update(i, { fit })} />
                    </td>
                    <td className={styles.id}>{p.id}</td>
                    <td>
                      <NumberBox name={`calib-value-${p.id}`} className={styles.num} value={p.value} onChange={(value) => update(i, { value })} />
                    </td>
                    <td>
                      <NumberBox name={`calib-lower-${p.id}`} className={styles.num} value={p.lower} onChange={(lower) => update(i, { lower })} />
                    </td>
                    <td>
                      <NumberBox name={`calib-upper-${p.id}`} className={styles.num} value={p.upper} onChange={(upper) => update(i, { upper })} />
                    </td>
                    <td>
                      <Select
                        name={`calib-scale-${p.id}`}
                        aria-label={`Search scale for ${p.id}`}
                        value={p.scale}
                        options={{ lin: "lin", log10: "log10" }}
                        onChange={(scale) => update(i, { scale: scale as FitParameter["scale"] })}
                      />
                    </td>
                    <td>
                      <span
                        className={clsx(styles.badge, p.boundSource === "user" && styles.user)}
                        title={p.boundSource === "heuristic" ? "Heuristic bounds around the model value; check they are biologically plausible" : "Bounds you set"}
                      >
                        {p.boundSource}
                      </span>
                    </td>
                    <td className={styles.issue}>{issues.join("; ")}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {!loading && !error && params.length === 0 && <div className={styles.empty}>The model has no global parameters to fit.</div>}

      {validation && (
        <div className={styles.validation}>
          {validation.ok && validation.warnings.length === 0 && <div className={styles.ok}>Problem is valid.</div>}
          {validation.errors.map((m, i) => (
            <div key={`e${i}`} className={styles.error}>
              {m}
            </div>
          ))}
          {validation.warnings.map((m, i) => (
            <div key={`w${i}`} className={styles.warning}>
              {m}
            </div>
          ))}
        </div>
      )}
    </div>
  );
};

export default ParamsStep;
