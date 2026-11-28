#!/usr/bin/env node
// Runs a local GGUF model via llama-server against RustScript's 98-line Rosetta Stone,
// measuring genuine zero-shot pass@1 AND compiler-guided self-repair (pass@2, pass@3).

import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "..");
const RSC = path.join(ROOT, "target/release/rsc");
const ROSETTA = fs.readFileSync(path.join(ROOT, "benchmarks/ROSETTA_STONE.md"), "utf8");

const VULKAN_SERVER = "/home/alexandru/.lmstudio/extensions/backends/llama.cpp-linux-x86_64-vulkan-avx2-2.67.0/llama-server";
const CPU_SERVER = "/home/alexandru/.lmstudio/extensions/backends/llama.cpp-linux-x86_64-avx2-2.67.0/llama-server";
const LLAMA_SERVER = fs.existsSync(VULKAN_SERVER) ? VULKAN_SERVER : CPU_SERVER;

const modelPath = process.argv[2];
const modelLabel = process.argv[3] || path.basename(modelPath, ".gguf");
const taskFiles = process.argv.slice(4);

if (!modelPath || taskFiles.length === 0) {
  console.error("Usage: node benchmarks/run_local_model.mjs <model.gguf> <label> <task1.md> [...]");
  process.exit(1);
}

const PORT = 18943;
const outDir = path.join(ROOT, "benchmarks/local_generated", modelLabel);
fs.mkdirSync(outDir, { recursive: true });

function extractRsxCode(raw) {
  // Strip <think>...</think> blocks if model uses reasoning tags (e.g. Nemotron)
  const cleaned = raw.replace(/<think>[\s\S]*?<\/think>/g, "").trim();
  const fenceMatch = cleaned.match(/```(?:rustscript|rsx|rust|swift|ts)?\s*\n([\s\S]*?)```/);
  if (fenceMatch) return fenceMatch[1].trim() + "\n";
  // Strip stray leading/trailing fence lines if truncated
  return cleaned.replace(/^```[a-zA-Z]*\s*\n/, "").replace(/\n```\s*$/, "").trim() + "\n";
}

function runRsc(subcmd, filePath) {
  try {
    const out = execFileSync(RSC, [subcmd, filePath], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    return { ok: true, output: out.trim() };
  } catch (err) {
    const combined = `${err.stdout || ""}\n${err.stderr || ""}`.trim();
    return { ok: false, output: combined };
  }
}

async function waitForServer(url, timeoutMs = 45000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const res = await fetch(`${url}/health`);
      if (res.ok) return;
    } catch {}
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error("Timed out waiting for llama-server /health");
}

async function chatCompletion(messages) {
  const t0 = Date.now();
  const res = await fetch(`http://127.0.0.1:${PORT}/v1/chat/completions`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      messages,
      temperature: 0.0,
      max_tokens: 1536,
    }),
  });
  if (!res.ok) {
    throw new Error(`HTTP ${res.status}: ${await res.text()}`);
  }
  const data = await res.json();
  const elapsedSec = ((Date.now() - t0) / 1000).toFixed(1);
  return {
    content: data.choices[0].message.content,
    tokens: data.usage?.completion_tokens ?? 0,
    elapsedSec,
  };
}

const serverEnv = {
  ...process.env,
  LD_LIBRARY_PATH: `${path.dirname(LLAMA_SERVER)}:${process.env.LD_LIBRARY_PATH || ""}`,
};

console.log(`Starting llama-server for [${modelLabel}]...`);
const srv = spawn(
  LLAMA_SERVER,
  ["-m", modelPath, "--port", String(PORT), "-ngl", "99", "-c", "8192"],
  { env: serverEnv, stdio: ["ignore", "ignore", "pipe"] }
);
let srvErr = "";
srv.stderr.on("data", (chunk) => { srvErr = (srvErr + chunk.toString()).slice(-1500); });

const cleanup = () => {
  try { srv.kill("SIGTERM"); } catch {}
};
process.on("exit", cleanup);
process.on("SIGINT", () => { cleanup(); process.exit(1); });

try {
  await waitForServer(`http://127.0.0.1:${PORT}`);
  console.log(`Server ready! Running ${taskFiles.length} task(s) on [${modelLabel}]...\n`);

  for (const taskRel of taskFiles) {
    const taskPath = path.resolve(ROOT, taskRel);
    const taskName = path.basename(taskPath, ".md");
    const taskSpec = fs.readFileSync(taskPath, "utf8");
    console.log(`=== Task: ${taskName} (${modelLabel}) ===`);

    const messages = [
      {
        role: "system",
        content:
          "You are an expert programmer writing RustScript (.rsx) — NOT Rust. Follow the RustScript Rosetta Stone rules strictly (no `&` borrows, use `var` not `let mut`, use `fn(x) { ... }` not `|x|`, use `assert_eq(...)` not `assert_eq!`). Output ONLY valid RustScript (.rsx) code inside a single ```rsx code block, with no prose before or after.\n\n" +
          ROSETTA,
      },
      {
        role: "user",
        content: taskSpec,
      },
    ];

    let solvedAtTurn = null;
    for (let turn = 1; turn <= 4; turn++) {
      const { content, tokens, elapsedSec } = await chatCompletion(messages);
      const code = extractRsxCode(content);
      const outFile = path.join(outDir, `${taskName}_pass${turn}.rsx`);
      fs.writeFileSync(outFile, code);

      const checkRes = runRsc("check", outFile);
      if (!checkRes.ok) {
        console.log(`  Turn ${turn} (${tokens} tok, ${elapsedSec}s): check FAIL`);
        const blocks = checkRes.output.split(/\n\n+/).slice(0, 4).join("\n\n");
        const firstErr = blocks.split("\n").slice(0, 8).join("\n    ");
        console.log(`    ${firstErr}`);
        messages.push({ role: "assistant", content: "```rsx\n" + code + "```" });
        messages.push({
          role: "user",
          content: `\`rsc check\` reported these compiler errors:\n\n\`\`\`\n${blocks}\n\`\`\`\n\nFollow every \`= help:\` suggestion above (keep all \`use std/...\` imports at the top!) and output the complete corrected RustScript file in a single \`\`\`rsx block.`,
        });
        continue;
      }

      const testRes = runRsc("test", outFile);
      if (!testRes.ok) {
        console.log(`  Turn ${turn} (${tokens} tok, ${elapsedSec}s): check PASS | test FAIL`);
        const summary = testRes.output.split("\n").slice(0, 10).join("\n    ");
        console.log(`    ${summary}`);
        messages.push({ role: "assistant", content: "```rsx\n" + code + "```" });
        messages.push({
          role: "user",
          content: `\`rsc check\` passed, and \`rsc test\` reported:\n\n\`\`\`\n${testRes.output}\n\`\`\`\n\nOutput the complete corrected RustScript file in a single \`\`\`rsx block.`,
        });
        continue;
      }

      console.log(`  Turn ${turn} (${tokens} tok, ${elapsedSec}s): check PASS & test PASS!`);
      console.log(`    ${checkRes.output}`);
      console.log(`    ${testRes.output.split("\n").pop()}`);
      solvedAtTurn = turn;
      break;
    }

    console.log(`  -> Outcome: ${solvedAtTurn ? `PASSED at pass@${solvedAtTurn}` : "FAILED after 3 turns"}\n`);
  }
} finally {
  cleanup();
}
