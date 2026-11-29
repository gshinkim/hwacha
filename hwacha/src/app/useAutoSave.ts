import { useEffect, useEffectEvent, useRef, type RefObject } from "react";
import { useSetAtom, useAtomValue } from "jotai";
import {
  SLICES,
  saveFullProjectAtom,
  savePartialProjectAtom,
  isSavingAtom,
  saveErrorAtom,
} from "@/globals/saving";
import { useToast } from "@/components/Toast";
import { activeProjectFileAtom, hasActiveProjectAtom } from "@/globals/project";
import type { ProjectData } from "@/features/savedData";

const SAVE_DEBOUNCE = 1_000;
const SLICE_KEYS = Object.keys(SLICES) as (keyof ProjectData)[];

/** Writes one slice of the project document a second after it last changed. */
const useAutoSavePartial = (
  key: keyof ProjectData,
  savingRef: RefObject<number>,
) => {
  const savePartial = useSetAtom(savePartialProjectAtom);
  const onSave = useEffectEvent(savePartial);
  const data = useAtomValue(SLICES[key].atom);
  const hasActiveProject = useAtomValue(hasActiveProjectAtom);
  // The project `data` belongs to, captured with it: closing or switching flushes through saveFullProjectAtom,
  // so a timer still pending from the previous project must not write into the next one.
  const projectId = useAtomValue(activeProjectFileAtom);

  // Skip saving on open since it is redundant.
  // This also makes sure that if a previous project's autosave runs (in the case the user
  // opens one before the setTimeout is fired) it does not go through.
  const canSaveRef = useRef(false);
  useEffect(() => {
    if (hasActiveProject) {
      canSaveRef.current = false;
      const id = setTimeout(() => {
        canSaveRef.current = true;
      }, SAVE_DEBOUNCE);

      return () => clearTimeout(id);
    }
  }, [hasActiveProject]);

  useEffect(() => {
    savingRef.current += 1;

    let ran = false;
    const id = setTimeout(() => {
      if (canSaveRef.current) {
        onSave({ [key]: data }, projectId).catch((e: unknown) =>
          console.warn("Autosave skipped:", e),
        );
      }
      savingRef.current -= 1;
      ran = true;
    }, SAVE_DEBOUNCE);

    return () => {
      if (!ran) {
        savingRef.current -= 1;
      }
      clearTimeout(id);
    };
  }, [key, data, projectId, savingRef]);
};

const useAutoSave = () => {
  const saveFull = useSetAtom(saveFullProjectAtom);

  const savingRef = useRef(0);
  const isSaving = useAtomValue(isSavingAtom);

  // Every failed write (autosave, flush, save before close) lands in saveErrorAtom; each new failure is shown once.
  const saveError = useAtomValue(saveErrorAtom);
  const { toast } = useToast();
  const showSaveError = useEffectEvent(toast);
  useEffect(() => {
    if (!saveError) return;
    showSaveError({
      type: "error",
      title: saveError.closing
        ? "Project not closed: it could not be saved"
        : "Project could not be saved",
      description: `${saveError.reason}${saveError.closing ? "" : " Your changes are kept in this window; saving is retried on the next change."}`,
    });
  }, [saveError]);

  useEffect(() => {
    if (import.meta.env.DEV) {
      // this popup is annoying because of hot reload
      return;
    }

    const handleUnload = (e: Event) => {
      if (savingRef.current > 0 || isSaving) {
        e.preventDefault();
      }
    };

    window.addEventListener("beforeunload", handleUnload);

    return () => window.removeEventListener("beforeunload", handleUnload);
  }, [savingRef, isSaving]);

  // Reload or quit: write what the debounced saves below have not written yet. Reload fires pagehide; the Mac app
  // never does on quit, so packaging/macos/main.swift calls window.hwachaFlush and waits for it before terminating.
  // Resolves once the write has committed, or at once when no project is open.
  // A hidden page (minimised window, other tab, WKWebView torn down) may never come back, so write then too.
  useEffect(() => {
    const flush = () =>
      void saveFull().catch((e: unknown) => console.warn("Flush failed:", e));
    const onHidden = () => {
      if (document.visibilityState === "hidden") flush();
    };
    const w = window as { hwachaFlush?: () => Promise<void> };
    w.hwachaFlush = () => saveFull();
    window.addEventListener("pagehide", flush);
    document.addEventListener("visibilitychange", onHidden);
    return () => {
      window.removeEventListener("pagehide", flush);
      document.removeEventListener("visibilitychange", onHidden);
      delete w.hwachaFlush;
    };
  }, [saveFull]);

  for (const key of SLICE_KEYS) {
    // SLICE_KEYS is a module constant, so the hooks run in the same order on every render
    // eslint-disable-next-line react-hooks/rules-of-hooks
    useAutoSavePartial(key, savingRef);
  }

  return null;
};

export default useAutoSave;
