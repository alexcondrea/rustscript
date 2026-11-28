#!/usr/bin/env node
// Stage 1 of Hybrid Pipeline Benchmark:
// Generates fast zero-cost local drafts with NVIDIA-Nemotron-3-Nano-4B (/no_think on Vulkan GPU)
// and runs `rsc check` + `rsc test` (<2ms) to see what passes for $0 vs what needs a Hydrogen fix pass.

import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "..");
const RSC = path.join(ROOT, "target/release/rsc");
const ROSETTA = fs.readFileSync(path.join(ROOT, "benchmarks/ROSETTA_STONE.md"), "utf8");
const LLAMA_SERVER = "/home/alexandru/.lmstudio/extensions/backends/llama.cpp-linux-x86_64-vulkan-avx2-2.67.0/llama-server";
const MODEL = "/home/alexandru/.lmstudio/models/lmstudio-community/NVIDIA-Nemotron-3-Nano-4B-GGUF/NVIDIA-Nemotron-3-Nano-4B-Q4_K_M.gguf";

const PORT = 18945;
const outDir = path.join(ROOT, "benchmarks/hybrid_bench");
fs.mkdirSync(outDir, { recursive: true });

function extractRsxCode(raw) {
  const cleaned = raw.replace(/<think>[\s\S]*?<\/think>/g, "").trim();
  const fenceMatch = cleaned.match(/```(?:rustscript|rsx|rust|swift|ts)?\s*\n([\s\S]*?)```/);
  if (fenceMatch) return fenceMatch[1].trim() + "\n";
  return cleaned.replace(/^```[a-zA-Z]*\s*\n/, "").replace(/\n```\s*$/, "").trim() + "\n";
}

function runRsc(subcmd, filePath) {
  try {
    const out = execFileSync(RSC, [subcmd, filePath], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    return { ok: true, output: out.trim() };
  } catch (err) {
    return { ok: false, output: `${err.stdout || ""}\n${err.stderr || ""}`.trim() };
  }
}

async function waitForServer(url, timeoutMs = 30000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const res = await fetch(`${url}/health`);
      if (res.ok) return;
    } catch {}
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error("Timed out waiting for llama-server");
}

const serverEnv = {
  ...process.env,
  LD_LIBRARY_PATH: `${path.dirname(LLAMA_SERVER)}:${process.env.LD_LIBRARY_PATH || ""}`,
};

const srv = spawn(
  LLAMA_SERVER,
  ["-m", MODEL, "--port", String(PORT), "-ngl", "99", "-c", "8192"],
  { env: serverEnv, stdio: "ignore" }
);
const cleanup = () => { try { srv.kill("SIGTERM"); } catch {} };
process.on("exit", cleanup);

try {
  await waitForServer(`http://127.0.0.1:${PORT}`);
  const tasks = [
    "benchmarks/tasks/01_courses.md",
    "benchmarks/tasks/02_invoice_billing.md",
    "benchmarks/tasks/03_auth_tokens.md",
    "benchmarks/tasks/04_fs_export.md",
  ];

  const report = [];
  for (const rel of tasks) {
    const name = path.basename(rel, ".md");
    const spec = fs.readFileSync(path.join(ROOT, rel), "utf8");
    const t0 = performance.now();

    const res = await fetch(`http://127.0.0.1:${PORT}/v1/chat/completions`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        messages: [
          {
            role: "system",
            content:
              "You write strict RustScript (.rsx) code following the Rosetta Stone below. Output ONLY a single ```rsx code block, with zero explanation.\n\n" +
              ROSETTA,
          },
          { role: "user", content: spec },
        ],
        chat_template_kwargs: { enable_thinking: false },
        temperature: 0.2,
        top_p: 0.95,
        repeat_penalty: 1.1,
        max_tokens: 1800,
      }),
    });

    const data = await res.json();
    const elapsedSec = (performance.now() - t0) / 1000;
    const compTok = data.usage?.completion_tokens ?? 0;
    const tokPerSec = (compTok / elapsedSec).toFixed(1);
    const raw = data.choices[0].message.content;
    const code = extractRsxCode(raw);

    const draftFile = path.join(outDir, `${name}_stage1_nemotron.rsx`);
    fs.writeFileSync(draftFile, code);

    const checkRes = runRsc("check", draftFile);
    const hasFunctions = code.includes("pub fn ") && code.includes("test ");
    let testRes = { ok: false, output: "skipped (missing fn/test or check failed)" };
    if (checkRes.ok && hasFunctions) {
      const rawTest = runRsc("test", draftFile);
      const zeroTests = rawTest.output.includes("0 passed; 0 failed");
      testRes = { ok: rawTest.ok && !zeroTests, output: rawTest.output };
    }
    const diagFile = path.join(outDir, `${name}_stage1_diag.txt`);
    fs.writeFileSync(diagFile, checkRes.ok ? testRes.output : checkRes.output);

    console.log(
      `[${name}] ${compTok} tok in ${elapsedSec.toFixed(1)}s (${tokPerSec} tok/s) | check=${checkRes.ok ? "PASS" : "FAIL"} | test=${testRes.ok ? "PASS" : "FAIL"}`
    );
    report.push({ name, compTok, elapsedSec: Number(elapsedSec.toFixed(2)), tokPerSec: Number(tokPerSec), checkOk: checkRes.ok, testOk: testRes.ok });
  }

  fs.writeFileSync(path.join(outDir, "stage1_summary.json"), JSON.stringify(report, null, 2));
} finally {
  cleanup();
}
