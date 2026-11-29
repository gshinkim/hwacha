import type { Palette } from "@/features/colors";
import type { IridiumDataV4 } from "./v4_steadyState3D";

/** Adds the plot's X-axis variable and line palette, which used to reset on every open. */
export type IridiumDataV5 = Omit<IridiumDataV4, "versionTag"> & {
  versionTag: 5;
  /** null: the simulator's default (time), which the model load picks; so is an id the model no longer has. */
  independentVariable: string | null;
  palette: Palette;
};

export const migrateIridiumDataV4V5 = (data: IridiumDataV4): IridiumDataV5 => ({
  ...data,
  versionTag: 5,
  independentVariable: null,
  palette: "Custom",
});
