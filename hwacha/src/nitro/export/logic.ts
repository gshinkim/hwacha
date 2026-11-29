/** Desktop-Iridium exports (server/features/export.py) and `@simulate` recording. */
import { nitroCall } from "@/nitro/engine";
import { promptDownloadString, promptDownloadUrl } from "@/features/download";
import type { EditableTimeCourseParameters } from "@/globals/settings";

/** Appends `@simulate expN: {...}` in its own metadata comment, picking the first unused expN. */
export const appendSimulateBlock = (
  text: string,
  { startTime, endTime, numberOfPoints }: EditableTimeCourseParameters,
): { content: string; name: string } => {
  const used = new Set(
    [...text.matchAll(/@simulate\s+(\w+)/g)].map((m) => m[1]),
  );
  let i = 1;
  while (used.has(`exp${i}`)) i++;
  const name = `exp${i}`;
  const block = `/*\n@simulate ${name}: { timestart: ${startTime}, timeend: ${endTime}, points: ${numberOfPoints} }\n*/\n`;
  const sep =
    text === "" || text.endsWith("\n\n")
      ? ""
      : text.endsWith("\n")
        ? "\n"
        : "\n\n";
  return { content: text + sep + block, name };
};

export type ExportKind = "sbml" | "python" | "sedml" | "omex";

const EXT: Record<ExportKind, string> = {
  sbml: "xml",
  python: "py",
  sedml: "sedml",
  omex: "omex",
};

/** The engine's export of `model` as text (omex: base64), named `<base>.<ext>`; the Export menu and the app bridge. */
export const fetchExport = async (
  kind: ExportKind,
  model: string,
  base: string,
  tc: EditableTimeCourseParameters,
) => {
  const out = await nitroCall<Record<string, string>>(`export.${kind}`, tc, {
    model,
  });
  return { filename: `${base}.${EXT[kind]}`, data: out[kind] };
};

/** Asks the engine for the export and downloads it as `<base>.<ext>`. */
export const exportModel = async (
  kind: ExportKind,
  model: string,
  base: string,
  tc: EditableTimeCourseParameters,
) => {
  const { filename: name, data } = await fetchExport(kind, model, base, tc);
  const out = { [kind]: data };
  if (kind !== "omex") return promptDownloadString(name, out[kind], EXT[kind]);
  const bytes = Uint8Array.from(atob(out.omex), (c) => c.charCodeAt(0));
  const url = URL.createObjectURL(
    new Blob([bytes], { type: "application/zip" }),
  );
  promptDownloadUrl(name, url);
  URL.revokeObjectURL(url);
};
