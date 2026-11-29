import { useAtomValue, useAtom, atom, useSetAtom } from "jotai";

import styles from "./results.module.css";
import vstyles from "./visuals/visuals.module.css";

import SelectProperty from "@/components/property-list/SelectProperty";
import BooleanProperty from "@/components/property-list/BooleanProperty";
import NumericProperty from "@/components/property-list/NumericProperty";
import PropertyList from "@/components/property-list/PropertyList";
import ArrayBarChart3D from "./visuals/ArrayBarChart3D";
import { Allotment } from "allotment";

import { simulationResultAtom } from "@/globals/simulation";
import { PALETTES } from "@/features/colors";
import {
  graphSettingsAtom,
  updateGraphSettingsAtom,
} from "@/globals/graphPresets";
import {
  SIGN_SCHEME,
  STEADY_STATE_3D_TITLES,
  steadyState3DMatrix,
} from "./generateSteadyState3DParameters";

const ITEMS = [
  "Concentration Control",
  "Flux Control",
  "Elasticities",
  "Jacobian",
] as const;

export type SteadyState3DItem = (typeof ITEMS)[number];

const SHORT: Record<SteadyState3DItem, string> = {
  "Concentration Control": "Concentration CC",
  "Flux Control": "Flux CC",
  Elasticities: "Elasticities",
  Jacobian: "Jacobian",
};

// eslint-disable-next-line
export const steadyState3DItemAtom = atom<SteadyState3DItem>(
  "Concentration Control",
);
// eslint-disable-next-line
export const steadyState3DSchemeAtom = atom<string>(SIGN_SCHEME);

const SCHEME_OPTIONS = Object.fromEntries(
  [SIGN_SCHEME, ...Object.keys(PALETTES)].map((n) => [n, n]),
);

const SteadyState3DPanel = () => {
  const result = useAtomValue(simulationResultAtom);
  const graphSettings = useAtomValue(graphSettingsAtom);
  const updateGraphSettings = useSetAtom(updateGraphSettingsAtom);
  const [item, setItem] = useAtom(steadyState3DItemAtom);
  const [scheme, setScheme] = useAtom(steadyState3DSchemeAtom);

  const handleSettingsChangeFor = (
    setting: keyof (typeof graphSettings)["steadyState3d"],
  ): ((newValue: unknown) => void) => {
    return (newValue) => {
      updateGraphSettings({
        ...graphSettings,
        steadyState3d: { ...graphSettings.steadyState3d, [setting]: newValue },
      });
    };
  };

  if (result?.type !== "steadyState") {
    return null;
  }

  const isEmpty = !steadyState3DMatrix(result, item)?.values.length;

  return (
    <div className={styles.panel}>
      <Allotment vertical>
        <div className={vstyles.chart3DPane}>
          <div
            className={vstyles.segmented}
            role="group"
            aria-label="Matrix to plot"
          >
            {ITEMS.map((i) => (
              <button
                key={i}
                type="button"
                aria-pressed={i === item}
                title={STEADY_STATE_3D_TITLES[i]}
                onClick={() => setItem(i)}
              >
                {SHORT[i]}
              </button>
            ))}
            <span className={vstyles.hint}>Drag to rotate, scroll to zoom</span>
          </div>

          {isEmpty ? (
            <p className={vstyles.empty}>
              No {STEADY_STATE_3D_TITLES[item].toLowerCase()}: the model needs
              at least one reaction and one floating species.
            </p>
          ) : (
            <ArrayBarChart3D result={result} item={item} scheme={scheme} />
          )}
        </div>

        <Allotment.Pane preferredSize={130}>
          <div className={vstyles.settings}>
            <PropertyList alignment="leftSmall">
              <SelectProperty
                name="Color Scheme"
                value={scheme}
                options={SCHEME_OPTIONS}
                onChange={setScheme}
              />
              <BooleanProperty
                name="Autoscale Z"
                value={graphSettings.steadyState3d.isAutoScaledZ}
                onChange={handleSettingsChangeFor("isAutoScaledZ")}
              />
              {!graphSettings.steadyState3d.isAutoScaledZ && (
                <NumericProperty
                  name="Z Minimum"
                  value={graphSettings.steadyState3d.minZ}
                  onChange={handleSettingsChangeFor("minZ")}
                  validator={(newValue) =>
                    newValue < graphSettings.steadyState3d.maxZ ||
                    `Must be below Z Maximum (${graphSettings.steadyState3d.maxZ})`
                  }
                />
              )}
              {!graphSettings.steadyState3d.isAutoScaledZ && (
                <NumericProperty
                  name="Z Maximum"
                  value={graphSettings.steadyState3d.maxZ}
                  onChange={handleSettingsChangeFor("maxZ")}
                  validator={(newValue) =>
                    newValue > graphSettings.steadyState3d.minZ ||
                    `Must be above Z Minimum (${graphSettings.steadyState3d.minZ})`
                  }
                />
              )}
            </PropertyList>
          </div>
        </Allotment.Pane>
      </Allotment>
    </div>
  );
};

export default SteadyState3DPanel;
