/** Side inspector for one node: rename, initial value, rate law, compartment, annotations, delete. Every change is an op. */
import { useState } from "react";
import buttonStyles from "@/components/Button.module.css";
import IconButton from "@/components/IconButton";
import TrashIcon from "@/assets/icons/TrashIcon.svg?react";
import { nitroCall } from "@/nitro/engine";
import styles from "./PathwayWorkspace.module.css";
import { findRateLaw, findValue, reactionOf, speciesOf, type Op, type PathwayGraph, type PathwayNode } from "./logic";

const QUALIFIERS = ["is", "isVersionOf", "hasVersion", "hasPart", "isPartOf", "isHomologTo", "isDescribedBy",
  "isEncodedBy", "encodes", "occursIn", "hasProperty", "isPropertyOf", "hasTaxon"];
const DBS = [
  { id: "chebi", name: "ChEBI" },
  { id: "uniprot", name: "UniProt" },
  { id: "go", name: "GO" },
];

type SearchHit = { uri: string; label: string; db: string };

export interface InspectorProps {
  node: PathwayNode;
  graph: PathwayGraph;
  antimony: string;
  busy: boolean;
  onEdit: (ops: Op[]) => void;
}

/** Text input that emits on Enter/blur only when changed; Esc reverts. */
const Field = ({ value, onCommit, mono, label, multiline }: {
  value: string; onCommit: (v: string) => void; mono?: boolean; label: string; multiline?: boolean;
}) => {
  const commit = (el: HTMLInputElement | HTMLTextAreaElement) => {
    const v = el.value.trim();
    if (v && v !== value) onCommit(v);
    else el.value = value;
  };
  const keys = (e: React.KeyboardEvent<HTMLInputElement | HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !(multiline && e.shiftKey)) { e.preventDefault(); (e.target as HTMLElement).blur(); }
    if (e.key === "Escape") { (e.target as HTMLInputElement).value = value; (e.target as HTMLElement).blur(); }
  };
  const cls = `${styles.input} ${mono ? styles.mono : ""}`;
  return multiline ? (
    <textarea key={value} aria-label={label} className={cls} rows={2} defaultValue={value} onBlur={(e) => commit(e.target)} onKeyDown={keys} />
  ) : (
    <input key={value} aria-label={label} className={cls} defaultValue={value} onBlur={(e) => commit(e.target)} onKeyDown={keys} />
  );
};

const Inspector = ({ node, graph, antimony, busy, onEdit }: InspectorProps) => {
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [query, setQuery] = useState(node.label || node.id);
  const [db, setDb] = useState("chebi");
  const [qualifier, setQualifier] = useState("is");
  const [hits, setHits] = useState<SearchHit[] | null>(null);
  const [searching, setSearching] = useState(false);
  const [searchNote, setSearchNote] = useState<string | null>(null);

  const isRx = node.kind === "reaction";
  const value = node.value != null ? String(node.value) : findValue(antimony, node.id) ?? "";
  const rateLaw = node.rateLaw ?? findRateLaw(antimony, node.id) ?? "";

  const side = (role: string) =>
    graph.edges.filter((e) => e.role === role && reactionOf(e) === node.id)
      .map((e) => (e.stoich !== 1 ? `${e.stoich} ${speciesOf(e)}` : speciesOf(e)));
  const usedBy = graph.edges.filter((e) => speciesOf(e) === node.id).map(reactionOf);

  const search = async () => {
    setSearching(true);
    setSearchNote(null);
    try {
      const r = await nitroCall<{ results: SearchHit[]; offline: boolean }>(
        "pathway.searchAnnotation", { query, db }, { model: antimony });
      setHits(r.results);
      if (r.offline) setSearchNote("Offline: the online database was not reachable, so results may be incomplete.");
    } catch (e) {
      setHits(null);
      setSearchNote(e instanceof Error ? e.message : String(e));
    } finally {
      setSearching(false);
    }
  };

  return (
    <div className={styles.inspector}>
      <div className={styles.inspHead}>
        <span className={styles.kind}>{isRx ? "Reaction" : node.kind === "boundary" ? "Boundary species" : "Species"}</span>
        <span className={styles.mono}>{node.id}</span>
      </div>

      {!isRx && (
        <label className={styles.row}>
          <span>Id</span>
          <Field label="Species id" mono value={node.id} onCommit={(v) => onEdit([{ op: "renameSpecies", id: node.id, newId: v }])} />
        </label>
      )}
      {!isRx && (
        <label className={styles.row}>
          <span>Initial</span>
          <Field label="Initial value" mono value={value}
            onCommit={(v) => onEdit([{ op: "setValue", id: node.id, value: Number.isFinite(Number(v)) ? Number(v) : v }])} />
        </label>
      )}
      {isRx && (
        <div className={styles.row}>
          <span>Equation</span>
          <span className={`${styles.mono} ${styles.wrap}`}>
            {(side("reactant").join(" + ") || "∅") + " → " + (side("product").join(" + ") || "∅")}
            {side("modifier").length > 0 && `  (mod: ${side("modifier").join(", ")})`}
          </span>
        </div>
      )}
      {isRx && (
        <label className={styles.row}>
          <span>Rate law</span>
          <Field label="Rate law" mono multiline value={rateLaw} onCommit={(v) => onEdit([{ op: "setRateLaw", id: node.id, rate: v }])} />
        </label>
      )}
      {!isRx && (
        <div className={styles.row}>
          <span>Compartment</span>
          <span className={styles.mono}>{node.compartment ?? "default"}</span>
        </div>
      )}
      {!isRx && (
        <div className={styles.row}>
          <span>Used by</span>
          <span className={`${styles.mono} ${styles.wrap}`}>{usedBy.length ? [...new Set(usedBy)].join(", ") : "no reactions"}</span>
        </div>
      )}

      <div className={styles.sectionTitle}>Annotations</div>
      {node.annotations.length === 0 && <div className={styles.dimText}>None.</div>}
      {node.annotations.map((a) => (
        <div key={a.qualifier + a.uri} className={styles.annRow}>
          <span className={styles.qual}>{a.qualifier}</span>
          <a className={`${styles.mono} ${styles.wrap}`} href={a.uri} target="_blank" rel="noreferrer">{a.uri}</a>
          <IconButton size="small" label={`Remove annotation ${a.uri}`} disabled={busy}
            onClick={() => onEdit([{ op: "unannotate", id: node.id, qualifier: a.qualifier, uri: a.uri }])}>
            <TrashIcon width="1em" height="1em" />
          </IconButton>
        </div>
      ))}
      <form className={styles.searchRow} onSubmit={(e) => { e.preventDefault(); if (query.trim()) void search(); }}>
        <input aria-label="Annotation search" className={styles.input} value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Search terms" />
        <select aria-label="Database" title="Database" className={styles.input} value={db} onChange={(e) => setDb(e.target.value)}>
          {DBS.map((d) => <option key={d.id} value={d.id}>{d.name}</option>)}
        </select>
        <button type="submit" className={buttonStyles.default} disabled={searching || !query.trim()} title="Search annotation databases">
          {searching ? "Searching…" : "Search"}
        </button>
      </form>
      {searchNote && <div className={styles.dimText}>{searchNote}</div>}
      {hits && (
        <>
          <label className={styles.row}>
            <span>Qualifier</span>
            <select aria-label="Qualifier" title="Qualifier for added annotations" className={styles.input} value={qualifier} onChange={(e) => setQualifier(e.target.value)}>
              {QUALIFIERS.map((q) => <option key={q}>{q}</option>)}
            </select>
          </label>
          {hits.length === 0 && <div className={styles.dimText}>No matches.</div>}
          <div className={styles.hits}>
            {hits.map((h) => (
              <div key={h.uri} className={styles.annRow}>
                <span className={styles.qual}>{h.db}</span>
                <span className={`${styles.wrap} ${styles.clamp}`} title={`${h.label}\n${h.uri}`}>{h.label}</span>
                <button className={buttonStyles.default} disabled={busy || node.annotations.some((a) => a.uri === h.uri)}
                  title={`Annotate ${node.id} ${qualifier} ${h.uri}`}
                  onClick={() => onEdit([{ op: "annotate", id: node.id, qualifier, uri: h.uri }])}>Add</button>
              </div>
            ))}
          </div>
        </>
      )}

      <div className={styles.deleteRow}>
        {confirmDelete ? (
          <>
            <span>Delete {node.id}?{!isRx && usedBy.length ? ` This also removes ${[...new Set(usedBy)].join(", ")}.` : ""}</span>
            <button className={buttonStyles.default} title={`Confirm deleting ${node.id}`} disabled={busy}
              onClick={() => { setConfirmDelete(false); onEdit([isRx ? { op: "removeReaction", id: node.id } : { op: "removeSpecies", id: node.id, cascade: true }]); }}>Delete</button>
            <button className={buttonStyles.default} onClick={() => setConfirmDelete(false)}>Cancel</button>
          </>
        ) : (
          <button className={buttonStyles.default} title={`Delete ${node.id} (asks first)`} disabled={busy} onClick={() => setConfirmDelete(true)}>
            <TrashIcon width="1em" height="1em" /> Delete {isRx ? "reaction" : "species"}
          </button>
        )}
      </div>
    </div>
  );
};

export default Inspector;
