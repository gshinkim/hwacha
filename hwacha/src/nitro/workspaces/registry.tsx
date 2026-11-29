/**
 * Wide workspaces opened from the sidebar's lower group, shown in the right-hand pane in place of Results.
 * One entry per feature; each feature owns only its own folder under src/nitro/.
 */
import PythonIcon from "@/assets/icons/PythonIcon.svg?react";
import LayersIcon from "@/assets/icons/LayersIcon.svg?react";
import CheckIcon from "@/assets/icons/CheckIcon.svg?react";
import PencilIcon from "@/assets/icons/PencilIcon.svg?react";
import CalibrationWorkspace from "../calibration/CalibrationWorkspace";
import ValidationWorkspace from "../validation/ValidationWorkspace";
import PathwayWorkspace from "../pathway/PathwayWorkspace";
import ScriptWorkspace from "../scripts/ScriptWorkspace";

export interface Workspace {
  /** Shown as the tooltip and the button label. */
  name: string;
  /** Short label under the icon (Sidebar shows at most ~6 chars well). */
  short: string;
  /** Tab label in the right-hand pane, Iridium style. */
  tab: string;
  icon: React.ComponentType<{ width: string; height: string }>;
  Component: React.ComponentType<{ onClose: () => void }>;
}

export const WORKSPACES: Workspace[] = [
  { name: "Pathway editor", tab: "Pathway", short: "Path", icon: PencilIcon, Component: PathwayWorkspace },
  { name: "Calibrate to data", tab: "Calibrate", short: "Fit", icon: LayersIcon, Component: CalibrationWorkspace },
  { name: "Validate model", tab: "Validate", short: "Check", icon: CheckIcon, Component: ValidationWorkspace },
  { name: "Python scripts", tab: "Scripts", short: "Script", icon: PythonIcon, Component: ScriptWorkspace },
];
