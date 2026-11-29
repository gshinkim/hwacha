/**
 * Pathway editor: the model drawn as species/reaction graph (pathway.graph), edited through pathway.edit ops.
 * Edits never touch the editor directly: they build a pending antimony shown as a diff + validation Report,
 * and "Apply to model" writes it with updateEditorContentAtom. A docked AI chat turns proposals into pending diffs too.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useAtom, useAtomValue, useSetAtom, useStore } from "jotai";
import buttonStyles from "@/components/Button.module.css";
import IconButton from "@/components/IconButton";
import CrossIcon from "@/assets/icons/CrossIcon.svg?react";
import PlusIcon from "@/assets/icons/PlusIcon.svg?react";
import { editorContentAtom } from "@/globals/model";
import { activeProjectFileAtom } from "@/globals/project";
import { projectChatAtom, savePathwayChatAtom, type ChatMessage } from "@/globals/chat";
import { currentRightPanelAtom } from "@/globals/layout";
import { nitroCall } from "@/nitro/engine";
import AiChat from "@/nitro/ai/AiChat";
import Board, { type View } from "./Board";
import Inspector from "./Inspector";
import styles from "./PathwayWorkspace.module.css";
import { fitView, lineDiff, nextId, placeNodes, type Op, type PathwayGraph, type Pos, type Report } from "./logic";

import { applyPathwayAtom, discardPathwayAtom, pathwayBaseAtom, pathwayPendingAtom, stagePathwayEditAtom } from "./commands";

type Tool = "select" | "species" | "reaction";
// The pending edit lives in ./commands (shared with the app bridge); re-exported for globals/saving.ts and tests.
export { pathwayPendingAtom, type Pending } from "./commands";

const VERDICT_CLASS: Record<string, string> = { pass: styles.pass, fail: styles.fail, error: styles.fail, inconclusive: styles.warn };

const PathwayWorkspace = ({ onClose }: { onClose: () => void }) => {
  const editor = useAtomValue(editorContentAtom);
  const setRightPanel = useSetAtom(currentRightPanelAtom);
  const stageEdit = useSetAtom(stagePathwayEditAtom);
  const applyPending = useSetAtom(applyPathwayAtom);
  const discardPending = useSetAtom(discardPathwayAtom);

  const [pending, setPending] = useAtom(pathwayPendingAtom);
  const base = useAtomValue(pathwayBaseAtom);
  // The chat below is saved with the project (globals/chat.ts); read once, as AiChat only takes it on mount.
  const store = useStore();
  const [chatAtOpen] = useState(() => ({ owner: store.get(activeProjectFileAtom), messages: store.get(projectChatAtom).pathway }));
  const savePathwayChat = useSetAtom(savePathwayChatAtom);
  const onChatChange = useCallback(
    (messages: ChatMessage[]) => savePathwayChat({ owner: chatAtOpen.owner, messages }),
    [savePathwayChat, chatAtOpen],
  );
  const [graph, setGraph] = useState<PathwayGraph | null>(null);
  const [graphError, setGraphError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [selection, setSelection] = useState<string[]>([]);
  const [tool, setTool] = useState<Tool>("select");
  const [armed, setArmed] = useState<string | null>(null);
  const [drag, setDrag] = useState<Map<string, Pos>>(new Map());
  const [view, setView] = useState<View>({ x: 0, y: 0, k: 1 });
  const [showDiff, setShowDiff] = useState(true);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const fitted = useRef(false);

  // Refresh the graph (debounced) whenever the text it reflects changes.
  useEffect(() => {
    let stale = false;
    const t = setTimeout(() => {
      nitroCall<PathwayGraph>("pathway.graph", { antimony: base }, { model: base })
        .then((g) => {
          if (stale) return;
          setGraph(g);
          setGraphError(null);
          setDrag((previous) => {
            if (!previous.size) return previous;
            const next = new Map(previous);
            for (const { id, x, y } of g.nodes) {
              const p = next.get(id);
              if (p && p.x === x && p.y === y) next.delete(id);
            }
            return next;
          });
        })
        .catch((e: unknown) => { if (!stale) setGraphError(e instanceof Error ? e.message : String(e)); });
    }, 350);
    return () => { stale = true; clearTimeout(t); };
  }, [base]);

  const pos = useMemo(() => {
    const p = graph ? placeNodes(graph) : new Map<string, Pos>();
    for (const [id, q] of drag) if (p.has(id)) p.set(id, q);
    return p;
  }, [graph, drag]);

  const fit = useCallback(() => {
    const r = svgRef.current?.getBoundingClientRect();
    if (r) setView(fitView(pos, r.width, r.height, graph?.drawing));
  }, [graph, pos]);

  useEffect(() => {
    if (!fitted.current && graph && graph.nodes.length) { fitted.current = true; fit(); }
  }, [graph, fit]);

  const validate = (antimony: string) =>
    nitroCall<Report>("pathway.validateEdit", { antimony }, { model: antimony })
      .then((validation) => setPending((p) => (p && p.antimony === antimony ? { ...p, validation } : p)))
      .catch((e: unknown) => setError(`Validation failed to run: ${e instanceof Error ? e.message : String(e)}`));

  const edit = useCallback(async (ops: Op[]) => {
    setBusy(true);
    setError(null);
    try {
      await stageEdit({ ops });
      return true;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      return false;
    } finally {
      setBusy(false);
    }
  }, [stageEdit]);

  const propose = (antimony: string) => {
    setPending({ antimony, validation: null, source: "ai" });
    void validate(antimony);
  };

  const apply = async () => {
    if (!pending) return;
    setBusy(true);
    try {
      const r = await applyPending();
      if (r?.type === "failure") setError("Applied, but the editor reports the model failed to load. See the editor's error.");
    } finally {
      setBusy(false);
    }
  };

  const discard = () => { discardPending(); setDrag(new Map()); setError(null); };

  const clearDrag = (id: string, expected?: Pos) => setDrag((previous) => {
    if (!previous.has(id) || (expected && previous.get(id) !== expected)) return previous;
    const next = new Map(previous);
    next.delete(id);
    return next;
  });

  const ids = graph?.nodes.map((n) => n.id) ?? [];
  const compartment = graph?.nodes.find((n) => n.kind !== "reaction" && n.compartment)?.compartment ?? undefined;

  const boardClick = (p: Pos) => {
    if (tool === "species") {
      if (busy) return;
      const id = nextId("S", ids);
      void edit([
        { op: "addSpecies", id, ...(compartment ? { compartment } : {}), initial: 0 },
        { op: "setLayout", positions: { [id]: p } },
      ]);
      setSelection([id]);
      setTool("select");
    } else {
      setSelection([]);
      setArmed(null);
    }
  };

  const nodeClick = (id: string, additive: boolean) => {
    const node = graph?.nodes.find((n) => n.id === id);
    if (tool === "reaction" && node && node.kind !== "reaction") {
      if (busy) return;
      if (!armed) return setArmed(id);
      const rid = nextId("J", ids), k = `k_${rid}`;
      const a = pos.get(armed)!, b = pos.get(id)!;
      const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 + (armed === id ? 46 : 0) };
      void edit([
        { op: "addReaction", id: rid, reactants: [armed], products: [id], rate: `${k}*${armed}` },
        { op: "setValue", id: k, value: 0.1 },
        { op: "setLayout", positions: { [rid]: mid } },
      ]);
      setArmed(null);
      setTool("select");
      setSelection([rid]);
      return;
    }
    setSelection((s) => (additive ? (s.includes(id) ? s.filter((x) => x !== id) : [...s, id]) : [id]));
  };

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") { setTool("select"); setArmed(null); }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  const selected = graph?.nodes.filter((n) => selection.includes(n.id)) ?? [];
  const inspected = selected[selected.length - 1];
  const diff = useMemo(() => (pending ? lineDiff(editor, pending.antimony) : []), [editor, pending]);
  const changed = diff.filter((d) => d.kind !== " ").length;

  const hint =
    tool === "species" ? "Click the board to place a species. Esc cancels."
    : tool === "reaction" ? (armed ? `Reactant ${armed}: now click the product. New reactions use mass action k·[reactant] with k = 0.1; edit it in the inspector.` : "Click the reactant species.")
    : null;

  return (
    <div className={styles.root}>
      <div className={styles.toolbar}>
        <span className={styles.title}>Pathway editor</span>
        <button className={`${buttonStyles.default} ${tool === "species" ? styles.active : ""}`} disabled={busy || !graph}
          title="Add species: click the board to place it" onClick={() => { setTool(tool === "species" ? "select" : "species"); setArmed(null); }}>
          <PlusIcon width="1em" height="1em" /> Species
        </button>
        <button className={`${buttonStyles.default} ${tool === "reaction" ? styles.active : ""}`} disabled={busy || !graph}
          title="Add reaction: click a reactant species, then a product species" onClick={() => { setTool(tool === "reaction" ? "select" : "reaction"); setArmed(null); }}>
          <PlusIcon width="1em" height="1em" /> Reaction
        </button>
        <button className={buttonStyles.default} title="Fit the whole pathway in view" disabled={!graph} onClick={fit}>Fit</button>
        <button className={buttonStyles.default} title="Reset zoom to 100%" onClick={() => setView((v) => ({ ...v, k: 1 }))}>{Math.round(view.k * 100)}%</button>
        <span className={styles.spacer} />
        <button className={buttonStyles.default} title="Open the Python scripts workspace" onClick={() => {
            // Switching panels unmounts this editor, so an unapplied pending edit would be lost.
            if (pending && !window.confirm("Leave the pathway editor? The pending change has not been applied to the model and will be lost.")) return;
            setRightPanel("Python scripts");
          }}>Run scripts</button>
        <IconButton label="Close pathway editor" onClick={onClose}><CrossIcon width="1em" height="1em" /></IconButton>
      </div>

      <div className={styles.main}>
        <div className={styles.boardWrap}>
          {graph ? (
            <Board graph={graph} pos={pos} view={view} setView={setView} selection={selection} armed={armed}
              placing={tool !== "select"} busy={busy} svgRef={svgRef}
              onDrag={(id, p) => setDrag((d) => new Map(d).set(id, p))}
              onDragCancel={clearDrag}
              onDrop={(id, p) => {
                setDrag((d) => new Map(d).set(id, p));
                void edit([{ op: "setLayout", positions: { [id]: p } }]).then((ok) => {
                  if (!ok) clearDrag(id, p);
                });
              }}
              onNodeClick={nodeClick} onBoardClick={boardClick} />
          ) : (
            <div className={styles.empty}>{graphError ? `Could not build the graph: ${graphError}` : "Loading pathway…"}</div>
          )}
          {graph && graph.nodes.length === 0 && <div className={styles.empty}>No species or reactions yet. Use + Species.</div>}
          {hint && <div className={styles.hint}>{hint}</div>}
          {graph && graphError && <div className={`${styles.hint} ${styles.fail}`}>Graph is stale: {graphError}</div>}
        </div>

        <div className={styles.side}>
          <div className={styles.sideTop}>
            {inspected ? (
              <>
                {selected.length > 1 && <div className={styles.dimText}>{selected.length} selected: {selection.join(", ")}. Inspecting {inspected.id}.</div>}
                <Inspector key={inspected.id} node={inspected} graph={graph!} antimony={base} busy={busy} onEdit={(ops) => void edit(ops)} />
              </>
            ) : (
              <div className={styles.dimText}>
                Select a node to inspect it. Shift-click to select several for the AI. Drag to move, drag the board to pan, scroll to zoom.
                {graph && ` ${graph.nodes.filter((n) => n.kind !== "reaction").length} species, ${graph.nodes.filter((n) => n.kind === "reaction").length} reactions.`}
              </div>
            )}
          </div>
          <div className={styles.chat}>
            <AiChat
              compact
              context={{ antimony: base, pathway: { selection: selected } }}
              onProposal={propose}
              initialMessages={chatAtOpen.messages}
              onMessagesChange={onChatChange}
            />
          </div>
        </div>
      </div>

      {(pending || error) && (
        <div className={styles.pending}>
          {error && <div className={styles.fail}>{error}</div>}
          {pending && (
            <>
              <div className={styles.pendingHead}>
                <span>Pending {pending.source === "ai" ? "AI proposal" : "edit"}: {changed} changed line{changed === 1 ? "" : "s"}</span>
                {pending.validation ? (
                  <span className={VERDICT_CLASS[pending.validation.verdict]}>
                    {pending.validation.verdict}: {pending.validation.summary}
                  </span>
                ) : (
                  <span className={styles.dimText}>Validating…</span>
                )}
                <span className={styles.spacer} />
                <button className={buttonStyles.default} title={showDiff ? "Hide the text diff" : "Show the text diff"} onClick={() => setShowDiff(!showDiff)}>
                  {showDiff ? "Hide diff" : "Show diff"}
                </button>
                <button className={buttonStyles.default} title="Drop all pending changes" disabled={busy} onClick={discard}>Discard</button>
                <button className={buttonStyles.primary} title="Write the pending Antimony into the model editor" disabled={busy} onClick={() => void apply()}>Apply to model</button>
              </div>
              {pending.validation && pending.validation.findings.length > 0 && (
                <ul className={styles.findings}>
                  {pending.validation.findings.map((f, i) => (
                    <li key={i} className={f.severity === "error" ? styles.fail : f.severity === "warning" ? styles.warn : undefined}>
                      {f.severity}{f.where ? ` (${f.where})` : ""}: {f.message}
                    </li>
                  ))}
                </ul>
              )}
              {showDiff && (
                <pre className={styles.diff}>
                  {diff.map((d, i) =>
                    d.kind === " " ? null : (
                      <div key={i} className={d.kind === "+" ? styles.add : styles.del}>{d.kind} {d.text}</div>
                    ),
                  )}
                  {changed === 0 && <div className={styles.dimText}>No text changes.</div>}
                </pre>
              )}
            </>
          )}
        </div>
      )}
    </div>
  );
};

export default PathwayWorkspace;
