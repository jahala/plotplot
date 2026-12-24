// Reads an agent step's folder the way contracts/agent-step.md says a runner must: whole, before
// anything runs, with every problem named by the file it is in.
//
//   node contracts/test/lib/agent-step.mjs <step folder>                 checks the folder
//   node contracts/test/lib/agent-step.mjs <step folder> <broken.json>   applies each break to the
//       folder in memory, and checks that problems are found in the files the break names, and in no other
//
// Exits 0 when the folder is sound (or every break is caught), 1 otherwise.
import { readFileSync, readdirSync } from "node:fs";
import { join, relative, sep } from "node:path";
import Ajv from "ajv/dist/2020.js";
import addFormats from "ajv-formats";

const contract = JSON.parse(readFileSync(new URL("../../agent-step.schema.json", import.meta.url), "utf8"));
const ajv = addFormats(new Ajv({ allErrors: true, strict: false }));
ajv.addSchema(contract);
const shape = (name) => ajv.getSchema(`${contract.$id}#/$defs/${name}`);

const NAME = "[a-z][a-z0-9-]*";
const LAYOUT = [
  /^(brief\.md|settings\.json|answer\.schema\.json)$/,
  new RegExp(`^cases/${NAME}/(case|input)\\.json$`),
  new RegExp(`^cases/${NAME}/graders/${NAME}\\.json$`),
  new RegExp(`^cases/${NAME}/fixtures/files/.+$`),
  new RegExp(`^cases/${NAME}/fixtures/tools/[^/]+\\.jsonl$`),
];

function load(folder) {
  return new Map(readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => join(e.parentPath ?? e.path, e.name))
    .map((file) => [relative(folder, file).split(sep).join("/"), readFileSync(file, "utf8")]));
}

/** Every problem in a step's files, each as { at, why }. */
function problems(files) {
  const found = [];
  const bad = (at, why) => void found.push({ at, why });
  const json = (at) => {
    if (!files.has(at)) return void bad(at, "missing");
    try { return JSON.parse(files.get(at)); } catch (e) { bad(at, e.message); }
  };
  const shaped = (at, value, name) => {
    if (value === undefined) return false;
    const check = shape(name);
    if (check(value)) return true;
    bad(at, ajv.errorsText(check.errors));
    return false;
  };
  const compiles = (at, schema) => {
    try { new Ajv({ strict: false }).compile(schema); return true; } catch (e) { bad(at, e.message); return false; }
  };

  for (const at of files.keys()) if (!LAYOUT.some((l) => l.test(at))) bad(at, "the format has no such file");

  if (!files.has("brief.md")) bad("brief.md", "missing");
  else if (!/^version: [1-9]\d*\r?\n[\s\S]*\S/.test(files.get("brief.md"))) bad("brief.md", "the first line is not `version: <n>`, or nothing follows it");

  const answer = json("answer.schema.json");
  const answerHolds = answer !== undefined && compiles("answer.schema.json", answer);
  const settings = json("settings.json");
  const settled = shaped("settings.json", settings, "settings");
  const tools = settled ? settings.tools : [];
  if (settled && answerHolds && settings.decision) {
    for (const f of [settings.decision.answer, settings.decision.confidence]) {
      if (!answer.required?.includes(f)) bad("settings.json", `the decision reads ${f}, which answer.schema.json does not require`);
    }
  }

  const cases = new Set([...files.keys()].map((at) => at.match(new RegExp(`^cases/(${NAME})/`))?.[1]).filter(Boolean));
  if (!cases.size) bad("cases/", "a step needs at least one case");
  for (const name of cases) {
    const at = `cases/${name}/`;
    const inCase = (folder) => [...files.keys()].filter((f) => f.startsWith(at + folder));
    const run = json(`${at}case.json`);
    const sized = shaped(`${at}case.json`, run, "case");
    json(`${at}input.json`);

    for (const file of inCase("fixtures/tools/")) {
      const tool = file.slice(`${at}fixtures/tools/`.length, -".jsonl".length);
      if (settled && !tools.includes(tool)) bad(file, `settings.json gives the step no tool called ${tool}`);
      for (const line of files.get(file).split("\n").filter(Boolean)) {
        try { shaped(file, JSON.parse(line), "standin"); } catch (e) { bad(file, e.message); }
      }
    }

    const graders = inCase("graders/");
    if (!graders.length) bad(`${at}graders/`, "a case needs at least one grader");
    for (const file of graders) {
      const grader = json(file);
      if (!shaped(file, grader, "grader")) continue;
      if (grader.type === "schema") compiles(file, grader.schema);
      if (grader.type === "pattern") try { new RegExp(grader.pattern, "u"); } catch (e) { bad(file, e.message); }
      if (grader.type === "tool-used" && settled && !tools.includes(grader.tool)) bad(file, `settings.json gives the step no tool called ${grader.tool}`);
      if (grader.type === "agreement" && sized && run.runs < 2) bad(file, "agreement needs at least two runs");
      if (grader.type === "rubric" && settled && grader.provider === settings.provider) bad(file, "the grader comes from the step's own maker");
    }
  }
  return found;
}

const [folder, broken] = process.argv.slice(2);
const files = load(folder);
let failed = false;
if (!broken) {
  for (const { at, why } of problems(files)) { console.log(`${at}: ${why}`); failed = true; }
} else {
  for (const { says, files: changes, problems_at } of JSON.parse(readFileSync(broken, "utf8"))) {
    const changed = new Map(files);
    for (const [at, content] of Object.entries(changes)) {
      if (content === null) changed.delete(at);
      else changed.set(at, typeof content === "string" ? content : JSON.stringify(content));
    }
    const found = problems(changed);
    const caught = [...new Set(found.map((p) => p.at))].sort().join("\n") === [...problems_at].sort().join("\n");
    console.log(`${caught ? "ok" : "not ok"} - agent-step: refused, ${says}${caught ? "" : ` (found ${JSON.stringify(found)})`}`);
    failed ||= !caught;
  }
}
process.exitCode = failed ? 1 : 0;
