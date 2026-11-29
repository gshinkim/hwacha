/** Iridium's toolbar "Search BioModels" box: type, pick a result, it opens as a new model. Reuses features/biomodels. */
import { useEffect, useRef, useState } from "react";
import styles from "./shell.module.css";
import SearchBox from "@/components/input/SearchBox";
import { useSearchBiomodels, type BiomodelInfo } from "@/features/biomodels";
import { useProjectActions } from "@/globals/project";

const BiomodelsSearch = () => {
  const [term, setTerm] = useState("");
  const [open, setOpen] = useState(false);
  const [opening, setOpening] = useState<string | null>(null);
  const { biomodels, isLoading, error, searchBiomodels } = useSearchBiomodels();
  const { createNewProjectFromBiomodel } = useProjectActions();
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => void searchBiomodels(term, 20), [term, searchBiomodels]);
  useEffect(() => {
    const close = (e: MouseEvent) => root.current?.contains(e.target as Node) || setOpen(false);
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, []);

  const pick = async (info: BiomodelInfo) => {
    if (opening) return;
    setOpening(info.id);
    if (await createNewProjectFromBiomodel(info)) {
      setOpen(false);
      setTerm("");
    }
    setOpening(null);
  };

  return (
    <div className={styles.search} ref={root} onFocus={() => setOpen(true)} onKeyDown={(e) => e.key === "Escape" && setOpen(false)}>
      <SearchBox name="biomodelsSearch" value={term} onChange={(v) => { setTerm(v); setOpen(true); }} placeholder="Search BioModels" />
      {open && term.trim().length > 0 && (
        <div className={styles.searchResults} role="listbox" aria-label="BioModels results">
          {isLoading ? (
            <p className={styles.searchNote}>Searching…</p>
          ) : error ? (
            <p className={styles.searchNote}>BioModels search failed: {error}</p>
          ) : biomodels.length === 0 ? (
            <p className={styles.searchNote}>No models match “{term}”.</p>
          ) : (
            biomodels.map((b) => (
              <button
                key={b.id}
                role="option"
                aria-selected={false}
                className={styles.searchItem}
                disabled={opening !== null}
                title={`Open ${b.id} as a new model`}
                onClick={() => void pick(b)}
              >
                <span className={styles.searchName}>{opening === b.id ? "Opening… " : ""}{b.name}</span>
                <span className={styles.searchId}>{b.id}</span>
              </button>
            ))
          )}
        </div>
      )}
    </div>
  );
};

export default BiomodelsSearch;
