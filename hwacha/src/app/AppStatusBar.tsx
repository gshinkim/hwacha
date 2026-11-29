import { useAtomValue } from "jotai";

import styles from "./AppStatusBar.module.css";
import buttonStyles from "@/components/Button.module.css";
import PulseLoader from "@/components/PulseLoader";
import { StatusBar, StatusBarItem } from "@/components/StatusBar";

import CheckIcon from "@/assets/icons/CheckIcon.svg?react";
import CrossIcon from "@/assets/icons/CrossIcon.svg?react";
import WarningIcon from "@/assets/icons/WarningIcon.svg?react";

import {
  variablesAtom,
  variableSettingssAtom,
  modelStatusAtom,
} from "@/globals/model";
import { independentVariableAtom } from "@/globals/settings";
import { isSimulatingAtom, simulationResultAtom } from "@/globals/simulation";
import { hasActiveProjectAtom } from "@/globals/project";
import { isSavingAtom } from "@/globals/saving";
import { useCallback, useEffect, useRef, useState } from "react";
import { Tooltip } from "@/components/Tooltip";
import { nitroCall, NITRO_URL } from "@/nitro/engine";
import { THEMES, themeLabel } from "@/features/theme";
import {
  themeAtom,
  themeOptionAtom,
  type ThemeOption,
} from "@/globals/appearance";
import { atom, useAtom, useSetAtom } from "jotai";

const ModelStatusItem = () => {
  const status = useAtomValue(modelStatusAtom);
  const isSimulating = useAtomValue(isSimulatingAtom);

  switch (status.type) {
    case "loading":
      return (
        <StatusBarItem className={styles.itemLoading}>
          <PulseLoader size="4px" spacing="2px" />
          Model Loading
        </StatusBarItem>
      );

    case "success":
      if (isSimulating) {
        return (
          <StatusBarItem className={styles.itemSuccess}>
            <PulseLoader size="4px" spacing="2px" />
            Simulating
          </StatusBarItem>
        );
      } else {
        return (
          <StatusBarItem className={styles.itemSuccess}>
            <CheckIcon />
            Model Loaded
          </StatusBarItem>
        );
      }

    case "error":
      return (
        <>
          <StatusBarItem className={styles.itemFail}>
            <CrossIcon width="1em" height="1em" />
            {/* say what is wrong, not just that something is; full text on hover */}
            <span className={styles.failText} title={status.message}>
              Model Error:{" "}
              {status.message.replace(/^Exception: (Antimony: )?(Error in model string, )?/, "")}
            </span>
          </StatusBarItem>
        </>
      );
  }
};

// TODO: add unit tests for this
const MissingDataStatusItem = () => {
  const simulatorResult = useAtomValue(simulationResultAtom);
  const variables = useAtomValue(variablesAtom);
  const variableSettingss = useAtomValue(variableSettingssAtom);
  const independentVariable = useAtomValue(independentVariableAtom);

  if (!simulatorResult) {
    return null;
  }

  const haveSet = new Set();
  if (simulatorResult?.type === "timeCourse") {
    for (const column of simulatorResult.columns) {
      haveSet.add(column.title);
    }
  } else if (
    simulatorResult?.type === "parameterScan" &&
    simulatorResult.mode === "timeCourse"
  ) {
    for (const scan of simulatorResult.scans) {
      for (const column of scan.columns) {
        haveSet.add(column.title);
      }
    }
  } else if (
    simulatorResult?.type === "parameterScan" &&
    simulatorResult.mode === "steadyState"
  ) {
    haveSet.add(simulatorResult.parameter);
    for (const scan of simulatorResult.scans[0].concentrations) {
      haveSet.add(scan.name);
    }
  }

  const isSteadyState =
    simulatorResult.type === "steadyState" ||
    (simulatorResult.type === "parameterScan" &&
      simulatorResult.mode === "steadyState");
  if (isSteadyState) {
    return null;
  }

  const missingVariables = variables
    .filter((v) => variableSettingss[v.name]?.visible)
    .filter((v) => !haveSet.has(v.name));
  const misingIndependent =
    simulatorResult.type === "timeCourse" && !haveSet.has(independentVariable);
  if (missingVariables.length > 0 || misingIndependent) {
    return (
      <StatusBarItem>
        <WarningIcon className={styles.warningIcon} width="1em" height="1em" />
        Missing data for variables configured to display. Please resimulate.
      </StatusBarItem>
    );
  } else {
    return null;
  }
};

const MAX_DOTS = 3;
const SavingStatusItem = () => {
  const isSaving = useAtomValue(isSavingAtom);
  const [dots, setDots] = useState(0);

  useEffect(() => {
    if (isSaving) {
      const id = setInterval(() => {
        setDots((old) => (old % MAX_DOTS) + 1);
      }, 500);
      return () => clearInterval(id);
    }
  }, [isSaving]);

  if (isSaving) {
    return (
      <StatusBarItem className={styles.savingItem} align="end">
        Saving{".".repeat(dots)}
      </StatusBarItem>
    );
  } else {
    return null;
  }
};

export type EngineState = "connected" | "reconnecting" | "disconnected";

/** One failed ping after being connected means "reconnecting"; a second one means "disconnected". */
export const nextEngineState = (prev: EngineState, ok: boolean): EngineState =>
  ok ? "connected" : prev === "connected" ? "reconnecting" : "disconnected";

/**
 * Live engine state for the whole app. "reconnecting" until the first ping answers, so a cold start
 * does not flash "offline". Run buttons and the results pane read this to disable/explain themselves.
 */
export const engineStateAtom = atom<EngineState>("reconnecting");
/** Bump to re-ping the engine now (e.g. a "Retry" button in an offline banner). */
export const engineRetryAtom = atom(0);
export const ENGINE_OFFLINE_TITLE = "Nitro engine offline";

const PING_TIMEOUT_MS = 3000;
const POLL_MS: Record<EngineState, number> = {
  connected: 5000,
  reconnecting: 1000,
  disconnected: 4000,
};
const ENGINE_LABEL: Record<EngineState, string> = {
  connected: "Nitro",
  reconnecting: "Nitro: reconnecting",
  disconnected: "Nitro: offline",
};

const ping = () =>
  Promise.race([
    nitroCall("core.ping", {}),
    new Promise((_, reject) =>
      setTimeout(() => reject(new Error("ping timed out")), PING_TIMEOUT_MS),
    ),
  ]);

const EngineStatusItem = () => {
  const [state, setState] = useAtom(engineStateAtom);
  const retry = useAtomValue(engineRetryAtom);
  const [detail, setDetail] = useState("Connecting…");
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const stateRef = useRef(state);

  const check = useCallback(async () => {
    clearTimeout(timer.current);
    const t0 = performance.now();
    let ok = true;
    try {
      await ping();
      setDetail(`ping ${Math.round(performance.now() - t0)} ms`);
    } catch (e) {
      ok = false;
      setDetail(e instanceof Error ? e.message : String(e));
    }
    const next = nextEngineState(stateRef.current, ok);
    stateRef.current = next;
    setState(next);
    // self-rescheduling poll: `check` is assigned by the time the timer fires
    // eslint-disable-next-line react-hooks/immutability
    timer.current = setTimeout(check, POLL_MS[next]);
  }, [setState]);

  useEffect(() => {
    void check();
    return () => clearTimeout(timer.current);
  }, [check, retry]);

  const tip =
    state === "connected"
      ? `RoadRunner Nitro engine connected at ${NITRO_URL} (${detail}). Click to re-check.`
      : state === "reconnecting"
        ? `Reaching the Nitro engine at ${NITRO_URL}… Click to retry now.`
        : `Nitro engine not reachable at ${NITRO_URL} (${detail}). Start it with scripts/dev.sh or python3 server/nitro_server.py. Click to retry now.`;

  return (
    <Tooltip text={tip} side="top">
      <button
        type="button"
        className={styles.statusButton}
        data-engine={state}
        aria-label={tip}
        onClick={() => void check()}
      >
        <span className={styles.lamp} data-state={state} />
        {ENGINE_LABEL[state]}
      </button>
    </Tooltip>
  );
};

/** Inline banner for the results pane: says why runs are disabled and offers an immediate retry. */
export const EngineOfflineBanner = () => {
  const state = useAtomValue(engineStateAtom);
  const setRetry = useSetAtom(engineRetryAtom);
  if (state !== "disconnected") return null;
  return (
    <div role="alert" className={styles.offlineBanner}>
      <CrossIcon width="1em" height="1em" className={styles.errorIcon} />
      <span>
        Nitro engine offline at {NITRO_URL}. Simulations are disabled until it
        reconnects. Start it with scripts/dev.sh.
      </span>
      <button
        type="button"
        className={buttonStyles.default}
        title="Re-check the Nitro engine connection now"
        onClick={() => setRetry((n) => n + 1)}
      >
        Retry
      </button>
    </div>
  );
};

const THEME_CYCLE: ThemeOption[] = ["Automatic", ...THEMES];

const ThemeToggleItem = () => {
  const [option, setOption] = useAtom(themeOptionAtom);
  const resolved = useAtomValue(themeAtom);
  const next =
    THEME_CYCLE[(THEME_CYCLE.indexOf(option) + 1) % THEME_CYCLE.length];
  const current =
    option === "Automatic" ? `System (${resolved})` : themeLabel(option);
  const tip = `Theme: ${current}. Click for ${themeLabel(next)}.`;
  return (
    <Tooltip text={tip} side="top">
      <button
        type="button"
        className={styles.statusButton}
        aria-label={tip}
        onClick={() => setOption(next)}
      >
        <span className={styles.themeSwatch} aria-hidden />
        {current}
      </button>
    </Tooltip>
  );
};

const AppStatusBar = () => {
  const hasActiveProject = useAtomValue(hasActiveProjectAtom);
  return (
    <StatusBar>
      {hasActiveProject && <ModelStatusItem />}
      <MissingDataStatusItem />
      <SavingStatusItem />
      <StatusBarItem align="end" className={styles.compact}>
        <EngineStatusItem />
        <ThemeToggleItem />
      </StatusBarItem>
    </StatusBar>
  );
};

export default AppStatusBar;
