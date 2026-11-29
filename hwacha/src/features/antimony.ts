import { WorkerPool } from "./taskPool";
import { createWorker } from "./workers";

const antimonyWorkerPool = new WorkerPool(() => createWorker("antimony"), {
  maxWorkers: 1,
});

export const convertSbmlToAntimony = async (sbml: string): Promise<string> => {
  const result = (await antimonyWorkerPool.runTask(
    "convertSbmlToAntimony",
    {
      sbml,
    },
    null,
  )) as string;
  // Antimony carries the model equations but discards the SBML drawing packages.
  const document = new DOMParser().parseFromString(sbml, "application/xml");
  const layout = [
    "http://www.sbml.org/sbml/level3/version1/layout/version1",
    "http://projects.eml.org/bcb/sbml/level2",
  ].flatMap((ns) => Array.from(document.getElementsByTagNameNS(ns, "listOfLayouts")))
    .find((element) => element.parentElement?.localName === "model"
      || element.parentElement?.localName === "annotation" && element.parentElement.parentElement?.localName === "model");
  if (!layout) return result;
  const xml = new XMLSerializer().serializeToString(layout);
  const bytes = new TextEncoder().encode(xml);
  // Base64 keeps the XML (including Unicode or comment delimiters) inside one Antimony comment.
  const parts: string[] = [];
  for (let i = 0; i < bytes.length; i += 8192) {
    parts.push(String.fromCharCode(...bytes.subarray(i, i + 8192)));
  }
  return `${result.trimEnd()}\n\n/* @sbml-layout ${btoa(parts.join(""))} */\n`;
};

export const convertAntimonyToSbml = async (
  antimony: string,
): Promise<string> => {
  const result = (await antimonyWorkerPool.runTask(
    "convertAntimonyToSbml",
    {
      antimony,
    },
    null,
  )) as string;
  return result;
};
